// Android entry: the shared body is main_mobile.dart; this file holds only what is Android's own. The session
// pictures come from the Rust worker in librapp_android.so (the same hub library), the clipboard is text only.
import 'package:flutter/widgets.dart';

import 'android_channel.dart';
import 'embed/android_session_host.dart';
import 'embed/local_ime.dart';
import 'embed/session_ffi.dart';
import 'embed/worker_session_port.dart';
import 'hub_ffi.dart';
import 'main_mobile.dart';
import 'mobile_channel.dart';
import 'ui/debug_panel.dart';
import 'ui/device_os.dart';

const _lib = 'librapp_android.so';

Future<void> mainAndroid() async {
  WidgetsFlutterBinding.ensureInitialized();
  final channel = AndroidChannel();
  mobileChannel = channel; // shared code uses rapp/android from here on
  final frames = CountingFrameSink();
  final keyLog = KeyLog()..install();
  return mainMobile(
    channel: channel,
    os: 'android',
    log: (s) => debugPrint('rapp: $s'),
    hub: (data, root, name) =>
        FfiHubTransport.start(home: data.localDir, logDir: '$root/logs', name: name, library: _lib, viaPort: true),
    port: (data, root) async {
      final p = WorkerSessionPort(FfiSessionLinks(_lib), AndroidSessionHost(root, channel), sink: frames);
      return (p, Duration(milliseconds: await p.init()));
    },
    localIme: const NoLocalIme(),
    localOs: () {
      final v = WidgetsBinding.instance.platformDispatcher.views.first;
      return localDeviceOs(os: 'android', shortestSide: v.physicalSize.shortestSide / v.devicePixelRatio);
    },
    debugPanel: (s) => DebugPanel(keys: keyLog, frames: () => frames.count),
    onBack: channel.moveToBack,
    chmodData: false,
  );
}
