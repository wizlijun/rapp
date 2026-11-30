// Android: sessions inside the app, over the C functions of librapp_android.so
// (rust/android-ffi/src/lib.rs). Each packet is the same bytes as one pipe packet of the session
// worker, so WorkerSessionPort takes it as it is. The library hands over one frame and waits for an ack.
import 'dart:async';
import 'dart:ffi';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'session_link.dart';

/// 库交来的一个包：kind 0 事件、1 帧（[packet] 是整个管道格式的包，首字节就是 kind，已经是 Dart 自己的内存），
/// kind 2 结束（[packet] 为 null）。
typedef SessionSink = void Function(int kind, Uint8List? packet);

/// C 函数的 Dart 一层；测试换成假的。
abstract class SessionNative {
  /// 返回 0：失败（之后不会调 [sink]）。[sink] 可能在 open 返回之前就被调。
  int open(String start, SessionSink sink);

  /// 0、-1、-2、-3，同 rapp_session_send。
  int send(int id, String line);

  void ack(int id);

  /// 在 Isolate.run 里调 rapp_session_close（会阻塞最多 2 s）。同一个 id 第二次是空操作。
  Future<void> close(int id);

  /// 关掉为 [sink] 建的 NativeCallable。每次 [open] 恰好配一次，由 link 调。
  void release(SessionSink sink);
}

typedef SinkC = Void Function(Uint64 id, Uint8 kind, Pointer<Uint8> ptr, Size len);
typedef _OpenC = Uint64 Function(Pointer<Utf8>, Pointer<NativeFunction<SinkC>>);
typedef _OpenD = int Function(Pointer<Utf8>, Pointer<NativeFunction<SinkC>>);
typedef _SendC = Int32 Function(Uint64, Pointer<Utf8>);
typedef _SendD = int Function(int, Pointer<Utf8>);
typedef _IdC = Void Function(Uint64);
typedef _IdD = void Function(int);

class _LibSessionNative implements SessionNative {
  _LibSessionNative(String library) : this._(library, DynamicLibrary.open(library));
  _LibSessionNative._(this._library, DynamicLibrary lib)
      : _open = lib.lookupFunction<_OpenC, _OpenD>('rapp_session_open'),
        _send = lib.lookupFunction<_SendC, _SendD>('rapp_session_send'),
        _ack = lib.lookupFunction<_IdC, _IdD>('rapp_session_ack'),
        _free = lib.lookupFunction<Void Function(Pointer<Void>), void Function(Pointer<Void>)>(
            'rapp_session_free');

  final String _library;
  final int Function(Pointer<Utf8>, Pointer<NativeFunction<SinkC>>) _open;
  final int Function(int, Pointer<Utf8>) _send;
  final void Function(int) _ack;
  final void Function(Pointer<Void>) _free;
  final _callables = <SessionSink, NativeCallable<SinkC>>{};

  @override
  int open(String start, SessionSink sink) {
    // The library calls from its own thread: listener, no dispatch by id.
    final callable = NativeCallable<SinkC>.listener((int id, int kind, Pointer<Uint8> ptr, int len) {
      if (kind == 2) {
        sink(2, null);
        return;
      }
      // Dart's own memory at once; the port keeps the last frame past its ack.
      final bytes = Uint8List.fromList(ptr.asTypedList(len));
      _free(ptr.cast());
      sink(kind, bytes);
    });
    _callables[sink] = callable;
    final s = start.toNativeUtf8();
    try {
      return _open(s, callable.nativeFunction);
    } finally {
      malloc.free(s);
    }
  }

  @override
  int send(int id, String line) {
    final s = line.toNativeUtf8();
    try {
      return _send(id, s);
    } finally {
      malloc.free(s);
    }
  }

  @override
  void ack(int id) => _ack(id);

  @override
  Future<void> close(int id) {
    final library = _library;
    return Isolate.run(
        () => DynamicLibrary.open(library).lookupFunction<_IdC, _IdD>('rapp_session_close')(id));
  }

  @override
  void release(SessionSink sink) => _callables.remove(sink)?.close();
}

class FfiSessionLinks implements SessionLinks {
  // ignore: prefer_initializing_formals
  FfiSessionLinks(this.library, {SessionNative? native}) : _native = native;

  final String library;
  SessionNative? _native;

  @override
  Future<void> check() async {
    if (_native != null) return;
    try {
      _native = _LibSessionNative(library);
    } catch (_) {
      throw StateError('session library not found: $library');
    }
  }

  @override
  Future<SessionLink> open() async {
    await check();
    return FfiSessionLink(_native!);
  }
}

class FfiSessionLink implements SessionLink {
  FfiSessionLink(this._native);

  final SessionNative _native;
  // Lazy on purpose: each is created in the zone of its first user (fake_async in tests).
  late final _packets = StreamController<Uint8List>();
  late final _exit = Completer<int>();
  late final _inputDone = Completer<void>();
  late final SessionSink _sink = _onPacket;
  int _id = 0;
  bool _dead = false;
  bool _released = false;
  Timer? _killTimer;

  @override
  int get id => _id;

  @override
  Stream<Uint8List> get packets => _packets.stream;

  @override
  Future<int> get exitCode => _exit.future;

  @override
  Future<void> get inputDone => _inputDone.future;

  /// First answer wins on all three.
  void _finish(int code) {
    if (!_packets.isClosed) unawaited(_packets.close());
    if (!_exit.isCompleted) _exit.complete(code);
    if (!_inputDone.isCompleted) _inputDone.complete();
  }

  void _release() {
    if (_released) return;
    _released = true;
    _native.release(_sink);
  }

  void _onPacket(int kind, Uint8List? packet) {
    if (kind == 2) {
      _killTimer?.cancel();
      _finish(0);
      _release();
      return;
    }
    if (packet != null && !_packets.isClosed) _packets.add(packet);
  }

  @override
  void send(String line) {
    if (_dead) return;
    if (_id == 0) {
      final id = _native.open(line, _sink);
      if (id == 0) {
        _dead = true;
        _finish(-1);
        _release();
        return;
      }
      _id = id;
      return;
    }
    final rc = _native.send(_id, line);
    if (rc == -2 || rc == -3) {
      if (!_inputDone.isCompleted) {
        _inputDone.completeError(StateError('session send failed: $rc'));
      }
    }
  }

  @override
  void ack() {
    if (_id != 0) _native.ack(_id);
  }

  @override
  Future<void> close() async {
    if (_id == 0) {
      _dead = true;
      _finish(-1);
      return;
    }
    await _native.close(_id);
  }

  @override
  void kill() {
    if (_id == 0) {
      _dead = true;
      _finish(-1);
      return;
    }
    unawaited(_native.close(_id).catchError((Object _) {}));
    _killTimer ??= Timer(const Duration(seconds: 3), () => _finish(-1));
  }
}
