// Android entry: the shared body is main_mobile.dart; this file holds only what is Android's own. The session
// pictures come from the Rust worker in librapp_android.so (the same hub library), the clipboard is text only.
import 'package:flutter/widgets.dart';
import 'package:rapp_rime/rapp_rime.dart';

import 'android_channel.dart';
import 'android_update.dart';
import 'android_voice.dart';
import 'embed/android_session_host.dart';
import 'embed/local_ime.dart';
import 'embed/rime_glue.dart';
import 'embed/session_ffi.dart';
import 'embed/voice_input.dart';
import 'embed/worker_session_port.dart';
import 'char_table/char_table_pane.dart' show charTablePadOf;
import 'char_table/entry.dart' show charTableCacheAt;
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
  // Asked before anything else; the whole answer is capped at 3 s so a cold start never waits long for it; a late answer counts as unavailable.
  final voice = voiceAvailable()
      .timeout(const Duration(seconds: 3), onTimeout: () {
        debugPrint('rapp: speech available: timed out, off for this run');
        return false;
      })
      .then((ok) => ok ? androidVoiceInput() : null);
  return mainMobile(
    voice: voice,
    channel: channel,
    os: 'android',
    log: (s) => debugPrint('rapp: $s'),
    hub: (data, root, name) =>
        FfiHubTransport.start(home: data.localDir, logDir: '$root/logs', name: name, library: _lib),
    port: (data, root) async {
      final p = WorkerSessionPort(FfiSessionLinks(_lib), AndroidSessionHost(root, channel), sink: frames);
      return (p, Duration(milliseconds: await p.init()));
    },
    // The writing panel turns the built-in Rime to Chinese, as on iOS (spec: Android built-in IME §5.8).
    localIme: RimeLocalIme(RappRime.instance),
    rime: RimeGlue.new,
    localOs: () {
      final v = WidgetsBinding.instance.platformDispatcher.views.first;
      return localDeviceOs(os: 'android', shortestSide: v.physicalSize.shortestSide / v.devicePixelRatio);
    },
    debugPanel: (s) => DebugPanel(keys: keyLog, frames: () => frames.count),
    onBack: channel.moveToBack,
    chmodData: false,
    // 「圆桌骑士」 (Round table knights), as on iOS (android-parity): its pictures in <files>/rapp/char-table, where
    // CharTable.kt reads them; a tablet by the window as it is when the table opens (a fold, split screen).
    charTableCache: charTableCacheAt,
    pad: () {
      final v = WidgetsBinding.instance.platformDispatcher.views.first;
      return charTablePadOf(v.physicalSize / v.devicePixelRatio);
    },
    update: (data, paths, log) => AndroidUpdate(
      channel: channel,
      cacheDir: (paths as AndroidPaths).cache,
      stateFile: '${data.localDir}/android-update.json',
      log: log,
    ),
  );
}
