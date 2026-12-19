// The hub inside the app (iOS: rust/hub-ffi, statically linked; Android: inside librapp_android.so), over dart:ffi. The same JSON lines as rapp-hub's
// stdin/stdout (rust/hub-ffi/include/rapp_hub.h).
import 'dart:async';
import 'dart:ffi';
import 'dart:isolate';

import 'package:ffi/ffi.dart';
import 'package:flutter/foundation.dart';

import 'hub_client.dart';
import 'l10n/root/root_now.dart';

/// [s] without one trailing newline: the hub takes a line with or without it, and [encodeLine] adds one.
String toHubLine(String s) => s.endsWith('\n') ? s.substring(0, s.length - 1) : s;

typedef _SendC = Int32 Function(Pointer<Utf8>);
typedef _SendD = int Function(Pointer<Utf8>);
typedef _StopC = Void Function();
typedef _StopD = void Function();
typedef _PostC = Bool Function(Int64, Pointer<Void>);
typedef _StartC = Int32 Function(
    Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>, Pointer<NativeFunction<_PostC>>, Int64);
typedef _StartD = int Function(Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>, Pointer<NativeFunction<_PostC>>, int);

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
      -1 => rootNow.hubFfiRunning,
      -2 => rootNow.hubFfiBadArguments,
      -4 => rootNow.hubFfiInternalError,
      -5 => rootNow.hubFfiWipeUnfinished,
      _ => rootNow.hubFfiStartFailed(rc),
    };

/// The [HubException] text for a non-zero rapp_hub_send result.
@visibleForTesting
String hubSendError(int rc) => switch (rc) {
      -1 || -3 => rootNow.hubFfiExited,
      -4 => rootNow.hubFfiInternalError,
      _ => rootNow.hubFfiRefused(rc),
    };

/// The app binary itself (iOS, statically linked) when [library] is null, else that shared library (Android:
/// `librapp_android.so`). Throws [HubException] naming the library when it cannot be opened.
DynamicLibrary _open(String? library) {
  if (library == null) return DynamicLibrary.process();
  try {
    return DynamicLibrary.open(library);
  } on ArgumentError catch (e) {
    throw HubException(rootNow.hubFfiOpenFailed(library, '${e.message}'));
  }
}

/// The C functions used from here.
class _Lib {
  _Lib(DynamicLibrary lib)
      : start = lib.lookupFunction<_StartC, _StartD>('rapp_hub_start_port'),
        send = lib.lookupFunction<_SendC, _SendD>('rapp_hub_send');

  final _StartD start;
  final _SendD send;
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
  final _port = ReceivePort();
  bool _stopping = false;

  @override
  Stream<String> get lines => _lines.stream;

  /// Starts the hub with [home] (the data root's `local/`), its log in [logDir], introducing itself as [name];
  /// the functions are in [library] (null: the app binary). Throws [HubException] when it cannot start.
  ///
  /// The lines come over a [ReceivePort], not a NativeCallable: the hub can outlive this isolate (the app quitting, a
  /// new engine), and a call into a deleted callable aborts the process. The next isolate's start takes the hub over.
  static FfiHubTransport start(
      {required String home, required String logDir, required String name, String? library}) {
    final t = FfiHubTransport._(_Lib(_open(library)), library);
    t._port.listen((m) {
      if (!hubPortMessage(m, t._add)) t._ended();
    });
    final rc = using((arena) => t._lib.start(home.toNativeUtf8(allocator: arena), logDir.toNativeUtf8(allocator: arena),
        name.toNativeUtf8(allocator: arena), NativeApi.postCObject.cast(), t._port.sendPort.nativePort));
    if (rc != 0) {
      t._port.close();
      throw HubException(hubStartError(rc));
    }
    return t;
  }

  void _add(String line) {
    if (!_lines.isClosed) _lines.add(line);
  }

  /// The end, after a stop or when the hub ended on its own.
  void _ended() {
    _port.close();
    _lines.close();
    // Ended on its own: the slot stays taken (start -1, send -3) until rapp_hub_stop.
    if (!_stopping) {
      _stopping = true;
      unawaited(_stopOffThread(_library));
    }
  }

  @override
  void send(String line) {
    final rc = using((arena) => _lib.send(toHubLine(line).toNativeUtf8(allocator: arena)));
    if (rc != 0) throw HubException(hubSendError(rc));
  }

  /// Like closing rapp-hub's stdin: the hub closes all sessions and ends; [lines] closes on its null.
  @override
  Future<void> close() async {
    if (_stopping) return;
    _stopping = true;
    await _stopOffThread(_library);
  }
}
