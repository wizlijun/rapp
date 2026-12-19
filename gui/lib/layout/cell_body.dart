// What one session draws in a cell of the stage (or on the whole stage): the picture, the terminal, the
// frozen or disconnected stage, the detached placeholder. Stage draws one; the layout grid draws one per cell.
import 'package:flutter/material.dart';

import '../embed/picture.dart';
import '../embed/remote_session.dart';
import '../embed/session_port.dart';
import '../term/end_term_dialog.dart';
import '../term/term_id.dart';
import '../term/term_stage.dart';
import '../ui/controls.dart';
import '../ui/disconnected_stage.dart';
import '../ui/lamp.dart';
import '../ui/lifecycle.dart';
import '../ui/main_state.dart';
import '../ui/password_prompt.dart';
import '../ui/session_model.dart';
import '../ui/stage.dart' show PixelSnap, keyboardLift;
import '../ui/tokens.dart';
import '../l10n/words.dart';

/// What [CellBody.resolve] decided for one session: the [body] and the flags the stage's frame and overlays need.
class CellView {
  const CellView({
    required this.body,
    required this.picture,
    required this.full,
    required this.term,
    required this.rec,
    required this.rs,
  });
  final Widget body;

  /// A picture (live or frozen) is on show.
  final bool picture;

  /// The body fills the cell: no padding.
  final bool full;

  /// A live or frozen terminal is on show: the composer floats over it.
  final bool term;
  final SessionRecord? rec;
  final RemoteSession? rs;
}

class CellBody extends StatelessWidget {
  /// [focused] false: the cell is not the focus, so its first press only calls [onWake] (D16) and a terminal does
  /// not ask the remote for its size (D13). [fit] false forces the terminal's fit off whatever the pref says.
  /// The size this cell is laid out at goes to [MainState.cellSize]; only the focus cell's reaches a resize policy.
  const CellBody(this.state, this.sessionKey, {super.key, this.focused = true, this.onWake, this.fit = true});
  final MainState state;
  final String sessionKey;
  final bool focused;
  final VoidCallback? onWake;
  final bool fit;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final view = resolve(context, state, sessionKey, focused: focused, onWake: onWake, fit: fit && focused);
        return LayoutBuilder(builder: (context, c) {
          state.cellSize(sessionKey, c.biggest);
          return frame(t, view);
        });
      },
    );
  }

  /// The body's frame: centred, padded unless the body fills the cell, in the text colour.
  static Widget frame(RappTokens t, CellView v) => Container(
        key: const Key('stage'),
        alignment: Alignment.center,
        padding: v.picture || v.full ? EdgeInsets.zero : const EdgeInsets.all(16),
        child: DefaultTextStyle.merge(
          style: TextStyle(color: t.text),
          child: v.body,
        ),
      );

  /// Picks what to draw for [key] (null: no session), in the order the stage always did.
  static CellView resolve(
    BuildContext context,
    MainState state,
    String? key, {
    bool fullscreen = false,
    bool focused = true,
    VoidCallback? onWake,
    bool fit = true,
  }) {
    final t = RappTokens.of(context);
    final theme = Theme.of(context).textTheme;
    final problem = state.hubProblem;
    final cur = key == null ? null : state.entryOfKey(key);
    Widget body;
    var picture = false;
    var full = false; // the body fills the stage: no padding
    var live = false; // a live Picture or TermStage: it gates its own first press
    var term = false; // a live terminal: the composer floats over it
    final rec = key == null ? null : state.recordFor(key);
    final rs = rec == null ? null : state.remoteOfRecord(rec);
    RemoteWindow? win;
    if (rs != null && rs.ready) {
      for (final w in rs.windows) {
        if (w.id == rs.currentWindow && w.hasPicture) win = w;
      }
    }
    if (problem != null) {
      body = Text(problem, textAlign: TextAlign.center);
    } else if (cur == null) {
      body = ShrinkToFit(Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(context.phoneWords.layoutCellBodyEmpty,
              textAlign: TextAlign.center),
          const SizedBox(height: 12),
          RappButton.secondary(label: context.phoneWords.layoutCellBodyOpenPanel, onPressed: state.togglePanel),
        ],
      ));
    } else if (rec != null && rec.frozen && rs != null && !rs.detached && win != null &&
        state.termPort?.owns(rs.sid) != true) {
      // A network drop: the same Picture, frozen, under the offline bar (never input, never a resize).
      picture = true;
      body = Picture(state: state, session: rs, window: win, frozen: true,
          keyboard: keyboardLift(MediaQuery.of(context), fullscreen: fullscreen),
          asleep: !focused, onWake: onWake);
    } else if (rs != null && state.termPort?.owns(rs.sid) == true && ((rec?.phase == Phase.live && rec?.lastSid == null) || (rec?.frozen == true && !rs.detached && rs.windows.isNotEmpty))) {
      // A terminal (live, or frozen by a network drop): its box lines need whole device pixels.
      full = true;
      term = true;
      live = true;
      body = PixelSnap(child: TermStage(
          state: state,
          session: rs,
          port: state.termPort!,
          frozen: rec?.frozen == true,
          keyboard: keyboardLift(MediaQuery.of(context), fullscreen: fullscreen),
          fit: fit ? null : false,
          asleep: !focused,
          onWake: onWake,
        ));
    } else if (rec != null && (rec.phase == Phase.disconnected || rec.lastSid != null)) {
      // Dead, or reconnecting until the new picture swaps in (R10): the old frame under stripes.
      // Never input, never a resize (R25).
      full = true;
      body = DisconnectedStage(
        session: rs,
        reason: disconnectWord(rec.reason),
        reconnectWord: reconnectLabel(rec.reason),
        connecting: rec.phase != Phase.disconnected,
        onReconnect: state.hubUsable ? state.reconnectCurrent : null,
        retrying: rec.retry != null,
        waiting: state.waitWordOf(rec),
        onStop: state.stopReconnectCurrent,
        onEnd: state.endCurrent,
        sessionKey: rec.key,
        onEnterPassword: enterPasswordFor(context, state, rec),
      );
    } else if (rs != null && !rs.detached && win != null) {
      picture = true;
      live = true;
      body = Picture(state: state, session: rs, window: win,
          keyboard: keyboardLift(MediaQuery.of(context), fullscreen: fullscreen),
          asleep: !focused, onWake: onWake);
    } else if (!(rs != null && rs.detached) && (cur.lamp == Lamp.connecting || rs != null)) {
      body = ShrinkToFit(wraps: false, Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          StatusLamp(cur.lamp),
          const SizedBox(width: 8),
          Text(context.phoneWords.layoutCellBodyConnecting),
        ],
      ));
    } else {
      final word = routeWord(cur.path, forced: state.forcedRelay(cur.id));
      final path = word.isEmpty ? null : word;
      body = ShrinkToFit(CustomPaint(
        foregroundPainter: _DashedBorder(t.line, width: t.stroke),
        child: Padding(
          padding: const EdgeInsets.all(32),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(cur.appName,
                  style: theme.titleLarge
                      ?.copyWith(fontWeight: FontWeight.w600)),
              const SizedBox(height: 8),
              Text(
                '${context.phoneWords.layoutCellBodyOwnWindow(cur.appName, cur.device)}'
                '${path == null ? '' : ' · $path'}',
                textAlign: TextAlign.center,
                style: TextStyle(color: t.muted),
              ),
              const SizedBox(height: 16),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                alignment: WrapAlignment.center,
                children: [
                  // A disconnected session has no window of its own to switch to.
                  if (rec?.phase != Phase.disconnected)
                    RappButton.primary(
                      key: const Key('focus-button'),
                      label: context.phoneWords.layoutCellBodyFocusWindow,
                      onPressed: state.focusCurrent,
                    ),
                  if (rs != null && rs.detached)
                    RappButton.secondary(
                      key: const Key('attach-button'),
                      label: context.phoneWords.layoutCellBodyAttach,
                      onPressed: state.attach,
                    ),
                  // Keyed per session: an armed confirm never carries
                  // over to the session that becomes current next.
                  KeyedSubtree(
                    key: ValueKey('end:${cur.key}'),
                    child: ConfirmButton(
                      key: const Key('end-button'),
                      // A text terminal's 「关闭」 only stops viewing it.
                      label: isTermApp(cur.app) ? context.commonWords.close : context.phoneWords.layoutCellBodyEndSession,
                      onConfirmed: state.endCurrent,
                    ),
                  ),
                  if (state.canEndTerm(cur.key))
                    RappButton.danger(
                      key: const Key('end-term-button'),
                      label: context.phoneWords.layoutCellBodyEndTerminal,
                      onPressed: () => askEndTerm(context, state, cur.key),
                    ),
                ],
              ),
            ],
          ),
        ),
      ));
    }
    if (!focused && !live) {
      // Not the focus and nothing that gates its own press: a press only wakes the cell, the body's buttons
      // (重连, 结束会话 ...) act on the focus session and are absorbed.
      body = Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: (_) => onWake?.call(),
        child: AbsorbPointer(child: body),
      );
    }
    return CellView(body: body, picture: picture, full: full, term: term, rec: rec, rs: rs);
  }
}

/// A body that is not a picture or a terminal, shrunk to fit a cell too small for it (never grown). [wraps]: its
/// text wraps at the width it is given, as it did before, and only what is still too tall is shrunk; else it is one
/// line, shrunk when too wide.
class ShrinkToFit extends StatelessWidget {
  const ShrinkToFit(this.child, {super.key, this.wraps = true});
  final Widget child;
  final bool wraps;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, c) => FittedBox(
          fit: BoxFit.scaleDown,
          child: wraps && c.hasBoundedWidth ? ConstrainedBox(constraints: BoxConstraints(maxWidth: c.maxWidth), child: child) : child,
        ),
      );
}

class _DashedBorder extends CustomPainter {
  _DashedBorder(this.color, {this.width = 1});
  final Color color;

  /// [RappTokens.stroke]: 2 in Paper.
  final double width;

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..strokeWidth = width;
    const dash = 6.0, gap = 4.0;
    void line(Offset a, Offset b) {
      final d = b - a;
      final len = d.distance;
      final u = d / len;
      for (var x = 0.0; x < len; x += dash + gap) {
        canvas.drawLine(a + u * x, a + u * (x + dash).clamp(0, len), p);
      }
    }

    final r = Offset.zero & size;
    line(r.topLeft, r.topRight);
    line(r.topRight, r.bottomRight);
    line(r.bottomRight, r.bottomLeft);
    line(r.bottomLeft, r.topLeft);
  }

  @override
  bool shouldRepaint(_DashedBorder o) => o.color != color || o.width != width;
}
