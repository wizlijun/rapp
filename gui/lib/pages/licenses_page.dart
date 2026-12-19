// 全局设置 → 开源许可 (the phone: 设置 → 开源许可; X-ASR design 2026-12-08): the projects rApp is built on, what each
// does here and its licence, and 「许可原文」 for their licences' full texts.
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show rootBundle;

import '../store_build.dart';
import '../system_open.dart';
import '../ui/tokens.dart';

class OpenProject {
  const OpenProject(this.name, this.use, this.license, this.url, {this.on, this.idGiven});
  final String name, use, license, url;

  /// What the app judges it by (its licence texts, the App Store build leaving it out): [name] unless it was given
  /// one; a project whose name gets translated needs one (i18n spec §1.4 D9).
  String get id => idGiven ?? name;
  final String? idGiven;

  /// The platforms whose app has it; null: all.
  final Set<TargetPlatform>? on;
}

const _xasrOn = {TargetPlatform.macOS, TargetPlatform.iOS, TargetPlatform.android, TargetPlatform.windows};
const _touch = {TargetPlatform.iOS, TargetPlatform.android};

/// The speech projects first. The same list, with the design references, is the READMEs' 致谢.
const _projects = [
  OpenProject('X-ASR', '离线语音识别的中英文模型。模型不在安装包里，你点「下载」后才从 GitHub 或 ModelScope 下载', 'Apache-2.0',
      'https://github.com/Gilgamesh-J/X-ASR',
      on: _xasrOn),
  OpenProject('sherpa-onnx（k2-fsa）', '提供转换好的 X-ASR 模型下载；识别的解码方法参考了它', 'Apache-2.0',
      'https://github.com/k2-fsa/sherpa-onnx',
      on: _xasrOn),
  OpenProject('ONNX Runtime（Microsoft）', '在本机运行语音模型', 'MIT', 'https://github.com/microsoft/onnxruntime', on: _xasrOn),
  OpenProject('ort（pyke）', 'ONNX Runtime 的 Rust 接口和编译好的库', 'MIT / Apache-2.0', 'https://github.com/pykeio/ort', on: _xasrOn),
  OpenProject('voicekey', '安卓的录音和识别接口，改自它', 'Apache-2.0', 'https://github.com/J3n5en/voicekey',
      on: {TargetPlatform.android}),
  OpenProject('librime', '内置输入法的引擎', 'BSD-3-Clause', 'https://github.com/rime/librime', on: _touch),
  OpenProject('雾凇拼音', '内置输入法的词库和方案', 'GPL-3.0', 'https://github.com/iDvel/rime-ice', on: _touch, idGiven: 'rime-ice'),
  OpenProject('markdown（Dart）', '解析取来的 Markdown 文档', 'BSD-3-Clause', 'https://github.com/dart-lang/tools/tree/main/pkgs/markdown',
      on: _touch),
  OpenProject('gascity', '终端程序状态的探测和扫描，移植自它', 'MIT', 'https://github.com/gastownhall/gascity'),
  OpenProject('zellij', '终端程序状态报告的解析，移植自它', 'MIT', 'https://github.com/zellij-org/zellij'),
  OpenProject('ConPTY（Microsoft）', 'Windows 文本终端的运行时', 'MIT', 'https://github.com/microsoft/terminal',
      on: {TargetPlatform.windows}),
  OpenProject('WebView2 SDK（Microsoft）', 'Windows 上显示项目画布', 'BSD-3-Clause',
      'https://www.nuget.org/packages/Microsoft.Web.WebView2', on: {TargetPlatform.windows}),
  // The system's own, not in the package: no text in assets/licenses/.
  OpenProject('WebKitGTK', 'Linux 上显示项目画布，用的是系统装的', 'LGPL-2.1 / BSD-2-Clause', 'https://webkitgtk.org',
      on: {TargetPlatform.linux}),
  OpenProject('JetBrains Mono', '终端和等宽文字的字体', 'OFL-1.1', 'https://github.com/JetBrains/JetBrainsMono'),
  OpenProject('Nerd Fonts', '终端里的图标和 Powerline 符号', 'MIT（图标各有许可）', 'https://github.com/ryanoasis/nerd-fonts'),
  OpenProject('Tokio、Quinn、rustls', '网络连接', 'MIT / Apache-2.0', 'https://github.com/quinn-rs/quinn'),
  OpenProject('Flutter', '界面', 'BSD-3-Clause', 'https://github.com/flutter/flutter'),
];

/// What this build has on [platform]. The App Store build has no 雾凇 data.
List<OpenProject> openProjects(TargetPlatform platform, {bool store = storeBuild}) => [
      for (final p in _projects)
        if ((p.on?.contains(platform) ?? true) && !(store && p.id == 'rime-ice')) p,
    ];

bool _registered = false;

/// The texts in assets/licenses/ of a project this app has, by its name in [openProjects].
const _texts = {
  'X-ASR': ['apache-2.0'],
  'sherpa-onnx（k2-fsa）': ['apache-2.0'],
  'ONNX Runtime（Microsoft）': ['onnxruntime-mit', 'onnxruntime-third-party'],
  'ort（pyke）': ['ort-mit'],
  'voicekey': ['apache-2.0'],
  'librime': ['librime'],
  'rime-ice': ['gpl-3.0'],
  'markdown（Dart）': ['markdown'],
  'gascity': ['gascity'],
  'zellij': ['zellij'],
  'ConPTY（Microsoft）': ['conpty'],
  'WebView2 SDK（Microsoft）': ['webview2'],
  'JetBrains Mono': ['jetbrains-mono'],
  'Nerd Fonts': ['nerd-fonts-symbols'],
  'Tokio、Quinn、rustls': ['tokio', 'quinn', 'rustls'],
};

/// The licence texts of this app's projects. Flutter and its packages bring their own.
Stream<LicenseEntry> projectLicenses(TargetPlatform platform, {bool store = storeBuild}) async* {
  for (final p in openProjects(platform, store: store)) {
    for (final f in _texts[p.id] ?? const <String>[]) {
      final text = await rootBundle.loadString('assets/licenses/$f.txt');
      yield LicenseEntryWithLineBreaks([p.name], p.id == 'voicekey' ? 'Copyright 2026 J3n5en\n\n$text' : text);
    }
  }
}

/// Adds [projectLicenses] to Flutter's own list, once.
void registerLicenses() {
  if (_registered) return;
  _registered = true;
  LicenseRegistry.addLicense(() => projectLicenses(defaultTargetPlatform));
}

Future<void> openLicensesPage(BuildContext context) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const OpenLicensesPage()));

class OpenLicensesPage extends StatelessWidget {
  const OpenLicensesPage({super.key});

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final text = TextStyle(color: t.text);
    final muted = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text('开源许可', style: text)),
      body: ListView(key: const Key('licenses-page'), padding: const EdgeInsets.all(16), children: [
        Text('rApp 用到了这些开源项目，感谢它们的作者。', style: text),
        const SizedBox(height: 8),
        for (final p in openProjects(defaultTargetPlatform)) ...[
          InkWell(
            key: ValueKey('license-${p.name}'),
            onTap: () => openWithSystem(p.url, OpenKind.url),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 10),
              child: Row(children: [
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(p.name, style: text),
                    const SizedBox(height: 2),
                    Text('${p.use}。${p.license} 许可', style: muted),
                  ]),
                ),
                const SizedBox(width: 8),
                Icon(Icons.open_in_new, size: 16, color: t.muted),
              ]),
            ),
          ),
          Divider(color: t.line, height: t.stroke),
        ],
        InkWell(
          key: const Key('licenses-full'),
          onTap: () {
            registerLicenses();
            showLicensePage(context: context, applicationName: 'rApp', applicationLegalese: 'GNU GPL v3');
          },
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 14),
            child: Row(children: [
              Expanded(child: Text('许可原文', style: text)),
              Icon(Icons.chevron_right, size: 18, color: t.muted),
            ]),
          ),
        ),
      ]),
    );
  }
}
