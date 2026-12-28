// For development only: starts the app, then after a while opens a sample Markdown document as if it had come from another
// device, by the same path a tap takes (openView). Simulators have no other device to get one from. Not in any release
// build: run it with `flutter run -t lib/dev/reader_demo.dart` (reader-toolbar spec §7), on a computer too (SF-261228-01):
// the sample has every way of showing Markdown the reader page has (reader_sample.dart).
import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';

import '../main.dart' as app;
import '../view/reader.dart';
import '../view/show_copy.dart';
import 'reader_sample.dart';

/// Where the hub keeps its data: Application Support on iOS, the files directory on Android; on a computer, a folder of
/// the system's temporary one is as good.
String _support() {
  if (!Platform.isIOS && !Platform.isAndroid) return Directory.systemTemp.path;
  final tmp = Directory.systemTemp.parent.path;
  return Platform.isIOS ? '$tmp/Library/Application Support' : '$tmp/files';
}

Future<void> main(List<String> args) async {
  unawaited(app.main(args));
  await Future<void>.delayed(const Duration(seconds: 12));
  final dir = Directory('${_support()}/rapp/files/from/demo')..createSync(recursive: true);
  final f = File('${dir.path}/示例.md')..writeAsStringSync(readerSample);
  File('${dir.path}/图.svg').writeAsStringSync(readerSamplePicture);
  NavigatorState? nav;
  void visit(Element e) {
    if (nav != null) return;
    if (e is StatefulElement && e.state is NavigatorState) {
      nav = e.state as NavigatorState;
      return;
    }
    e.visitChildren(visit);
  }

  WidgetsBinding.instance.rootElement?.visitChildren(visit);
  final context = nav?.overlay?.context;
  if (context == null || !context.mounted) return;
  await openView(context, ViewFile(path: f.path, source: '/Users/demo/示例.md', device: 'demo'));
}
