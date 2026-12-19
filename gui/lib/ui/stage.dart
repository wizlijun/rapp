// The stage: where the remote window sits; a placeholder while it is elsewhere (S1, detached).
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart' show Clipboard, ClipboardData;

import '../embed/composer_editor.dart';
import '../embed/composer_panel.dart';
import '../layout/cell_body.dart';
import '../l10n/words.dart';
import '../embed/remote_session.dart';
import '../embed/voice_button.dart' show VoiceHold;
import 'device_os.dart';
import 'lifecycle.dart';
import 'main_state.dart';
import 'offline_bar.dart';
import 'tokens.dart';
import 'unlock.dart';

/// The password dialog for [device]; a password sent goes through [MainState.unlock].
Future<void> requestUnlock(BuildContext context, MainState state, String device) async {
  if (state.windowsUserMode(device)) return;
  state.blurPicture();
  final request = await showUnlockDialog(
    context,
    store: state.unlockStore,
    device: device,
    name: state.deviceName(device),
    windows: state.deviceOs(device) == DeviceOs.windows,
  );
  if (request != null) {
    await state.unlock(device, request.password, remember: request.remember, auto: request.auto);
  }
}

/// A locked session wants the password: one dialog at a time. The Pad's MainWindow and the phone shell both use it.
mixin UnlockAsks<T extends StatefulWidget> on State<T> {
  StreamSubscription<String>? _asks;
  bool _asking = false;

  void listenUnlockAsks(MainState state) {
    _asks = state.unlockAsks.listen((device) async {
      if (_asking || !mounted) return;
      _asking = true;
      try {
        await requestUnlock(context, state, device);
      } finally {
        _asking = false;
      }
    });
  }

  void stopUnlockAsks() {
    _asks?.cancel();
    _asks = null;
  }
}

/// The offline bar for a frozen [rec]: 停止 while a try is pending, else 重连.
Widget offlineBarFor(MainState state, SessionRecord rec) => OfflineBar(
      text: offlineWords(rec, waiting: state.waitWordOf(rec)),
      onStop: rec.retry != null ? state.stopReconnectCurrent : null,
      reconnect: rec.phase == Phase.disconnected,
      onReconnect: state.hubUsable ? state.reconnectCurrent : null,
      connecting: rec.phase != Phase.disconnected,
    );

/// How far the soft keyboard reaches up over the stage's bottom: the key bar and the writing panel's layer stand
/// on its top edge. The keyboard's top edge is
/// measured from the view's bottom, and out of [fullscreen] the stage stands above the home bar (MainWindow's safe
/// area), so the bar's height comes off; in fullscreen the stage reaches the view's bottom, so nothing does.
double keyboardLift(MediaQueryData mq, {required bool fullscreen}) =>
    math.max(0.0, mq.viewInsets.bottom - (fullscreen ? 0.0 : mq.viewPadding.bottom));

class Stage extends StatelessWidget {
  const Stage({super.key, required this.state, this.composerEditor, this.fullscreen = false});
  final MainState state;

  /// MainWindow's fullscreen: the stage then runs to the view's bottom edge, under the home bar.
  final bool fullscreen;
  final ComposerEditor Function()? composerEditor;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final view = CellBody.resolve(context, state, state.currentKey, fullscreen: fullscreen);
        final rec = view.rec, rs = view.rs;
        return aboveStage(state.screenLineBar(rec, term: view.term && rs != null), LayoutBuilder(builder: (context, c) {
          // The stage's size drives A's window size (R12); overlays never change it, nor does the soft keyboard.
          state.stageSize(c.biggest);
          final keyboard = keyboardLift(MediaQuery.of(context), fullscreen: fullscreen);
          final stage = CellBody.frame(t, view);
          final overlays = stageOverlays(context,
              state: state, rec: rec, rs: rs, term: view.term, picture: view.picture, full: view.full, keyboard: keyboard,
              editor: composerEditor, screenLine: false);
          if (view.term && rs != null) {
            // The same tree whether the panel is open or not: the terminal stage is never remounted (its focus
            // would fight the panel's caret), and never moves (input-dock spec): the input dock floats over it.
            return Stack(children: [Positioned.fill(child: stage), ...overlays]);
          }
          return Stack(children: [stage, ...overlays]);
        }));
      },
    );
  }
}

/// [stage] under [bar] (SF-261211-04): the line that says who is on the screen takes its own row above the picture
/// instead of floating over its top, where A's menu bar or a window's toolbar is (and, on a layout, the cells' title
/// strips). With no bar the stage has the whole height, as before. The tree is the same either way, so the stage is
/// never remounted when the bar comes or goes.
Widget aboveStage(Widget? bar, Widget stage) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ?bar,
        Expanded(key: const ValueKey('stage-body'), child: stage),
      ],
    );

extension ScreenLineBarOf on MainState {
  /// The bar over [rec]'s stage that says who is on the screen; null when there is none to show. Never over a live
  /// terminal ([term]).
  Widget? screenLineBar(SessionRecord? rec, {bool term = false}) {
    if (term) return null;
    final line = screenLine(rec);
    return line == null ? null : _ScreenLineBar(line: line);
  }
}


/// What stands over the stage's body, after it in a [Stack]: the composer layer, the offline bar, the lock banner
/// and the host notice. The Pad's [Stage] and the phone's session view both lay these (one implementation).
/// [term] is a live or frozen terminal on show; [picture] a picture (live or frozen); [full] a body that fills the
/// stage (a terminal, the disconnected stage). [quick] false: no 快捷区 in the composer layer (the phone, 8a);
/// [bannerTop]: the offline bar, lock banner and host notice stand this far down (under the phone's floating 返回, 7c).
/// [screenLine] false: the line that says who is on the screen is not among them; the caller lays it above the stage
/// with [aboveStage] (the Pad's [Stage] and the layout do, so it never covers the picture's top).
List<Widget> stageOverlays(
  BuildContext context, {
  required MainState state,
  required SessionRecord? rec,
  required RemoteSession? rs,
  required bool term,
  required bool picture,
  required bool full,
  required double keyboard,
  ComposerEditor Function()? editor,
  Widget Function(BuildContext context, VoiceHold? hold, double bottom)? phoneStack,
  bool quick = true,
  double bannerTop = 0,
  bool screenLine = true,
}) {
  if (term && rs != null) {
    final bar = rec != null && rec.frozen ? offlineBarFor(state, rec) : null;
    return [
      // Keyed, as the composer layer's parts are: the bar coming or going never remounts the hold to talk (voice-keep).
      if (bar != null) Positioned(key: const ValueKey('stage-offline'), top: bannerTop, left: 0, right: 0, child: bar),
      ...composerLayer(
          state: state, session: rs, port: state.portOf(rs.sid)!, keyboard: keyboard, editor: editor, phoneStack: phoneStack, quick: quick),
    ];
  }
  final port = state.port;
  final banner = state.lockBanner;
  final notice = state.hostNotice;
  final offline = rec != null && rec.frozen && picture ? offlineBarFor(state, rec) : null;
  final screen = screenLine ? state.screenLine(rec) : null;
  final (bannerFill, bannerInk) = bannerColors(RappTokens.of(context));
  final layer = !full && (picture || (rs != null && rs.detached)) && rs != null && port != null;
  return [
    if (layer)
      ...composerLayer(
          state: state, session: rs, port: port, keyboard: keyboard, editor: editor, phoneStack: phoneStack, quick: quick),
    if (offline != null || banner != null || notice != null || screen != null)
      Positioned(
        top: bannerTop, left: 0, right: 0,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ?offline,
            if (screen != null) _ScreenLineBar(line: screen),
            if (banner != null)
              Material(
                color: bannerFill,
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
                  child: Row(children: [
                    Expanded(child: Text(banner.text, style: TextStyle(color: bannerInk))),
                    // Raw TextButton on purpose: it sits on the yellow banner, so its ink is fixed black.
                    if (banner.action.isNotEmpty)
                      TextButton(
                        style: TextButton.styleFrom(foregroundColor: bannerInk),
                        onPressed: () => requestUnlock(context, state, rec!.id),
                        child: Text(banner.action),
                      ),
                  ]),
                ),
              ),
            if (notice != null) _HostNoticeBar(state: state, notice: notice),
          ],
        ),
      ),
  ];
}

/// 「屏幕：bruce」 over a following desktop's picture, with 「看 bruce 的桌面」 or 「看屏幕」 on its right; when the
/// system component is missing, why the screen cannot be seen and the command that installs it.
class _ScreenLineBar extends StatelessWidget {
  const _ScreenLineBar({required this.line});
  final ScreenLine line;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = TextStyle(color: t.text, fontSize: 13);
    return Material(
      key: const Key('screen-line'),
      color: t.float.first,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 2),
        child: Row(children: [
          Expanded(
            child: Wrap(crossAxisAlignment: WrapCrossAlignment.center, spacing: 8, children: [
              Text(line.text, style: style),
              if (line.command != null) ...[
                SelectableText(line.command!, key: const Key('screen-line-command'), style: style.copyWith(fontFamily: t.mono)),
                IconButton(
                  key: const Key('screen-line-copy'),
                  tooltip: context.uiMWords.stageCopyCommand,
                  iconSize: 16,
                  visualDensity: VisualDensity.compact,
                  color: t.muted,
                  onPressed: () => Clipboard.setData(ClipboardData(text: line.command!)),
                  icon: const Icon(Icons.copy),
                ),
              ],
            ]),
          ),
          if (line.action != null)
            TextButton(key: const Key('screen-line-action'), onPressed: line.onAction, child: Text(line.action!)),
        ]),
      ),
    );
  }
}

/// The lock banner's and the host notice's fill and words: black words on yellow; in Paper white words on a solid
/// black bar (no pale fill on e-ink).
(Color, Color) bannerColors(RappTokens t) => t.eink ? (t.text, t.bg) : (const Color(0xffffe7a3), Colors.black87);

/// A v13 host notice over the picture, in the lock banner's colours: what A did, and what to do about it.
class _HostNoticeBar extends StatelessWidget {
  const _HostNoticeBar({required this.state, required this.notice});
  final MainState state;
  final HostNotice notice;

  @override
  Widget build(BuildContext context) {
    // Raw TextButtons on purpose: they sit on the yellow banner, so their ink is fixed black.
    final t = RappTokens.of(context);
    final (fill, ink) = bannerColors(t);
    final style = TextButton.styleFrom(foregroundColor: ink);
    return Material(
      key: const Key('host-notice'),
      color: fill,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
        child: Row(children: [
          Expanded(child: Text(notice.text, style: TextStyle(color: ink))),
          if (notice.desktop)
            TextButton(style: style, onPressed: state.noticeDesktop, child: Text(context.uiMWords.stageHandleOnDesktop)),
          if (notice.dismissable)
            TextButton(style: style, onPressed: state.noticeDismiss, child: Text(context.uiMWords.stageDismissIt)),
          if (notice.bundle != null)
            TextButton(style: style, onPressed: state.noticeOpen, child: Text(context.uiMWords.stageOpen)),
          IconButton(
            tooltip: context.uiMWords.stageCloseNotice,
            iconSize: 16,
            color: t.eink ? ink : Colors.black54,
            onPressed: state.closeHostNotice,
            icon: const Icon(Icons.close),
          ),
        ]),
      ),
    );
  }
}

/// Paints [child] moved by under a device pixel, so its top-left lands on one: whatever it snaps in
/// its own coordinates is then snapped on the screen too, wherever the layout put it.
class PixelSnap extends SingleChildRenderObjectWidget {
  const PixelSnap({super.key, required super.child});

  @override
  RenderObject createRenderObject(BuildContext context) =>
      RenderPixelSnap(MediaQuery.devicePixelRatioOf(context));

  @override
  void updateRenderObject(BuildContext context, RenderPixelSnap renderObject) => renderObject.dpr = MediaQuery.devicePixelRatioOf(context);
}

class RenderPixelSnap extends RenderProxyBox {
  RenderPixelSnap(this._dpr);

  double _dpr;
  set dpr(double v) {
    if (v == _dpr) return;
    _dpr = v;
    markNeedsPaint();
  }

  Offset _shift = Offset.zero;

  @override
  void paint(PaintingContext context, Offset offset) {
    final g = localToGlobal(Offset.zero);
    double snap(double v) => (v * _dpr).roundToDouble() / _dpr;
    _shift = Offset(snap(g.dx), snap(g.dy)) - g;
    super.paint(context, offset + _shift);
  }

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) => result.addWithPaintOffset(
        offset: _shift,
        position: position,
        hitTest: (result, p) => super.hitTestChildren(result, position: p),
      );

  @override
  void applyPaintTransform(RenderBox child, Matrix4 transform) => transform.translateByDouble(_shift.dx, _shift.dy, 0, 1);
}
