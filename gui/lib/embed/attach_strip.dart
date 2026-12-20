// The attachments a text terminal's writing panel holds, in one row above its box (session-resources spec §15): an image as a
// thumbnail, another file as its icon and name, each with ✕. The text keeps a chip where each one stands.
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'composer_float.dart' show composerNoDrag;
import 'composer_model.dart';
import 'composer_panel.dart' show seeThroughBox;
import 'session_port.dart' show BlockChip;

/// A thumbnail's height, at every zoom of the panel.
const _thumb = 48.0;

/// The row with its gap to what is under it: the items have a 1 px border around them.
const attachStripHeight = _thumb + 2 + _gap;
const _gap = 8.0;

/// [name], or when it does not fit the most of it that does, the middle left out: the extension stays whole.
String cutMiddle(String name, bool Function(String s) fits) {
  if (fits(name)) return name;
  final all = name.characters.toList();
  final dot = all.lastIndexOf('.');
  final ext = dot > 0 && all.length - dot <= 8 ? all.length - dot : 0;
  String keep(int n) {
    final tail = math.min(n, ext + math.max(0, n - ext) ~/ 3);
    return '${all.take(n - tail).join()}…${all.skip(all.length - tail).join()}';
  }

  var low = 0, high = all.length - 1;
  while (low < high) {
    final n = (low + high + 1) ~/ 2;
    fits(keep(n)) ? low = n : high = n - 1;
  }
  return keep(low);
}

/// [text] as [cutMiddle] has it for one line [max] wide in [style].
String cutToWidth(BuildContext context, String text, TextStyle style, double max) {
  final painter =
      TextPainter(textDirection: Directionality.of(context), textScaler: MediaQuery.textScalerOf(context), maxLines: 1);
  final shown = cutMiddle(text, (s) {
    painter
      ..text = TextSpan(text: s, style: style)
      ..layout();
    return painter.width <= max;
  });
  painter.dispose();
  return shown;
}

IconData attachIcon(String name) {
  final dot = name.lastIndexOf('.');
  return switch (dot < 0 ? '' : name.substring(dot + 1).toLowerCase()) {
    'png' || 'jpg' || 'jpeg' || 'gif' || 'webp' || 'bmp' || 'heic' || 'heif' || 'tif' || 'tiff' || 'svg' => Icons.image_outlined,
    'pdf' => Icons.picture_as_pdf_outlined,
    'zip' || 'gz' || 'tgz' || 'tar' || 'bz2' || 'xz' || 'zst' || '7z' || 'rar' => Icons.folder_zip_outlined,
    'mp4' || 'mov' || 'm4v' || 'mkv' || 'avi' || 'webm' => Icons.movie_outlined,
    'mp3' || 'm4a' || 'wav' || 'aac' || 'flac' || 'ogg' => Icons.audio_file_outlined,
    'xls' || 'xlsx' || 'csv' || 'tsv' || 'numbers' => Icons.table_chart_outlined,
    'txt' || 'md' || 'log' || 'rtf' || 'doc' || 'docx' || 'pages' => Icons.description_outlined,
    _ => Icons.insert_drive_file_outlined,
  };
}

class AttachStrip extends StatelessWidget {
  const AttachStrip({super.key, required this.model});

  final ComposerModel model;

  void _remove(BuildContext context, BlockChip b) {
    model.removeBlock(b.n);
    // A click took the keys from the Mac's editor; on a touch platform the keyboard stays as it is.
    if (!touchPlatform(Theme.of(context).platform)) model.wantFocus();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: model,
        builder: (context, _) {
          final held = model.attachments;
          if (held.isEmpty) return const SizedBox.shrink();
          // Part of the field for taps, so ✕ leaves it the caret; a drag here scrolls and never moves the panel.
          return TextFieldTapRegion(
            child: MetaData(
              metaData: composerNoDrag,
              behavior: HitTestBehavior.translucent,
              child: Container(
                height: attachStripHeight,
                padding: const EdgeInsets.only(bottom: _gap),
                child: LayoutBuilder(
                  builder: (context, c) => ScrollConfiguration(
                    // A mouse too: its wheel does not scroll sideways.
                    behavior: ScrollConfiguration.of(context).copyWith(dragDevices: PointerDeviceKind.values.toSet()),
                    child: ListView.separated(
                      scrollDirection: Axis.horizontal,
                      padding: EdgeInsets.zero,
                      itemCount: held.length,
                      separatorBuilder: (_, _) => const SizedBox(width: _gap),
                      itemBuilder: (context, i) => _item(context, held[i], c.maxWidth),
                    ),
                  ),
                ),
              ),
            ),
          );
        },
      );

  /// One attachment, never wider than the row ([width]).
  Widget _item(BuildContext context, BlockChip b, double width) {
    final t = RappTokens.of(context);
    final name = b.name ?? b.label;
    final icon = Icon(attachIcon(name), size: 20, color: t.muted);
    return Container(
      key: ValueKey(b.n),
      decoration: seeThroughBox(t),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (b.kind == 'image')
            Semantics(
              label: name,
              child: ClipRRect(
                borderRadius: BorderRadius.circular(t.r),
                child: ConstrainedBox(
                  constraints: const BoxConstraints(minWidth: 32, maxWidth: 96),
                  // Decoded at the size it is shown: a photo in full is 48 MB.
                  child: Image.file(
                    File(b.path!),
                    height: _thumb,
                    cacheHeight: (_thumb * MediaQuery.devicePixelRatioOf(context)).round(),
                    fit: BoxFit.cover,
                    excludeFromSemantics: true,
                    errorBuilder: (_, _, _) => SizedBox(width: _thumb, height: _thumb, child: Center(child: icon)),
                  ),
                ),
              ),
            )
          else ...[
            const SizedBox(width: 12),
            icon,
            const SizedBox(width: 8),
            _name(context, t, name, width - 2 - 12 - 20 - 8 - 48),
          ],
          // A node of its own: else the name above and this would be read as one button.
          Semantics(
            container: true,
            child: RappButton.quiet(label: context.embedWords.attachStripRemove(name), icon: Icons.close, onPressed: () => _remove(context, b)),
          ),
        ],
      ),
    );
  }

  Widget _name(BuildContext context, RappTokens t, String name, double room) {
    final style = DefaultTextStyle.of(context).style.merge(TextStyle(color: t.text));
    final max = math.max(0.0, math.min(MediaQuery.textScalerOf(context).scale(180), room));
    final shown = cutToWidth(context, name, style, max);
    return ConstrainedBox(
      constraints: BoxConstraints(maxWidth: max),
      child: Text(shown, semanticsLabel: name, maxLines: 1, overflow: TextOverflow.ellipsis, style: style),
    );
  }
}
