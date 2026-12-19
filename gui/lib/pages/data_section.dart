// 数据目录: where rApp keeps its data, and a way to open it.
import 'dart:io';

import 'package:flutter/material.dart';

import '../data_relocate.dart';
import '../l10n/language.dart';
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../paths.dart';
import '../platform_caps.dart';
import '../system_open.dart';
import 'section_card.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// Opens [path] in the platform file manager (iOS / Android: the share sheet).
Future<void> openFolderDefault(String path) async {
  if (caps.systemOpen) return mobileChannel.share(path);
  if (!await openWithSystem(path, OpenKind.folder)) throw FileSystemException(lookupPagesL10n(currentLanguage.locale).dataCantOpenFolder);
}

class DataSection extends StatefulWidget {
  const DataSection({
    super.key,
    required this.data,
    this.openFolder = openFolderDefault,
    this.relocate,
    this.pickFolder,
  });
  final DataDir data;
  final Future<void> Function(String path) openFolder;

  /// Null hides 更改位置…; set, it does the change.
  final DataRelocator? relocate;

  /// Asks for a folder; null uses a path dialog (no folder-picker dependency).
  final Future<String?> Function()? pickFolder;

  @override
  State<DataSection> createState() => _DataSectionState();
}

class _DataSectionState extends State<DataSection> {
  Future<void> _open() async {
    try {
      await widget.openFolder(widget.data.root);
    } catch (e) {
      if (mounted) sayBar(ScaffoldMessenger.of(context), context.commonWords.failed('$e'));
    }
  }

  void _say(String text) {
    if (mounted) sayBar(ScaffoldMessenger.of(context), text);
  }

  Future<String?> _askPath() async {
    final c = TextEditingController();
    final w = context.pagesWords;
    final r = await showDialog<String>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => AlertDialog(
        title: Text(w.dataNewLocation),
        content: TextField(controller: c, autofocus: true, decoration: InputDecoration(hintText: w.dataPathHint)),
        actions: [
          RappButton.quiet(label: context.commonWords.cancel, onPressed: () => Navigator.pop(ctx)),
          RappButton.primary(label: w.dataOk, onPressed: () => Navigator.pop(ctx, c.text.trim())),
        ],
      ),
    );
    return (r == null || r.isEmpty) ? null : r;
  }

  Future<void> _move({required bool toDefault}) async {
    final r = widget.relocate!;
    final to = toDefault ? defaultDataRoot(r.env, r.os) : await (widget.pickFolder ?? _askPath)();
    if (to == null || !mounted) return;
    final from = widget.data.root;
    final plan = planRelocation(from, to);
    if (plan.error != null) return _say(plan.error!);
    final w = context.pagesWords;
    final body = plan.kind == RelocateKind.adopt ? w.dataAdoptBody(to, from) : w.dataCopyBody(from, to);
    final ok = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => AlertDialog(
        title: Text(w.dataMoveTitle),
        content: Text(body),
        actions: [
          RappButton.quiet(label: context.commonWords.cancel, onPressed: () => Navigator.pop(ctx, false)),
          RappButton.primary(label: w.dataMoveConfirm, onPressed: () => Navigator.pop(ctx, true)),
        ],
      ),
    );
    if (ok != true || !mounted) return;
    _say(await r.run(to, isDefault: toDefault));
  }

  List<Widget> _moveButtons() {
    final r = widget.relocate;
    if (r == null) return const [];
    final w = context.pagesWords;
    if ((r.env['RAPP_HOME'] ?? '').isNotEmpty) return [Text(w.dataEnvSet)];
    if (!PlatformCaps.forOs(r.os).relocateData) return const [];
    return [
      RappButton.secondary(label: w.dataChangeLocation, onPressed: () => _move(toDefault: false)),
      if (widget.data.root != defaultDataRoot(r.env, r.os))
        RappButton.secondary(label: w.dataBackToDefault, onPressed: () => _move(toDefault: true)),
    ];
  }

  Widget _row(String label, String value) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: Row(children: [
          SizedBox(width: 72, child: Text(label, style: TextStyle(color: RappTokens.of(context).eink ? RappTokens.of(context).muted : Colors.grey))),
          Expanded(child: SelectableText(value)),
        ]),
      );

  @override
  Widget build(BuildContext context) => SectionCard(title: context.pagesWords.dataTitle, children: [
        _row(context.pagesWords.dataLocation, widget.data.root),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [if (caps.opensFolders && caps.sharesDataRoot) RappButton.secondary(label: context.pagesWords.dataOpen, onPressed: _open),
            ..._moveButtons()],
        ),
      ]);
}
