// The canvas page when this computer has no web view to show it with (canvas plan D, Task 3): WebView2 on Windows,
// WebKitGTK on Linux. What is missing, where to get it, and to open the canvas again after.
import 'package:flutter/material.dart';

import '../ui/tokens.dart';
import '../view/web_page.dart' show openLink;
import 'canvas_controller.dart';
import 'canvas_empty.dart' show CanvasCommand, CanvasPanel, CanvasWords;

const webView2Url = 'https://developer.microsoft.com/microsoft-edge/webview2/';
const webKitGtkCommand = 'sudo pacman -S --needed webkit2gtk-4.1';

class CanvasNoRuntime extends StatelessWidget {
  const CanvasNoRuntime({super.key, required this.platform, required this.controller});
  final TargetPlatform platform;

  /// For 「复制」, which says 已复制.
  final CanvasController controller;

  @override
  Widget build(BuildContext context) {
    const again = CanvasWords('装好以后，关掉画布再开一次。');
    if (platform == TargetPlatform.windows) {
      final t = RappTokens.of(context);
      return CanvasPanel(title: '这台电脑缺少 WebView2', children: [
        const CanvasWords('画布要用微软的 WebView2 来显示。Windows 11 自带，有的 Windows 10 没有。'),
        Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: TextButton(
            key: const Key('canvas-get-runtime'),
            style: TextButton.styleFrom(padding: EdgeInsets.zero, alignment: Alignment.centerLeft),
            onPressed: () => openLink(context, webView2Url),
            child: Text('去微软网站下载 ›', style: TextStyle(color: t.accent)),
          ),
        ),
        again,
      ]);
    }
    return CanvasPanel(title: '这台电脑缺少 WebKitGTK', children: [
      const CanvasWords('画布要用 WebKitGTK 来显示。在终端运行：'),
      CanvasCommand(controller: controller, command: webKitGtkCommand),
      again,
    ]);
  }
}
