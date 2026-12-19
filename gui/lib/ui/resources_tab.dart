// 资源 tab of the side panel (S6 K13): every session's clipboard entries on top, this launch's
// file transfers below (running, then ended), then the files of other devices that are kept here, and the
// input history. Global lists live here and in the stream menu's corner, never on the stage.
import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../embed/composer_plus.dart';
import '../embed/session_port.dart';
import '../files/from_list.dart';
import '../history/history_list.dart';
import '../l10n/words.dart';
import 'controls.dart';
import 'lamp.dart';
import '../platform_caps.dart';
import '../view/reader.dart' show openView;
import '../view/share_link.dart' show boxOf, linkable, shareMenu;
import 'main_state.dart';
import 'other_fold.dart';
import 'resources_state.dart';
import 'scope.dart';
import 'tokens.dart';

class ResourcesTab extends StatelessWidget {
  const ResourcesTab({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final w = context.uiMWords;
        final r = state.resources;
        // What came from a session goes by the project it came in, else by its session's now (scope spec
        // §3.2, §6.2); pinned and restored entries are put in by hand and show everywhere.
        final scope = state.scope, projects = state.projects;
        final tags = recordTagger(projects); // one lookup per session per build, not per entry
        final clips = splitScope(r.clips, scope, projects, (e) => tags(e.project, e.key),
            always: (e) => e.pinned || e.key.isEmpty);
        final running = splitScope(r.running, scope, projects, (x) => tags(x.project, x.key));
        final ended = splitScope(r.ended, scope, projects, (x) => tags(x.project, x.key));
        final key = state.currentRecord?.key;
        final remote = state.currentRemote;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Expanded(
              child: _Half(
                title: w.resourcesTabClipboard,
                children: [
                  if (clips.inside.isEmpty && clips.outside.isEmpty) _Empty(w.resourcesTabNoClips),
                  for (final e in clips.inside) _ClipRow(key: Key('clip-${e.seq}'), state: state, entry: e),
                  OtherFold(
                    key: const ValueKey('other-fold-clips'),
                    count: clips.outside.length,
                    resetToken: state.scopeEpoch,
                    foldKey: 'other-clips',
                    children: [
                      for (final e in clips.outside) _ClipRow(key: Key('clip-${e.seq}'), state: state, entry: e),
                    ],
                  ),
                ],
              ),
            ),
            Divider(height: RappTokens.of(context).stroke, color: RappTokens.of(context).line),
            Expanded(
              child: _Half(
                title: w.resourcesTabFiles,
                children: [
                  _Sub(w.resourcesTabRunning),
                  if (running.inside.isEmpty && running.outside.isEmpty) _Empty(w.resourcesTabNoRunning),
                  for (final x in running.inside) _RunningRow(key: Key('run-${x.seq}'), state: state, row: x),
                  _Sub(w.resourcesTabEnded),
                  if (ended.inside.isEmpty && ended.outside.isEmpty) _Empty(w.resourcesTabNoEnded),
                  for (final x in ended.inside) _EndedRow(key: Key('ended-${x.seq}'), state: state, row: x),
                  OtherFold(
                    key: const ValueKey('other-fold-files'),
                    count: running.outside.length + ended.outside.length,
                    resetToken: state.scopeEpoch,
                    foldKey: 'other-files',
                    children: [
                      for (final x in running.outside) _RunningRow(key: Key('run-${x.seq}'), state: state, row: x),
                      for (final x in ended.outside) _EndedRow(key: Key('ended-${x.seq}'), state: state, row: x),
                    ],
                  ),
                ],
              ),
            ),
            Divider(height: RappTokens.of(context).stroke, color: RappTokens.of(context).line),
            Expanded(child: FromList(state: state)),
            Divider(height: RappTokens.of(context).stroke, color: RappTokens.of(context).line),
            Expanded(
              child: _Half(
                title: w.resourcesTabInputHistory,
                children: [
                  InputHistoryList(
                    history: state.history,
                    session: key,
                    host: key?.split('/').first,
                    onPut: remote == null ? null : (text) => putIntoComposer(remote, text),
                    onAddPhrase: touchPlatform(defaultTargetPlatform) ? state.addPhrase : null,
                    inScope: scope.filters ? (e) => inScope(scope, tags(e.projectId, e.session), projects) : null,
                    resetToken: state.scopeEpoch,
                    deviceName: state.knownName,
                  ),
                ],
              ),
            ),
          ],
        );
      },
    );
  }
}

class _Half extends StatelessWidget {
  const _Half({required this.title, required this.children});
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListView(
      padding: const EdgeInsets.fromLTRB(10, 8, 10, 8),
      children: [
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Text(title, style: TextStyle(color: t.muted, letterSpacing: t.labelSpacing * t.textSize)),
        ),
        ...children,
      ],
    );
  }
}

class _Sub extends StatelessWidget {
  const _Sub(this.text);
  final String text;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: 6, bottom: 2),
      child: Text(text, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
    );
  }
}

class _Empty extends StatelessWidget {
  const _Empty(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Text(text, style: TextStyle(color: RappTokens.of(context).muted)),
      );
}

/// The small tag of a clipboard entry; its border style says the kind (design language §3, K14):
/// text single solid, image dashed, files double, data dashed, other double and grey.
class KindTag extends StatelessWidget {
  const KindTag(this.kind, {super.key});
  final ClipKind kind;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final grey = kind == ClipKind.unsupported;
    final color = grey ? t.muted : t.text;
    final line = grey ? t.muted : t.line;
    final word = kindWord(kind, context.uiMWords);
    final label = Text(word, style: TextStyle(color: color));
    const pad = EdgeInsets.symmetric(horizontal: 6, vertical: 2);
    final radius = BorderRadius.circular(t.r);
    final Widget tag = switch (kind) {
      ClipKind.text => DecoratedBox(
          decoration: BoxDecoration(border: t.frame(line), borderRadius: radius),
          child: Padding(padding: pad, child: label),
        ),
      ClipKind.image || ClipKind.data => CustomPaint(
          painter: DashedOutline(line, t.r, width: t.stroke),
          child: Padding(padding: pad, child: label),
        ),
      ClipKind.files || ClipKind.unsupported => DecoratedBox(
          decoration: BoxDecoration(border: t.frame(line), borderRadius: radius),
          child: Padding(
            padding: const EdgeInsets.all(2),
            child: DecoratedBox(
              decoration: BoxDecoration(border: t.frame(line), borderRadius: radius),
              child: Padding(padding: pad, child: label),
            ),
          ),
        ),
    };
    return Semantics(label: word, excludeSemantics: true, child: tag);
  }
}

TextStyle _mono(RappTokens t) =>
    TextStyle(fontFamily: t.mono, fontFamilyFallback: t.monoFallback, color: t.text);

class _Card extends StatelessWidget {
  const _Card({required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(border: t.frame(t.line), borderRadius: BorderRadius.circular(t.r)),
      child: child,
    );
  }
}

class _ClipRow extends StatelessWidget {
  const _ClipRow({super.key, required this.state, required this.entry});
  final MainState state;
  final ClipEntry entry;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final e = entry;
    final blocked = state.copyBlockedWord(e);
    final w = context.uiMWords;
    return _Card(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              KindTag(e.kind),
              const SizedBox(width: 8),
              Expanded(
                child: Text(e.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: _mono(t)),
              ),
            ],
          ),
          const SizedBox(height: 2),
          Text('${e.source} · ${hhmm(e.at)}', style: TextStyle(color: t.muted)),
          const SizedBox(height: 6),
          Wrap(
            alignment: WrapAlignment.end,
            spacing: 8,
            runSpacing: 6,
            children: [
              RappButton.secondary(
                key: Key('pin-${e.seq}'),
                label: e.pinned ? w.resourcesTabUnpin : w.resourcesTabPin,
                onPressed: e.pinned || state.canPin(e) ? () => state.togglePin(e) : null,
              ),
              RappButton.secondary(
                key: Key('copy-${e.seq}'),
                label: blocked ?? w.resourcesTabCopyHere,
                onPressed: blocked == null ? () => state.copyLocal(e) : null,
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _RunningRow extends StatelessWidget {
  const _RunningRow({super.key, required this.state, required this.row});
  final MainState state;
  final TransferRow row;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final x = row;
    final frac = x.total > 0 ? (x.done / x.total).clamp(0.0, 1.0) : 0.0;
    return _Card(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const StatusLamp(Lamp.connecting),
              const SizedBox(width: 8),
              Text(x.down ? context.uiMWords.resourcesTabFromRemote : context.uiMWords.resourcesTabToRemote, style: TextStyle(color: t.muted)),
              const SizedBox(width: 8),
              Expanded(child: Text(x.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: _mono(t))),
              const SizedBox(width: 8),
              Text('${(frac * 100).floor()}%', style: _mono(t)),
            ],
          ),
          const SizedBox(height: 6),
          // Paper: green on a black track would not read on e-ink; the bar is framed on the white paper instead.
          if (t.eink)
            DecoratedBox(
              decoration: BoxDecoration(border: t.frame(t.text)),
              child: LinearProgressIndicator(value: frac, color: t.ok, backgroundColor: t.bg, minHeight: 6),
            )
          else
            LinearProgressIndicator(value: frac, color: t.on, backgroundColor: t.line, minHeight: 4),
          const SizedBox(height: 4),
          Row(
            children: [
              Expanded(child: Text(x.source, style: TextStyle(color: t.muted))),
              RappButton.secondary(
                key: Key('cancel-${x.seq}'),
                label: context.commonWords.cancel,
                onPressed: () => state.cancelTransfer(x),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _EndedRow extends StatelessWidget {
  const _EndedRow({super.key, required this.state, required this.row});
  final MainState state;
  final TransferRow row;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final x = row;
    final w = context.uiMWords;
    final done = x.state == TransferState.done;
    final size = done
        ? sizeText(x.total)
        : x.state == TransferState.cancelled
            ? w.resourcesTabCancelled
            : w.resourcesNotFinished;
    final at = x.endedAt;
    final path = x.path;
    // A computer makes a link for what came to it; a phone or tablet cannot, nor say which file of the other device it was.
    final me = caps.hasService && x.down && path != null && linkable(path) ? state.data.deviceId() : null;
    final link = me == null ? null : state.linkTarget(me, null, path!);
    Widget share(Future<void> Function() first, String label) => Builder(
          builder: (box) => RappButton.secondary(
            key: Key('share-${x.seq}'),
            label: w.resourcesTabShare,
            onPressed: () => shareMenu(context, file: first, link: link, at: boxOf(box), fileLabel: label),
          ),
        );
    return _Card(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Text(x.down ? '↓' : '↑', style: TextStyle(color: t.muted)),
              const SizedBox(width: 8),
              Expanded(child: Text(x.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: _mono(t))),
              const SizedBox(width: 8),
              Text(size, style: TextStyle(color: done ? t.text : t.muted)),
            ],
          ),
          const SizedBox(height: 2),
          Text('${x.source}${at == null ? '' : ' · ${hhmm(at)}'}', style: TextStyle(color: t.muted)),
          if (done && !x.down && x.kind == ClipKind.files) // K10: only a file lands in a folder on A
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Text('A：~/rapp/files/transfers/${x.name}', style: TextStyle(color: t.muted)),
            ),
          if (done && x.down && x.path != null)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Align(
                alignment: Alignment.centerRight,
                child: Wrap(
                  spacing: 8,
                  children: [
                    if (caps.fileActions) ...[
                      RappButton.secondary(
                        key: Key('open-${x.seq}'),
                        label: w.sessionModelOpen,
                        onPressed: () => state.openTransfer(x, view: (f) async {
                          if (context.mounted) await openView(context, f);
                        }),
                      ),
                      share(() => state.shareTransfer(x), w.resourcesTabShareFile),
                    ],
                    // A computer has no 分享 of its own: 显示位置 goes under the menu that has 分享外链.
                    if (link != null && !caps.fileActions)
                      share(() => state.reveal(x), w.resourcesTabShowLocation)
                    else
                      RappButton.secondary(
                        key: Key('reveal-${x.seq}'),
                        label: w.resourcesTabShowLocation,
                        onPressed: () => state.reveal(x),
                      ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}
