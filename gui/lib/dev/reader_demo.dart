// For development only: starts the app, then after a while opens a sample Markdown document as if it had come from another
// device, by the same path a tap takes (openView). Simulators have no other device to get one from. Not in any release
// build: run it with `flutter run -t lib/dev/reader_demo.dart` (reader-toolbar spec §7).
import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';

import '../main.dart' as app;
import '../view/reader.dart';
import '../view/show_copy.dart';

const _sample = r'''# 示例文档

这是一份从别的设备取来的 Markdown，用来看阅读页的顶栏。

## 第一节：图表

```mermaid
graph LR
  A[手机] --> B[阅读页]
  B --> C[卡片]
```

## 第二节：公式和代码

质能方程 $E = mc^2\$。

```dart
void main() => print('hello');
```

## 第三节：表格

| 平台 | 顶栏 |
| --- | --- |
| iOS | Flutter |
| 安卓 | Flutter |
''';

/// Where the hub keeps its data: Application Support on iOS, the files directory on Android.
String _support() {
  final tmp = Directory.systemTemp.parent.path;
  return Platform.isIOS ? '$tmp/Library/Application Support' : '$tmp/files';
}

Future<void> main(List<String> args) async {
  unawaited(app.main(args));
  await Future<void>.delayed(const Duration(seconds: 12));
  final dir = Directory('${_support()}/rapp/files/from/demo')..createSync(recursive: true);
  final f = File('${dir.path}/示例.md')..writeAsStringSync(_sample);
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
