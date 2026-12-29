// 全局设置 → 开源许可 (the phone: 设置 → 开源许可; X-ASR design 2026-12-08): the projects rApp is built on, what each
// does here and its licence, and 「许可原文」 for their licences' full texts.
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show rootBundle;

import '../l10n/language.dart';
import '../l10n/pages/pages_now.dart';
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../store_build.dart';
import '../system_open.dart';
import '../ui/tokens.dart';

class OpenProject {
  const OpenProject(this.id, this.license, this.url, {this.on});

  /// One with no public page to open.
  const OpenProject.unlinked(this.id, this.license, {this.on}) : url = null;

  /// What the app judges it by (its licence texts, the App Store build leaving it out); never shown, never translated
  /// (i18n spec §1.4 D9).
  final String id;

  /// Its licence, an SPDX name (not translated); [licenseIn] says it.
  final String license;

  /// Its public page; null: none to open.
  final String? url;

  /// The platforms whose app has it; null: all.
  final Set<TargetPlatform>? on;

  /// Its name in [w]; the app's language now if none.
  String nameIn([PagesL10n? w]) {
    final words = w ?? pagesNow;
    return switch (id) {
      'sherpa-onnx' => words.licensesNameSherpaOnnx,
      'onnxruntime' => words.licensesNameOnnxRuntime,
      'ort' => words.licensesNameOrt,
      'rime-ice' => words.licensesNameRimeIce,
      'markdown' => words.licensesNameMarkdown,
      'conpty' => words.licensesNameConpty,
      'webview2' => words.licensesNameWebview2,
      'net' => words.licensesNameNet,
      'p2l' => words.licensesNameP2l,
      _ => _names[id] ?? id,
    };
  }

  String get name => nameIn();

  /// What it does in rApp, in [w].
  String useIn(PagesL10n w) => switch (id) {
        'x-asr' => w.licensesUseXAsr,
        'sherpa-onnx' => w.licensesUseSherpaOnnx,
        'onnxruntime' => w.licensesUseOnnxRuntime,
        'ort' => w.licensesUseOrt,
        'voicekey' => w.licensesUseVoicekey,
        'librime' => w.licensesUseLibrime,
        'rime-ice' => w.licensesUseRimeIce,
        'markdown' => w.licensesUseMarkdown,
        'gascity' => w.licensesUseGascity,
        'zellij' => w.licensesUseZellij,
        'conpty' => w.licensesUseConpty,
        'webview2' => w.licensesUseWebview2,
        'webkitgtk' => w.licensesUseWebkitgtk,
        'jetbrains-mono' => w.licensesUseJetbrainsMono,
        'nerd-fonts' => w.licensesUseNerdFonts,
        'net' => w.licensesUseNet,
        'rapp-roundtable' => w.licensesUseRoundtable,
        'p2l' => w.licensesUseP2l,
        _ => w.licensesUseFlutter,
      };

  /// Its licence in [w]: the SPDX name, with a note where there is one.
  String licenseIn(PagesL10n w) => id == 'nerd-fonts' ? w.licensesNerdLicense : license;
}



/// The names that are the same in every language.
const _names = {
  'x-asr': 'X-ASR',
  'voicekey': 'voicekey',
  'librime': 'librime',
  'gascity': 'gascity',
  'zellij': 'zellij',
  'webkitgtk': 'WebKitGTK',
  'jetbrains-mono': 'JetBrains Mono',
  'nerd-fonts': 'Nerd Fonts',
  'rapp-roundtable': 'rapp-roundtable',
  'flutter': 'Flutter',
};

const _xasrOn = {TargetPlatform.macOS, TargetPlatform.iOS, TargetPlatform.android, TargetPlatform.windows};
const _touch = {TargetPlatform.iOS, TargetPlatform.android};

/// The speech projects first. The same list, with the design references, is the READMEs' 致谢.
const _projects = [
  OpenProject('x-asr', 'Apache-2.0', 'https://github.com/Gilgamesh-J/X-ASR', on: _xasrOn),
  OpenProject('sherpa-onnx', 'Apache-2.0', 'https://github.com/k2-fsa/sherpa-onnx', on: _xasrOn),
  OpenProject('onnxruntime', 'MIT', 'https://github.com/microsoft/onnxruntime', on: _xasrOn),
  OpenProject('ort', 'MIT / Apache-2.0', 'https://github.com/pykeio/ort', on: _xasrOn),
  OpenProject('voicekey', 'Apache-2.0', 'https://github.com/J3n5en/voicekey', on: {TargetPlatform.android}),
  OpenProject('librime', 'BSD-3-Clause', 'https://github.com/rime/librime', on: _touch),
  OpenProject('rime-ice', 'GPL-3.0', 'https://github.com/iDvel/rime-ice', on: _touch),
  OpenProject('markdown', 'BSD-3-Clause', 'https://github.com/dart-lang/tools/tree/main/pkgs/markdown', on: _touch),
  OpenProject('gascity', 'MIT', 'https://github.com/gastownhall/gascity'),
  OpenProject('zellij', 'MIT', 'https://github.com/zellij-org/zellij'),
  OpenProject('conpty', 'MIT', 'https://github.com/microsoft/terminal', on: {TargetPlatform.windows}),
  OpenProject('webview2', 'BSD-3-Clause', 'https://www.nuget.org/packages/Microsoft.Web.WebView2',
      on: {TargetPlatform.windows}),
  // The system's own, not in the package: no text in assets/licenses/.
  OpenProject('webkitgtk', 'LGPL-2.1 / BSD-2-Clause', 'https://webkitgtk.org', on: {TargetPlatform.linux}),
  OpenProject('jetbrains-mono', 'OFL-1.1', 'https://github.com/JetBrains/JetBrainsMono'),
  OpenProject('nerd-fonts', 'MIT', 'https://github.com/ryanoasis/nerd-fonts'),
  // Tokio, Quinn and rustls: the network connections.
  OpenProject('net', 'MIT / Apache-2.0', 'https://github.com/quinn-rs/quinn'),
  // The Round table knights page and its player (gui/assets/pages/char-table): in every app's assets. Their texts are the
  // LICENSE files vendored with it. rapp-roundtable has no public page yet.
  OpenProject.unlinked('rapp-roundtable', 'MIT'),
  OpenProject('p2l', 'MIT', 'https://github.com/tsunehimatoi/psd2live'),
  OpenProject('flutter', 'BSD-3-Clause', 'https://github.com/flutter/flutter'),
];

/// What this build has on [platform]. The App Store build has no 雾凇 data.
List<OpenProject> openProjects(TargetPlatform platform, {bool store = storeBuild}) => [
      for (final p in _projects)
        if ((p.on?.contains(platform) ?? true) && !(store && p.id == 'rime-ice')) p,
    ];

bool _registered = false;

/// The texts in assets/licenses/ of a project this app has, by its [OpenProject.id]; one with a / is an asset path.
const _texts = {
  'x-asr': ['apache-2.0'],
  'sherpa-onnx': ['apache-2.0'],
  'onnxruntime': ['onnxruntime-mit', 'onnxruntime-third-party'],
  'ort': ['ort-mit'],
  'voicekey': ['apache-2.0'],
  'librime': ['librime'],
  'rime-ice': ['gpl-3.0'],
  'markdown': ['markdown'],
  'gascity': ['gascity'],
  'zellij': ['zellij'],
  'conpty': ['conpty'],
  'webview2': ['webview2'],
  'jetbrains-mono': ['jetbrains-mono'],
  'nerd-fonts': ['nerd-fonts-symbols'],
  'net': ['tokio', 'quinn', 'rustls'],
  'rapp-roundtable': ['assets/pages/char-table/LICENSE'],
  'p2l': ['assets/pages/char-table/p2l/LICENSE'],
};

/// The licence texts of this app's projects, under their names in [words] (the app's language now if none). Flutter and its packages
/// bring their own.
Stream<LicenseEntry> projectLicenses(TargetPlatform platform, {bool store = storeBuild, PagesL10n? words}) async* {
  for (final p in openProjects(platform, store: store)) {
    for (final f in _texts[p.id] ?? const <String>[]) {
      final text = await rootBundle.loadString(f.contains('/') ? f : 'assets/licenses/$f.txt');
      yield LicenseEntryWithLineBreaks([p.nameIn(words)], p.id == 'voicekey' ? 'Copyright 2026 J3n5en\n\n$text' : text);
    }
  }
}

/// Adds [projectLicenses] to Flutter's own list, once.
void registerLicenses() {
  if (_registered) return;
  _registered = true;
  // Read each time the licence page gathers them: in the language the app shows then.
  LicenseRegistry.addLicense(
      () => projectLicenses(defaultTargetPlatform, words: lookupPagesL10n(currentLanguage.locale)));
}

Future<void> openLicensesPage(BuildContext context) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const OpenLicensesPage()));

class OpenLicensesPage extends StatelessWidget {
  const OpenLicensesPage({super.key});

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    final text = TextStyle(color: t.text);
    final muted = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text(w.licensesTitle, style: text)),
      body: ListView(key: const Key('licenses-page'), padding: const EdgeInsets.all(16), children: [
        Text(w.licensesThanks, style: text),
        const SizedBox(height: 8),
        for (final p in openProjects(defaultTargetPlatform)) ...[
          InkWell(
            key: ValueKey('license-${p.id}'),
            onTap: p.url == null ? null : () => openWithSystem(p.url!, OpenKind.url),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 10),
              child: Row(children: [
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(p.nameIn(w), style: text),
                    const SizedBox(height: 2),
                    Text(w.licensesLine(p.useIn(w), p.licenseIn(w)), style: muted),
                  ]),
                ),
                if (p.url != null) ...[
                  const SizedBox(width: 8),
                  Icon(Icons.open_in_new, size: 16, color: t.muted),
                ],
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
              Expanded(child: Text(w.licensesFullTexts, style: text)),
              Icon(Icons.chevron_right, size: 18, color: t.muted),
            ]),
          ),
        ),
      ]),
    );
  }
}
