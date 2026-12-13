// The page of a video's preview on a phone or tablet: what it is, 「播放」 by the system's player, and 「原视频」 to get the file
// itself (session-resources spec §18, 12–13). No player of its own. Tokens only.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show PlatformException;

import '../mobile_channel.dart';
import '../phone/widgets.dart' show phoneTap;
import '../ui/controls.dart';
import '../ui/load_row.dart' show memBytes;
import '../ui/tokens.dart';
import 'browser.dart';
import 'share_link.dart' show boxOf, shareMenu;
import 'show_copy.dart';
import 'viewer_page.dart' show KeepKeys, askForOriginal;
import '../ui/alert_marks.dart';

class VideoPreviewPage extends StatefulWidget {
  const VideoPreviewPage(this.file, {super.key, this.play});

  /// It has a [ViewFile.preview].
  final ViewFile file;

  /// Plays a file that is here; null: the system's player.
  final Future<void> Function(String path)? play;

  @override
  State<VideoPreviewPage> createState() => _VideoPreviewPageState();
}

/// '预览视频 · 720p · 12 MB（原视频 340 MB）', without what is not known.
String _label(PreviewOf p) {
  final (w, h) = (p.width ?? 0, p.height ?? 0);
  final orig = p.orig;
  return [
    '预览视频',
    if (w > 0 && h > 0) '${w < h ? w : h}p',
    '${memBytes(p.bytes)}${orig == null ? '' : '（原视频 ${memBytes(orig)}）'}',
  ].join(' · ');
}

class _VideoPreviewPageState extends State<VideoPreviewPage> {
  late final PreviewOf _preview = widget.file.preview!;

  /// The file itself, once it is here.
  String? _original;

  /// Says that what is played is a copy from before.
  late String? _stale = widget.file.staleLine;

  /// The original is being got, or opened on its device.
  var _waiting = false;

  @override
  void dispose() {
    if (_waiting) _preview.original.stop();
    super.dispose();
  }

  void _tell(String text) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
  }

  Future<void> _play(String path) async {
    try {
      await (widget.play ?? mobileChannel.openFile)(path);
    } on PlatformException {
      _tell('没有能播放它的应用');
    } catch (_) {
      _tell('没有打开');
    }
  }

  /// The menu under the button, whose [at] is given.
  Future<void> _share(BuildContext at) => shareMenu(context, file: _shareFile, link: widget.file.link, at: boxOf(at));

  Future<void> _shareFile() async {
    try {
      await mobileChannel.share(_original ?? widget.file.path);
    } catch (_) {
      _tell('没有分享出去');
    }
  }

  /// Gets the file itself and plays it; from then on it is what is played and shared.
  Future<void> _getOriginal() async {
    final original = _preview.original;
    setState(() => _waiting = true);
    final path = await original.fetch(
        confirm: (size) async => mounted && await askForOriginal(context, nameOf(widget.file.source), size, key: 'video-original'));
    if (!mounted) return;
    final note = original.note.value;
    setState(() {
      _waiting = false;
      if (path != null) {
        _original = path;
        _stale = note;
      }
    });
    if (path != null) {
      await _play(path);
    } else if (note != null) {
      _tell(note);
    }
  }

  /// Has the device of the original open it; this page goes when the app went to the session that did.
  Future<void> _openThere() async {
    setState(() => _waiting = true);
    final told = await _preview.original.openThere();
    if (!mounted) return;
    setState(() => _waiting = false);
    if (told == null) {
      await Navigator.of(context).maybePop();
    } else if (told.isNotEmpty) {
      _tell(told);
    }
  }

  Widget _top(String name, String label, VoidCallback onTap, TextStyle? style) => InkWell(
        key: Key('video-$name'),
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minWidth: phoneTap, minHeight: phoneTap),
          alignment: Alignment.center,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Text(label, style: style),
        ),
      );

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    final muted = style?.copyWith(color: t.muted);
    final original = _original, stale = _stale, gap = SizedBox(height: controlGapOf(context));
    return Scaffold(
      backgroundColor: t.bg,
      body: KeepKeys(
        child: SafeArea(
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            // As much as an app bar lets its letters grow: the buttons must all fit.
            MediaQuery.withClampedTextScaling(
              maxScaleFactor: 1.3,
              child: Row(children: [
                _top('back', '返回', () => Navigator.of(context).maybePop(), style),
                Expanded(
                  child: Text(nameOf(widget.file.source),
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: style?.copyWith(fontWeight: FontWeight.w600)),
                ),
                Builder(builder: (at) => _top('share', '分享', () => _share(at), style)),
                _top('done', '完成', () => closeBrowser(context), style),
              ]),
            ),
            Divider(height: t.stroke, color: t.line),
            Expanded(
              child: SingleChildScrollView(
                padding: const EdgeInsets.all(16),
                child: ControlMetrics(
                  minHeight: phoneTap,
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(_label(_preview), style: style),
                    if (stale != null) ...[gap, alertText(context, stale, style: style)],
                    if (_waiting)
                      ValueListenableBuilder(
                        valueListenable: _preview.original.note,
                        // Nothing is said while the person is asked about its size.
                        builder: (_, note, _) => note == null
                            ? const SizedBox.shrink()
                            : Padding(
                                padding: EdgeInsets.only(top: controlGapOf(context)),
                                child: Wrap(spacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
                                  Text(note, style: muted),
                                  RappButton.quiet(
                                      key: const Key('video-original-stop'), label: '取消', onPressed: _preview.original.stop),
                                ]),
                              ),
                      )
                    else if (original != null) ...[gap, Text('原视频取到了', style: muted)],
                    const SizedBox(height: 16),
                    Wrap(spacing: 8, runSpacing: 8, children: [
                      RappButton.primary(key: const Key('video-play'), label: '播放', onPressed: () => _play(original ?? widget.file.path)),
                      if (original == null) ...[
                        RappButton.secondary(
                            key: const Key('video-original'), label: '原视频', onPressed: _waiting ? null : _getOriginal),
                        if (_preview.opens)
                          RappButton.secondary(
                              key: const Key('video-there'), label: '在远端打开', onPressed: _waiting ? null : _openThere),
                      ],
                    ]),
                  ]),
                ),
              ),
            ),
          ]),
        ),
      ),
    );
  }
}
