// iOS entry: the shared body is main_mobile.dart; this file holds only what is iOS's own (the idiom, the
// built-in Rime, the Swift session port). The data root is Application Support/rapp.
import 'dart:io';

import 'package:flutter/widgets.dart' show WidgetsFlutterBinding;
import 'package:rapp_rime/rapp_rime.dart' show RappRime;

import 'char_table/entry.dart' show charTableCacheOf;

import 'embed/local_ime.dart';
import 'embed/rime_glue.dart';
import 'embed/session_port.dart' show ChannelSessionPort;
import 'hub_ffi.dart';
import 'ios_channel.dart';
import 'main_mobile.dart';
import 'store_build.dart';
import 'ui/device_os.dart';

Future<void> mainIos() async {
  WidgetsFlutterBinding.ensureInitialized(); // the idiom is asked over the channel before mainMobile starts
  // iPad or iPhone, for this device's own system mark on the overview.
  var idiom = '';
  try {
    idiom = await iosChannel.idiom();
  } catch (_) {}
  return mainMobile(
    channel: iosChannel,
    os: 'ios',
    log: (s) => stderr.writeln('rapp: $s'),
    hub: (data, root, name) => FfiHubTransport.start(home: data.localDir, logDir: '$root/logs', name: name),
    port: (data, root) async {
      final p = ChannelSessionPort();
      return (p, Duration(milliseconds: await p.init()));
    },
    // The writing panel turns the built-in Rime to Chinese (the system keyboards cannot be switched). The App Store
    // build has no Rime data: nothing configures the engine, so it never loads.
    localIme: storeBuild ? const NoLocalIme() : RimeLocalIme(RappRime.instance),
    localOs: () => localDeviceOs(iosIdiom: idiom),
    rime: storeBuild ? null : RimeGlue.new,
    // 「圆桌骑士」's pictures: Application Support/rapp/char-table, where the Swift side reads them; not backed up.
    charTableCache: (root) => charTableCacheOf(root, iosChannel),
    pad: () => idiom == 'pad',
  );
}
