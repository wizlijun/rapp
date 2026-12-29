// 你的头像 (owner-face spec 2026-12-29 §3): in 全局设置 (Mac, Pad) and the phone's 设置. The owner's picture in a circle
// (none: the first letter of their name), 选一张图 / 换一张 and 清掉. The picture is cut to a square and made 256 px (smaller
// until it is 64 KB or less) before it is kept; it goes to all the owner's devices like 它叫你 (OwnerFaceDoc).
import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../roundtable/roundtable_scene.dart' show rtInitial;
import '../state/owner_face_doc.dart';
import '../ui/controls.dart';
import '../ui/say_bar.dart';
import '../ui/tokens.dart';
import 'section_card.dart';

/// Lets the owner pick a picture file: its bytes, or null when nothing was picked. Throws a [FormatException] with the
/// words to show when the file cannot be read.
typedef OwnerFacePick = Future<Uint8List?> Function();

/// The row in a card of its own, for 「全局设置」 (Pad, Mac).
class OwnerFaceSection extends StatelessWidget {
  const OwnerFaceSection({super.key, required this.doc, this.pick, this.name, this.make = ownerFacePng});
  final OwnerFaceDoc doc;
  final OwnerFacePick? pick;
  final String? name;
  final Future<Uint8List> Function(Uint8List raw) make;

  @override
  Widget build(BuildContext context) =>
      SectionCard(title: context.rootWords.ownerFaceSection, children: [OwnerFaceRow(doc: doc, pick: pick, name: name, make: make)]);
}

/// The picture, the words under it and the buttons. [pick] null (no way to pick a file here): 清掉 only.
/// [name]: what the owner's seat says (its first letter stands in for no picture).
class OwnerFaceRow extends StatefulWidget {
  const OwnerFaceRow({super.key, required this.doc, this.pick, this.name, this.make = ownerFacePng});
  final OwnerFaceDoc doc;
  final OwnerFacePick? pick;
  final String? name;

  /// Makes the picture kept out of the file's bytes ([ownerFacePng]; tests pass their own).
  final Future<Uint8List> Function(Uint8List raw) make;

  @override
  State<OwnerFaceRow> createState() => _OwnerFaceRowState();
}

class _OwnerFaceRowState extends State<OwnerFaceRow> {
  bool _busy = false;

  Future<void> _pick() async {
    final pick = widget.pick;
    if (pick == null || _busy) return;
    final bar = ScaffoldMessenger.maybeOf(context);
    final w = context.rootWords;
    setState(() => _busy = true);
    String? why;
    try {
      final raw = await pick();
      if (raw != null) widget.doc.set(await widget.make(raw));
    } on FormatException catch (e) {
      why = e.message;
    } catch (e) {
      why = '$e';
    } finally {
      if (mounted) setState(() => _busy = false);
    }
    if (why != null) sayBar(bar, w.ownerFaceFailed(why));
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: widget.doc,
        builder: (context, _) {
          final t = RappTokens.of(context);
          final w = context.rootWords;
          final base = Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12);
          final png = widget.doc.bytes;
          final name = widget.name?.trim() ?? '';
          final face = Container(
            key: const Key('owner-face-picture'),
            width: 64,
            height: 64,
            clipBehavior: Clip.antiAlias,
            alignment: Alignment.center,
            // The ring over the picture: all round alike, never half under it.
            decoration: const BoxDecoration(shape: BoxShape.circle),
            foregroundDecoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: t.line, width: 1.5)),
            child: png != null
                ? Image.memory(png, key: ValueKey(widget.doc.tag), width: 64, height: 64, fit: BoxFit.cover, gaplessPlayback: true)
                : name.isEmpty
                    ? Icon(Icons.person_outline, color: t.muted, size: 30)
                    : Text(rtInitial(name), key: const Key('owner-face-initial'), style: TextStyle(fontSize: 26, color: t.text)),
          );
          return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
            Row(children: [
              face,
              const SizedBox(width: 12),
              Expanded(
                child: Text(png == null ? w.ownerFaceNone : w.ownerFaceNote,
                    key: const Key('owner-face-note'), style: base.copyWith(color: t.muted)),
              ),
            ]),
            const SizedBox(height: 8),
            Wrap(spacing: 8, runSpacing: 8, children: [
              if (widget.pick != null)
                RappButton.secondary(
                  key: const Key('owner-face-pick'),
                  label: png == null ? w.ownerFacePick : w.ownerFaceChange,
                  onPressed: _busy ? null : () => unawaited(_pick()),
                ),
              if (png != null)
                RappButton.quiet(key: const Key('owner-face-clear'), label: w.ownerFaceClear, onPressed: _busy ? null : () => widget.doc.set(null)),
            ]),
          ]);
        },
      );
}
