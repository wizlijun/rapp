// 取到本机的文件 (session-resources spec §6.5, §16): the list, in the 资源 tab and on the phone's 资源 page, and the row of the
// settings that says how much they take up. Tokens only.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';

import '../l10n/root/root_now.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../phone/widgets.dart' show phoneTap, phoneWhen;
import '../platform_caps.dart';
import '../system_open.dart';
import '../term/link_api.dart' show ShareLinkTarget;
import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/resources_state.dart' show sizeText;
import '../ui/tokens.dart';
import '../view/show_copy.dart';
import '../view/reader.dart';
import '../view/share_link.dart' show boxOf, linkable, shareMenu;
import 'from_store.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// So many files of one device are shown before the person asks for the rest.
const _shown = 100;

/// Asks before something is deleted.
Future<bool> _sure(BuildContext context, {required String title, String? what, required String ok, required bool phone}) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => ControlMetrics(
        minHeight: phone ? phoneTap : null,
        child: AlertDialog(
          title: Text(title),
          content: what == null ? null : Text(what, maxLines: 3, overflow: TextOverflow.ellipsis),
          actions: [
            RappButton.quiet(key: const Key('from-cancel'), label: c.commonWords.cancel, onPressed: () => Navigator.pop(c, false)),
            RappButton.danger(key: const Key('from-ok'), label: ok, onPressed: () => Navigator.pop(c, true)),
          ],
        ),
      ),
    ) ??
    false;

/// Shows something that is read from the files.
abstract class _OfFiles extends StatefulWidget {
  const _OfFiles({super.key, required this.state, this.phone = false, this.store});
  final MainState state;

  /// On the phone's own pages: there is no hint line to say things on.
  final bool phone;

  /// For tests: the files in [MainState.data] otherwise.
  final FromStore? store;
}

/// Reads a [T] when it comes on show and whenever [MainState.copies] counts, never by the clock.
abstract class _OfFilesState<W extends _OfFiles, T> extends State<W> {
  /// Counts the reads: an earlier one that ends late has no say.
  var _reads = 0;

  MainState get _state => widget.state;
  FromStore get _store => widget.store ?? FromStore(_state.data.root);

  Future<T> _get();

  /// Keeps what was read, to be built.
  void _keep(T got);

  @override
  void initState() {
    super.initState();
    _state.copies.addListener(_read);
    unawaited(_read());
  }

  @override
  void dispose() {
    _state.copies.removeListener(_read);
    super.dispose();
  }

  Future<void> _read() async {
    final n = ++_reads;
    final got = await _get();
    if (mounted && n == _reads) setState(() => _keep(got));
  }

  void _tell(String words) {
    if (!mounted) return;
    widget.phone ? sayBar(ScaffoldMessenger.of(context), words) : _state.say(words);
  }
}

/// The files, by device, newest first.
class FromList extends _OfFiles {
  const FromList({super.key, required super.state, super.phone, super.store, this.openLocal, this.reveal});

  /// For tests: the system's ways to open a file and to show where it is otherwise.
  final Future<bool> Function(String path)? openLocal, reveal;

  @override
  State<FromList> createState() => _FromListState();
}

class _FromListState extends _OfFilesState<FromList, List<FromFile>> {
  /// What is shown, from top to bottom; null until it is read.
  List<Widget Function()>? _rows;
  var _files = const <FromFile>[];

  /// The devices all files of which are shown.
  final _whole = <String>{};

  @override
  Future<List<FromFile>> _get() => _store.list();

  @override
  void _keep(List<FromFile> got) {
    _files = got;
    _arrange();
  }

  void _arrange() {
    final by = <String, List<FromFile>>{};
    for (final f in _files) {
      (by[f.device] ??= []).add(f);
    }
    _rows = [
      for (final MapEntry(key: id, value: files) in by.entries) ...[
        () => _device(id),
        for (final f in _whole.contains(id) ? files : files.take(_shown)) () => _file(f),
        if (!_whole.contains(id) && files.length > _shown) () => _more(id, files.length - _shown),
      ],
    ];
  }

  /// Whether [f] is still there; if not, the person is told and the list read again.
  bool _there(FromFile f) {
    if (FileSystemEntity.isFileSync(f.path)) return true;
    _tell(rootNow.fromListGone);
    _state.copiesChanged();
    return false;
  }

  Future<void> _open(FromFile f) async {
    if (!_there(f)) return;
    final source = f.source;
    final words = await openCopy(
      ViewFile(
          path: f.path,
          source: source ?? f.path,
          device: f.device,
          deviceName: _state.knownName(f.device) ?? '',
          staleLine: gotWords(f.at, sent: source == null),
          link: _linkOf(f)),
      openLocal: widget.openLocal,
      reveal: widget.reveal,
      view: (v) async {
        if (mounted) await openView(context, v);
      },
    );
    if (words != null) _tell(words);
  }

  /// Who has the device [f] came from make a link for it (分享外链); null when it was sent here, or that device is not known
  /// or out of reach.
  ShareLinkTarget? _linkOf(FromFile f) {
    final source = f.source;
    return source == null || _state.deviceOffline(f.device) ? null : _state.linkTarget(f.device, null, source);
  }

  Future<void> _share(FromFile f) async {
    if (!_there(f)) return;
    try {
      await mobileChannel.share(f.path);
    } catch (_) {
      _tell(rootNow.fromListNotShared);
    }
  }

  Future<void> _reveal(FromFile f) async {
    if (_there(f) && !await (widget.reveal ?? revealInFolder)(f.path)) _tell(rootNow.fromListFolderNotOpened);
  }

  Future<void> _delete(FromFile f) async {
    final w = context.rootWords;
    if (!await _sure(context, title: w.fromListDeleteAsk, what: f.name, ok: w.fromListDelete, phone: widget.phone)) return;
    final gone = await _store.delete(f);
    _state.copiesChanged();
    if (!gone) _tell(rootNow.fromListNotDeleted);
  }

  Widget _device(String id) => Padding(
        padding: const EdgeInsets.only(top: 6, bottom: 6),
        child: Text(_state.deviceName(id),
            key: Key('from-device-$id'), style: TextStyle(color: RappTokens.of(context).text, fontWeight: FontWeight.w600)),
      );

  Widget _file(FromFile f) {
    final t = RappTokens.of(context), gap = controlGapOf(context);
    final muted = TextStyle(color: t.muted);
    final w = context.rootWords;
    final when = phoneWhen(f.at.millisecondsSinceEpoch ~/ 1000, DateTime.now());
    Widget button(String name, String label, Future<void> Function(FromFile f) act) =>
        RappButton.secondary(key: Key('from-$name-${f.path}'), label: label, onPressed: () => unawaited(act(f)));
    final link = _linkOf(f);
    // 分享 with 分享外链 under it; on a computer, where 显示位置 takes its place, only for a file a link can be made of.
    Widget share(Future<void> Function(FromFile f) first, String label) => Builder(
        builder: (at) => button('share', w.fromListShare,
            (f) => shareMenu(context, file: () => first(f), link: link, at: boxOf(at), fileLabel: label)));
    return Container(
      key: Key('from-${f.path}'),
      margin: EdgeInsets.only(bottom: gap),
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(border: t.frame(), borderRadius: BorderRadius.circular(t.r)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(f.name, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text)),
          const SizedBox(height: 2),
          Text(f.source ?? w.fromListSentHere, maxLines: 2, overflow: TextOverflow.ellipsis, style: muted),
          Text('${_state.deviceName(f.device)} · $when · ${sizeText(f.size)}', style: muted),
          const SizedBox(height: 6),
          Wrap(
            alignment: WrapAlignment.end,
            spacing: gap,
            runSpacing: gap,
            children: [
              button('open', w.fromListOpen, _open),
              if (caps.systemOpen)
                share(_share, w.fromListShareFile)
              else if (link != null && linkable(link.path))
                share(_reveal, w.fromListReveal)
              else
                button('reveal', w.fromListReveal, _reveal),
              button('delete', w.fromListDelete, _delete),
            ],
          ),
        ],
      ),
    );
  }

  Widget _more(String id, int n) => Align(
        alignment: Alignment.centerLeft,
        child: RappButton.quiet(
          key: Key('from-more-$id'),
          label: context.rootWords.fromListMore(n),
          onPressed: () => setState(() {
            _whole.add(id);
            _arrange();
          }),
        ),
      );

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context), rows = _rows;
    final side = widget.phone ? 16.0 : 10.0;
    return ListView.builder(
      padding: EdgeInsets.fromLTRB(side, 8, side, 8),
      itemCount: 1 + (rows == null ? 0 : rows.isEmpty ? 1 : rows.length),
      itemBuilder: (_, i) {
        if (i == 0) {
          return Padding(
            padding: const EdgeInsets.only(bottom: 4),
            child: Text(context.rootWords.fromListTitle, style: TextStyle(color: t.muted, letterSpacing: t.labelSpacing * t.textSize)),
          );
        }
        if (rows!.isEmpty) {
          return Padding(
            padding: const EdgeInsets.symmetric(vertical: 8),
            child: Text(context.rootWords.fromListEmpty, style: TextStyle(color: t.muted)),
          );
        }
        return rows[i - 1]();
      },
    );
  }
}

/// 全局设置 and the phone's 设置 → 取到本机的文件: what they take up, and 「清空」.
class FromSizeRow extends _OfFiles {
  const FromSizeRow({super.key, required super.state, required this.style, super.phone, super.store});
  final TextStyle style;

  @override
  State<FromSizeRow> createState() => _FromSizeRowState();
}

class _FromSizeRowState extends _OfFilesState<FromSizeRow, int> {
  int? _bytes;
  var _clearing = false;

  @override
  Future<int> _get() => _store.bytes();

  @override
  void _keep(int got) => _bytes = got;

  Future<void> _clear() async {
    final w = context.rootWords;
    if (!await _sure(context, title: w.fromListClearAsk, ok: w.fromListClear, phone: widget.phone)) return;
    if (mounted) setState(() => _clearing = true);
    final left = (await _store.clear()).left;
    _state.copiesChanged();
    if (mounted) setState(() => _clearing = false);
    if (left) _tell(rootNow.fromListSomeNotDeleted);
  }

  @override
  Widget build(BuildContext context) {
    final bytes = _bytes;
    final w = context.rootWords;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
      child: Row(children: [
        Expanded(child: Text(bytes == null ? w.fromListTitle : '${w.fromListTitle} · ${sizeText(bytes)}', style: widget.style)),
        const SizedBox(width: 8),
        RappButton.secondary(
          key: const Key('from-clear'),
          label: w.fromListClear,
          onPressed: _clearing || (bytes ?? 0) == 0 ? null : _clear,
        ),
      ]),
    );
  }
}
