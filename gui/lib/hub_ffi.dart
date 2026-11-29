// The hub inside the app (iOS: rust/hub-ffi, statically linked; Android: inside librapp_android.so), over dart:ffi. The same JSON lines as rapp-hub's
// stdin/stdout (rust/hub-ffi/include/rapp_hub.h).
import 'dart:async';
import 'dart:ffi';
import 'dart:isolate';

import 'package:ffi/ffi.dart';
import 'package:flutter/foundation.dart';

import 'hub_client.dart';

/// [s] without one trailing newline: the hub takes a line with or without it, and [encodeLine] adds one.
String toHubLine(String s) => s.endsWith('\n') ? s.substring(0, s.length - 1) : s;

typedef _OnLineC = Void Function(Pointer<Utf8>);
typedef _StartC = Int32 Function(Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>, Pointer<NativeFunction<_OnLineC>>);
typedef _StartD = int Function(Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>, Pointer<NativeFunction<_OnLineC>>);
typedef _SendC = Int32 Function(Pointer<Utf8>);
typedef _SendD = int Function(Pointer<Utf8>);
typedef _FreeC = Void Function(Pointer<Utf8>);
typedef _FreeD = void Function(Pointer<Utf8>);
typedef _StopC = Void Function();
typedef _StopD = void Function();
typedef _PostC = Bool Function(Int64, Pointer<Void>);
typedef _StartPortC = Int32 Function(
    Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>, Pointer<NativeFunction<_PostC>>, Int64);
typedef _StartPortD = int Function(Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>, Pointer<NativeFunction<_PostC>>, int);

/// One message on the hub's port (rapp_hub_start_port): a line goes to [line], null is the end (false), anything
/// else is ignored (the hub posts an int to test whether the port is still open).
@visibleForTesting
bool hubPortMessage(Object? m, void Function(String) line) {
  if (m == null) return false;
  if (m is String) line(m);
  return true;
}

/// The [HubException] text for a non-zero rapp_hub_start result.
@visibleForTesting
String hubStartError(int rc) => switch (rc) {
      -1 => 'hub 已经在运行',
      -2 => 'hub 的参数不对',
      -4 => 'hub 内部出错（-4）',
      _ => 'hub 起不来（$rc）',
    };

/// The [HubException] text for a non-zero rapp_hub_send result.
@visibleForTesting
String hubSendError(int rc) => switch (rc) {
      -1 || -3 => 'hub 已退出',
      -4 => 'hub 内部出错（-4）',
      _ => 'hub 不收这一行（$rc）',
    };

/// The app binary itself (iOS, statically linked) when [library] is null, else that shared library (Android:
/// `librapp_android.so`). Throws [HubException] naming the library when it cannot be opened.
DynamicLibrary _open(String? library) {
  if (library == null) return DynamicLibrary.process();
  try {
    return DynamicLibrary.open(library);
  } on ArgumentError catch (e) {
    throw HubException('打不开 $library：${e.message}');
  }
}

/// The four C functions.
class _Lib {
  _Lib(DynamicLibrary lib)
      : start = lib.lookupFunction<_StartC, _StartD>('rapp_hub_start'),
        send = lib.lookupFunction<_SendC, _SendD>('rapp_hub_send'),
        free = lib.lookupFunction<_FreeC, _FreeD>('rapp_hub_free_line'),
        stop = lib.lookupFunction<_StopC, _StopD>('rapp_hub_stop');

  final _StartD start;
  final _SendD send;
  final _FreeD free;
  final _StopD stop;
}

/// rapp_hub_stop waits up to 2 s for the hub to end: off the UI isolate. The library goes by name: a
/// [DynamicLibrary] cannot be sent to another isolate.
Future<void> _stopOffThread(String? library) =>
    Isolate.run(() => _open(library).lookupFunction<_StopC, _StopD>('rapp_hub_stop')());

class FfiHubTransport implements HubTransport {
  FfiHubTransport._(this._lib, this._library);

  final _Lib _lib;
  final String? _library;
  final _lines = StreamController<String>();
  NativeCallable<_OnLineC>? _onLine;
  ReceivePort? _port;
  bool _stopping = false;

  @override
  Stream<String> get lines => _lines.stream;

  /// Starts the hub with [home] (the data root's `local/`), its log in [logDir], introducing itself as [name];
  /// the functions are in [library] (null: the app binary). Throws [HubException] when it cannot start.
  ///
  /// [viaPort] (Android): the lines come over a [ReceivePort] (rapp_hub_start_port), not a NativeCallable, so
  /// the hub can outlive this isolate without aborting the process; the next isolate's start takes it over.
  static FfiHubTransport start(
      {required String home,
      required String logDir,
      required String name,
      String? library,
      bool viaPort = false}) {
    final lib = _open(library);
    final t = FfiHubTransport._(_Lib(lib), library);
    final int rc;
    if (viaPort) {
      final startPort = lib.lookupFunction<_StartPortC, _StartPortD>('rapp_hub_start_port');
      final port = t._port = ReceivePort();
      port.listen((m) {
        if (!hubPortMessage(m, t._add)) t._ended();
      });
      rc = using((arena) => startPort(home.toNativeUtf8(allocator: arena), logDir.toNativeUtf8(allocator: arena),
          name.toNativeUtf8(allocator: arena), NativeApi.postCObject.cast(), port.sendPort.nativePort));
    } else {
      final onLine = t._onLine = NativeCallable<_OnLineC>.listener(t._line);
      rc = using((arena) => t._lib.start(home.toNativeUtf8(allocator: arena), logDir.toNativeUtf8(allocator: arena),
          name.toNativeUtf8(allocator: arena), onLine.nativeFunction));
    }
    if (rc != 0) {
      t._onLine?.close();
      t._port?.close();
      throw HubException(hubStartError(rc));
    }
    return t;
  }

  void _add(String line) {
    if (!_lines.isClosed) _lines.add(line);
  }

  /// The end, after a stop or when the hub ended on its own.
  void _ended() {
    _onLine?.close();
    _port?.close();
    _lines.close();
    // Ended on its own: the slot stays taken (start -1, send -3) until rapp_hub_stop.
    if (!_stopping) {
      _stopping = true;
      unawaited(_stopOffThread(_library));
    }
  }

  /// One line from the hub (copied, then freed); NULL is the end.
  void _line(Pointer<Utf8> p) {
    if (p == nullptr) {
      _ended();
      return;
    }
    String? line;
    try {
      line = p.toDartString();
    } on FormatException {
      // Not UTF-8 (the hub only writes JSON): dropped, like a garbage stdout line.
    } finally {
      _lib.free(p);
    }
    if (line != null) _add(line);
  }

  @override
  void send(String line) {
    final rc = using((arena) => _lib.send(toHubLine(line).toNativeUtf8(allocator: arena)));
    if (rc != 0) throw HubException(hubSendError(rc));
  }

  /// Like closing rapp-hub's stdin: the hub closes all sessions and ends; [lines] closes on its NULL.
  @override
  Future<void> close() async {
    if (_stopping) return;
    _stopping = true;
    await _stopOffThread(_library);
  }
}
