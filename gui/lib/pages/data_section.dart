// 数据目录: where rApp keeps its data, and a way to open it.
import 'dart:io';

import 'package:flutter/material.dart';

import '../data_relocate.dart';
import '../mobile_channel.dart';
import '../paths.dart';
import '../platform_caps.dart';
import '../system_open.dart';
import 'section_card.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import '../ui/popup_motion.dart';

/// Opens [path] in the platform file manager (iOS / Android: the share sheet).
Future<void> openFolderDefault(String path) async {
  if (caps.systemOpen) return mobileChannel.share(path);
  if (!await openWithSystem(path, OpenKind.folder)) throw const FileSystemException('无法打开文件夹');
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
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('失败：$e')));
    }
  }

  void _say(String text) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
  }

  Future<String?> _askPath() async {
    final c = TextEditingController();
    final r = await showDialog<String>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => AlertDialog(
        title: const Text('新位置'),
        content: TextField(controller: c, autofocus: true, decoration: const InputDecoration(hintText: '文件夹的完整路径')),
        actions: [
          RappButton.quiet(label: '取消', onPressed: () => Navigator.pop(ctx)),
          RappButton.primary(label: '好', onPressed: () => Navigator.pop(ctx, c.text.trim())),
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
    final tail = '会重启服务，正在连着的会话会断一次。';
    final body = plan.kind == RelocateKind.adopt
        ? '$to 里已经有 rApp 的数据，会直接用它，$from 里的不复制过去。$tail'
        : '会把 $from 里的数据复制到 $to，原来的留着不动。$tail';
    final ok = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => AlertDialog(
        title: const Text('改数据目录的位置？'),
        content: Text(body),
        actions: [
          RappButton.quiet(label: '取消', onPressed: () => Navigator.pop(ctx, false)),
          RappButton.primary(label: '改', onPressed: () => Navigator.pop(ctx, true)),
        ],
      ),
    );
    if (ok != true || !mounted) return;
    _say(await r.run(to, isDefault: toDefault));
  }

  List<Widget> _moveButtons() {
    final r = widget.relocate;
    if (r == null) return const [];
    if ((r.env['RAPP_HOME'] ?? '').isNotEmpty) return const [Text('位置由环境变量 RAPP_HOME 决定')];
    if (!PlatformCaps.forOs(r.os).relocateData) return const [];
    return [
      RappButton.secondary(label: '更改位置…', onPressed: () => _move(toDefault: false)),
      if (widget.data.root != defaultDataRoot(r.env, r.os))
        RappButton.secondary(label: '改回默认', onPressed: () => _move(toDefault: true)),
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
  Widget build(BuildContext context) => SectionCard(title: '数据目录', children: [
        _row('位置', widget.data.root),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [if (caps.opensFolders && caps.sharesDataRoot) RappButton.secondary(label: '打开数据目录', onPressed: _open),
            ..._moveButtons()],
        ),
      ]);
}
