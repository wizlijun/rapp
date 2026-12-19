/// The phone's in-session view (V1b Task 8): the existing stage widgets, never the Pad's `Stage`.
/// A text terminal asks with `fit: false`, so A's rows and columns stay as they are (S4, F11). Over it, the Pad's
/// composer layer, lock banner and host notice (R34, one implementation).
/// A text terminal opens in the reading view (V1c Task 14); 「看原样」 shows the stage. The card waiting on the session
/// is pinned at the bottom, over the reply bar. Nothing here asks A to resize (S4).
///
/// Phone fit-and-voice (2026-12-04): the session takes the whole screen (no 480 cap, 7a); the status bar and home
/// indicator hide while it is up ([onImmersive], 7c); 返回 and the other controls float in the top corners. A picture
/// opens filled ([Picture.fill], 7b), the raw terminal fills the width ([TermStage.widthFit], 7d). No 快捷区 (8a): 按住说话
/// at the bottom (in a terminal with ＋ for attachments on its left), a small ⌨ in the corner for the text area, Esc, ⌃C
/// and the commands under 「⋯」 (8b). The reading view and the raw terminal keep their newest line above what covers the
/// bottom (8c, 8d).
library;

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';

import '../embed/composer_model.dart' show ComposerModel;
import '../embed/composer_panel.dart' show ComposerToggle, composerToggle, stageLine;
import '../keyboard_attached.dart' show keyboardAttached;
import '../embed/picture.dart';
import '../embed/remote_session.dart';
import '../embed/session_port.dart';
import '../embed/panel_place.dart' show panelPlaceOf;
import '../embed/stage_buttons.dart' show stageButtonSize;
import '../embed/voice_button.dart';
import '../embed/voice_input.dart';
import '../term/attach_source.dart';
import '../term/open_file.dart';
import '../term/term_session_port.dart';
import '../term/term_stage.dart';
import '../ui/disconnected_stage.dart';
import '../ui/lifecycle.dart';
import '../ui/controls.dart' show RappButton;
import '../embed/input_metrics.dart';
import '../ui/main_state.dart';
import '../ui/password_prompt.dart' show enterPasswordFor;
import '../ui/risk_mark.dart' show RiskKind, RiskMark, riskOfCurrent, riskOfTerm;
import '../ui/stage.dart' show PixelSnap, keyboardLift, stageOverlays;
import '../ui/tokens.dart';
import '../term/term_model.dart';
import 'attach_sheet.dart';
import 'card_kit.dart';
import 'enter_when_open.dart';
import 'home_model.dart';
import 'home_screen.dart' show phoneHomeModel;
import 'form_button.dart';
import 'phone_nav.dart';
import 'phone_voice.dart';
import 'reading_view.dart';
import 'replies.dart';
import 'reply_bar.dart';
import 'reply_card.dart';
import 'reply_model.dart';
import 'session_more.dart';
import 'widgets.dart';
import '../l10n/words.dart';

const _edgeWidth = 20.0;
const _edgeSwipe = 80.0;

class PhoneSessionView extends StatefulWidget {
  const PhoneSessionView({super.key, required this.state, required this.nav, this.onImmersive});
  final MainState state;
  final PhoneNav nav;

  /// Told true when the view comes and false when it goes: the status bar and home indicator hide meanwhile (7c).
  final void Function(bool on)? onImmersive;

  @override
  State<PhoneSessionView> createState() => _PhoneSessionViewState();
}

class _PhoneSessionViewState extends State<PhoneSessionView> {
  /// 「看原样」 is on: the terminal stage instead of the reading view, for this session.
  bool _raw = false;
  String? _rawKey;
  /// Seen in the last build: the composer was in 直打 (the edge into it shows the stage, once).
  bool _wasDirect = false;
  /// 直打 turned [_raw] on: its end turns it off again (nothing open, the view as it was).
  bool _rawByDirect = false;
  /// When 直打 began, by the state's clock: ⌨ opens the text area within [phoneDirectSwitch] of it, puts the keyboard
  /// away after (SF-261213-26).
  DateTime? _directAt;
  Timer? _relabel;
  double _drag = 0;

  MainState get _s => widget.state;
  PhoneNav get _nav => widget.nav;
  late final PhoneCardKit _kit = PhoneCardKit(_s, _nav);
  late final EnterWhenOpen _enter;

  /// How far up from the body's bottom the reply stack reaches (measured after each layout, 8c, 8d).
  final _stackCover = ValueNotifier<double>(0);

  /// What was on show when the recogniser was last idle: the reply stack, and the pinned card (by its key; null: none).
  bool _stackShown = true;
  String? _cardShown;

  @override
  void initState() {
    super.initState();
    _enter = EnterWhenOpen(_s, _nav);
    widget.onImmersive?.call(true);
  }

  @override
  void dispose() {
    widget.onImmersive?.call(false);
    _relabel?.cancel();
    _enter.dispose();
    _stackCover.dispose();
    super.dispose();
  }

  /// Into the app a file was opened with on its device, unless the person went home meanwhile.
  void _enterApp(String key) {
    if (mounted) _enter.follow(key);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Scaffold(
      resizeToAvoidBottomInset: false, // the keyboard covers, it never squeezes (F12)
      backgroundColor: t.bg,
      body: ListenableBuilder(
        listenable: Listenable.merge([_s, _nav]),
        builder: (context, _) {
          final key = _s.currentKey;
          if (_rawKey != key) {
            _rawKey = key;
            _raw = false;
            _rawByDirect = false;
          }
          // Subscribed here, in the builder, so it follows the session when it is replaced (a reconnect).
          return ListenableBuilder(
            listenable: Listenable.merge([_s.currentRemote?.composer]),
            builder: (context, _) {
              final model = _termModel();
              // 直打 types into the terminal: show it, not the reading view (which has nothing to type into).
              final direct = _s.currentRemote?.composer.direct ?? false;
              if (direct && !_wasDirect) {
                if (model != null && !_raw) _raw = _rawByDirect = true;
                _directAt = _s.now();
                _relabel?.cancel();
                // The button's words change when the window ends.
                _relabel = Timer(phoneDirectSwitch, () {
                  if (mounted) setState(() {});
                });
              } else if (!direct && _wasDirect) {
                if (_rawByDirect) _raw = _rawByDirect = false;
                _directAt = null;
                _relabel?.cancel();
                _relabel = null;
              }
              _wasDirect = direct;
              final rs = _s.currentRemote;
              final live = rs != null && !rs.detached && _s.hubProblem == null && _s.current != null;
              // The whole screen, no 返回 row (7a, 7c): the controls float in the top corners, over the picture. The
              // safe area stays (the notch, the home bar: keyboardLift takes the home bar off, as the Pad's stage).
              return ColoredBox(
                color: t.bg,
                child: SafeArea(
                  maintainBottomViewPadding: true,
                  child: Stack(children: [
                    Positioned.fill(child: _body(context, t, model)),
                    // 外部风险 (external-risk spec §3.3): the mark at the top, under 返回, over the picture.
                    if (riskOfCurrent(_s) case final risk?)
                      Positioned(
                        top: phoneTap,
                        left: 8,
                        child: IgnorePointer(
                          child: Semantics(
                            container: true,
                            child: RiskMark(key: const Key('session-risk'), kind: risk, large: true),
                          ),
                        ),
                      ),
                    Positioned(
                      top: 0,
                      left: 0,
                      child: PhoneFloatButton(key: const Key('phone-back'), label: context.phoneWords.widgetsBack, onPressed: _nav.home),
                    ),
                    Positioned(
                      top: 0,
                      right: 0,
                      child: Row(mainAxisSize: MainAxisSize.min, children: [
                        PadFormButton(choice: _nav.form, floating: true),
                        if (model != null) _rawToggle(),
                        if (live) _moreButton(rs),
                        if (live && rs.composerAllowed) _typeButton(context, rs),
                      ]),
                    ),
                  ]),
                ),
              );
            },
          );
        },
      ),
    );
  }

  /// What [card]'s terminal is marked (external-risk spec §3.3); null: nothing.
  RiskKind? _riskOf(HomeItem card) => switch (card.termAt) { final at? => riskOfTerm(_s, at.device, at.term), _ => null };

  /// The model of the terminal on show, null for a picture or no session.
  TermModel? _termModel() {
    final rs = _s.currentRemote;
    final port = _s.termPort;
    if (rs == null || port == null || !port.owns(rs.sid)) return null;
    return port.model(rs.sid);
  }

  Widget _rawToggle() => PhoneFloatButton(
      key: const Key('raw-toggle'),
      label: _raw ? context.phoneWords.sessionViewReading : context.phoneWords.sessionViewRaw,
      onPressed: () => setState(() {
            _raw = !_raw;
            _rawByDirect = false;
          }));

  /// 「⋯」: Esc, ⌃C and the commands (8b), the strip's 命令 sheet with the two keys on top.
  Widget _moreButton(RemoteSession rs) => PhoneFloatButton(
        key: const Key('session-more'),
        label: context.phoneWords.sessionViewMore,
        icon: Icons.more_horiz,
        onPressed: () {
          final port = _s.portOf(rs.sid);
          if (port != null) unawaited(showSessionMore(context, state: _s, session: rs, port: port));
        },
      );

  /// Within this of 直打 beginning, ⌨ opens the text area; after it, ⌨ puts the keyboard away (SF-261213-26).
  static const phoneDirectSwitch = Duration(seconds: 5);

  bool get _directFresh {
    final at = _directAt;
    return at != null && _s.now().difference(at) < phoneDirectSwitch;
  }

  /// ⌨, one key by how often it is pressed (SF-261213-26): first the system keyboard alone, typing to the remote
  /// (直打, direct keyboard spec); pressed again within [phoneDirectSwitch], the text area (8b); later, everything put
  /// away. 收起 while the text area is open, as the Pad's 输入. A hardware keyboard, or a session that takes no keys,
  /// has no 直打: the text area at once.
  Widget _typeButton(BuildContext context, RemoteSession rs) {
    final c = rs.composer;
    final ComposerToggle toggle;
    if (c.open) {
      toggle = composerToggle(context, c);
    } else if (c.direct) {
      toggle = _directFresh
          ? (label: context.phoneWords.sessionViewWritingPanel, icon: Icons.edit_note, active: true, onPressed: () => _directAgain(c))
          : (label: context.phoneWords.sessionViewHideKeyboard, icon: Icons.keyboard_hide_outlined, active: true, onPressed: () => _directAgain(c));
    } else {
      toggle = (
        label: context.phoneWords.sessionViewType,
        icon: Icons.keyboard_outlined,
        active: false,
        onPressed: () {
          if (keyboardAttached.value || _s.sendBlocked(rs.sid)) {
            c.open = true;
          } else {
            c.beginDirect();
          }
        },
      );
    }
    return PhoneFloatButton(
      key: const Key('composer-open'),
      label: toggle.label,
      icon: toggle.icon,
      active: toggle.active,
      onPressed: toggle.onPressed,
    );
  }

  /// ⌨ in 直打: the clock at the press decides, not the words on show (they change on the next frame at most).
  void _directAgain(ComposerModel c) {
    if (_directFresh) {
      c.open = true;
    } else {
      c.endDirect();
    }
  }

  /// What covers the body's bottom: the reply stack, the text area's block, the soft keyboard, whichever reaches
  /// highest ([keyboard] is the stage's lift).
  Widget _covered(RemoteSession? rs, double keyboard, Widget Function(double cover) child) => LayoutBuilder(
        builder: (context, c) => ListenableBuilder(
          listenable: Listenable.merge([_stackCover, if (rs != null) panelPlaceOf(rs)]),
          builder: (context, _) {
            final block = rs == null ? null : panelPlaceOf(rs).value;
            final b = block == null || block.height == 0 ? 0.0 : c.maxHeight - block.top;
            return child(math.max(math.max(_stackCover.value, b), keyboard));
          },
        ),
      );

  Widget _body(BuildContext context, RappTokens t, TermModel? model) {
    final problem = _s.hubProblem;
    if (problem != null) {
      return Center(
        child: Text(
          problem,
          textAlign: TextAlign.center,
          style: TextStyle(color: t.text),
        ),
      );
    }
    if (_s.current == null) {
      // The session ended (结束) or is gone: back to the home page.
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (_nav.now == PhoneView.session) _nav.home();
      });
      return const SizedBox.shrink();
    }
    final state = _s;
    final rec = state.currentRecord;
    final rs = state.currentRemote;
    final keyboard = keyboardLift(MediaQuery.of(context), fullscreen: false);
    RemoteWindow? win;
    if (rs != null && rs.ready) {
      for (final w in rs.windows) {
        if (w.id == rs.currentWindow && w.hasPicture) win = w;
      }
    }
    final isTerm = rs != null && state.termPort?.owns(rs.sid) == true;
    Widget body;
    var picture = false, full = false, term = false, reading = false;
    if (rec != null && rec.frozen && rs != null && !rs.detached && win != null && !isTerm) {
      picture = true;
      body = Picture(state: state, session: rs, window: win, frozen: true, keyboard: keyboard, fill: true);
    } else if (isTerm &&
        ((rec?.phase == Phase.live && rec?.lastSid == null) ||
            (rec?.frozen == true && !rs.detached && rs.windows.isNotEmpty))) {
      full = true;
      term = true;
      reading = !_raw && model != null;
      // The stage stays mounted while reading, so the view and the model keep going; it just is not shown (S4).
      final stage = Offstage(
        offstage: reading,
        child: ExcludeFocus(
          excluding: reading,
          child: PixelSnap(
            child: _covered(
              rs,
              keyboard,
              (cover) => TermStage(
                state: state,
                session: rs,
                port: state.termPort!,
                frozen: rec?.frozen == true,
                keyboard: keyboard,
                fit: false,
                widthFit: true,
                cover: cover,
                phoneEnter: _enterApp,
              ),
            ),
          ),
        ),
      );
      // One tree shape either way, so the stage's State survives every toggle.
      body = Stack(children: [
        Positioned.fill(child: stage),
        if (reading)
          Positioned.fill(
            // Its newest line stays above whatever covers the bottom (8c); its oldest can scroll below the
            // floating buttons.
            child: _covered(rs, keyboard, (cover) => _reading(rs, model, cover)),
          ),
      ]);
    } else if (rec != null && (rec.phase == Phase.disconnected || rec.lastSid != null)) {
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
      body = Picture(state: state, session: rs, window: win, keyboard: keyboard, fill: true);
    } else {
      body = Center(
        child: Text(context.phoneWords.layoutCellBodyConnecting, style: TextStyle(color: t.muted)),
      );
    }
    // The Pad's own composer layer, offline bar, lock banner and host notice over the body (R34). They float over
    // it and never resize anything: only the Pad's Stage calls stageSize (S4, F11).
    return InputMetrics.phone.wrap(Stack(
      children: [
        Positioned.fill(child: body),
        // Back by a swipe from the left edge: the reading view only (S7). The overlays are laid after it and win.
        if (reading)
          Positioned(
            left: 0,
            top: 0,
            bottom: 0,
            width: _edgeWidth,
            child: GestureDetector(
              key: const Key('edge-back'),
              behavior: HitTestBehavior.opaque,
              onHorizontalDragStart: (_) => _drag = 0,
              onHorizontalDragUpdate: (d) => _drag += d.delta.dx,
              onHorizontalDragEnd: (_) {
                if (_drag > _edgeSwipe) _nav.home();
                _drag = 0;
              },
            ),
          ),
        ...stageOverlays(
          context,
          state: state,
          rec: rec,
          rs: rs,
          term: term,
          picture: picture,
          full: full,
          keyboard: keyboard,
          // Every phone session: the reply stack instead of the Pad's buttons, and no 快捷区 (8a).
          phoneStack: rs != null ? (context, hold, bottom) => _stack(context, rs, hold, bottom, reading, isTerm) : null,
          quick: false,
          bannerTop: phoneTap,
        ),
      ],
    ));
  }

  Widget _reading(RemoteSession rs, TermModel model, double cover) {
    final files = _s.termFilesOf(rs.sid), opener = _s.fileOpenerOf(rs.sid);
    return Stack(children: [
      Positioned.fill(
        child: ListenableBuilder(
          listenable: Listenable.merge([files]),
          builder: (context, _) => PhoneReadingView(
            model: model,
            top: phoneTap,
            bottom: cover,
            files: files?.files ?? const [],
            onOpen: (target) => openTarget(context, target, opener, phoneEnter: _enterApp),
          ),
        ),
      ),
      // The stage's own is under the reading view; in the same place.
      if (opener != null)
        Positioned(
          left: 12,
          right: 12,
          bottom: 14 + cover,
          child: Align(alignment: Alignment.centerLeft, heightFactor: 1, child: FileNote(opener, phone: true)),
        ),
    ]);
  }

  /// The ReplyTarget of the session on show, when it can take replies without a view (T14-1).
  ReplyTarget? _replyTarget(String? key) {
    if (key == null) return null;
    final i = key.indexOf('/');
    if (i <= 0) return null;
    final device = key.substring(0, i), term = key.substring(i + 1);
    final row = _s.hub?.termLists[device]?.terms.where((r) => r.id == term).firstOrNull;
    if (row == null || !row.reply || !deviceCanReply(_s.probes, device)) return null;
    return ReplyTarget(device, term);
  }

  HomeItem? _pinned(String? key) {
    if (key == null) return null;
    return phoneHomeModel(_s, _nav, words: context.phoneWords).items.where((i) => i.sessionKey == key).firstOrNull;
  }

  void _toDraft(RemoteSession rs, String text) {
    unawaited(rs.composer.keep(text));
    rs.composer.open = true;
  }

  /// ＋: attachments for the terminal's writing panel, which opens with them (session-resources spec §15).
  Future<void> _attach(RemoteSession rs, List<AttachKind> kinds) async {
    final key = _s.currentKey;
    final kind = await showAttachSheet(context, kinds: kinds, tooOld: _s.tooOldForFiles(rs));
    // A reconnect may have put a new session in its place while the sheet was up.
    final now = _s.currentRemote, port = _s.termPort;
    if (kind == null || !mounted || now == null || port == null || _s.currentKey != key) return;
    await now.composer.applyPending(port.composerAttachKind(now.sid, kind), open: true);
  }

  /// What stands over the dock: the pinned card, the outcome line, the reply bar. [bottom] is where the stack of the
  /// Pad would stand (8 above the dock, or above the keyboard).
  Widget _stack(BuildContext context, RemoteSession rs, VoiceHold? hold, double bottom, bool reading, bool isTerm) {
    final key = _s.currentKey;
    final target = _replyTarget(key);
    final pinned = _pinned(key);
    final itemId = pinned?.id ?? 'session\n$key';
    // The bar's own word (refused while the session waits): never on the card, whose buttons it points to.
    final barId = 'bar\n$key';
    final replies = _nav.replies;
    final open = rs.composer.open;
    final kinds = isTerm && rs.composerAllowed ? _s.termPort!.attachKinds(rs.sid) : const <AttachKind>[];
    // 按住说话, in a terminal with ＋ (8b): typing is the ⌨ in the top corner. The lines stand over it: so the bar does not
    // move, and no keyboard covers them. They give way where there is no room.
    Widget bar(VoiceHold? h, bool plus) => Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Flexible(
              child: SingleChildScrollView(
                reverse: true,
                child: _BarLines(
                  replies: replies,
                  // With a card pinned its own words are on it; the bar's refusal shows here either way.
                  ids: [barId, if (pinned == null) itemId],
                  onLook: () => setState(() => _raw = true),
                  session: rs,
                  port: isTerm && !open ? _s.termPort : null,
                  hold: h,
                ),
              ),
            ),
            PhoneReplyBar(
              hold: h,
              label: isTerm ? context.phoneWords.replyBarVoice : context.phoneWords.replyBarPicture,
              onAttach: plus && kinds.isNotEmpty ? () => unawaited(_attach(rs, kinds)) : null,
            ),
          ],
        );
    Widget barWidget(bool plus) {
      // The device going away takes the target with it: a hold in progress keeps the one it was pressed on, so its
      // bubble stays up and its words are handed on when the finger lifts (voice-keep).
      final talking = (_s.voice?.phase ?? VoicePhase.idle) != VoicePhase.idle;
      final to = target ?? (talking ? _barTarget : null);
      _barTarget = to;
      if (to == null || _s.voice == null) return bar(hold, plus);
      final key = _s.stageKeyOf(rs.sid);
      return PhoneVoice(
        // By the session, not the sid: a reconnect's new sid keeps the hold (voice-keep).
        key: ValueKey(('reply-voice', key)),
        keeper: () => _s.voiceKeeper(rs.sid),
        state: _s,
        key2: rs.sid,
        // The composer layer draws this key's tidy card already.
        ownTidyCard: false,
        ownHint: false,
        send: (text, voice) {
          final port = _s.portOf(rs.sid);
          // Attachments wait in the panel: the words go there as the session's own voice has it, not out as a reply.
          if (port != null && voiceWaits(port, rs.composer)) {
            return sendVoice(state: _s, session: rs, port: port, text: text, voice: voice, ownSend: false);
          }
          unawaited(replies.sayFromBar(barId, itemId, to, text).then((ok) {
            // Not sent (offline, the card first): the words wait in the session's writing panel.
            if (!ok && key is String) _s.keepSaid(key, text);
          }));
          return null;
        },
        edit: (text) => _toDraft(rs, text),
        builder: (context, h) => bar(h, plus),
      );
    }

    return Align(
      alignment: Alignment.bottomCenter,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: phoneStackMaxWidth),
        // Less than the 64 the bar needs: with the composer open (a short landscape stage) the stack stands down
        // rather than overflow. Closed, it never hides (a hold in progress must not be lost) and keeps one widget
        // shape: [bottom] is clamped so the bar always has its 64 inside the box, and what is drawn is what is hit.
        // A pick can open the composer during a hold: what was on show at the press stays until its words are handed on.
        // The pinned card only goes out of sight: the AI may still have words said on it, which are its answer.
        child: _Talking(voice: _s.voice, builder: (context, talking) => LayoutBuilder(
          builder: (context, box) {
            final tight = open && box.maxHeight - 8 - bottom < phonePrimaryTap;
            if (!talking) _stackShown = !tight;
            if (!talking && pinned == null) _cardShown = null;
            final down = tight && !_stackShown;
            final lift = math.max(0.0, math.min(bottom, box.maxHeight - 8 - phonePrimaryTap));
            final column = Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (pinned != null)
                // The gap is inside the flexible part, so it gives way with the card when there is no room.
                Flexible(
                  child: LayoutBuilder(
                    // With the composer open on a short stage the card would scroll under the composer's own
                    // controls; it waits until the composer closes.
                    builder: (context, room) {
                      final none = down || (open && room.maxHeight < _pinnedMinRoom);
                      if (!talking) _cardShown = none ? null : pinned.gotItKey;
                      return Offstage(
                        offstage: none && _cardShown != pinned.gotItKey,
                        child: Padding(
                          padding: const EdgeInsets.only(bottom: 12),
                          // A new question is a new card: a press or hold on the old one goes with it (C6).
                          child: SingleChildScrollView(
                              child: KeyedSubtree(key: ValueKey(pinned.gotItKey), child: _pinnedCard(rs, pinned))),
                        ),
                      );
                    },
                  ),
                ),
              // A picture's zoom goes back by a double tap (7b); a raw terminal's keeps 还原.
              if (!down && !reading && isTerm && rs.currentZoomed) ...[
                Align(
                  alignment: Alignment.centerRight,
                  child: RappButton.stage(
                    key: const Key('zoom-reset'),
                    label: context.phoneWords.sessionViewZoomReset,
                    icon: Icons.zoom_in_map,
                    size: stageButtonSize,
                    onPressed: rs.restoreCurrent,
                  ),
                ),
                const SizedBox(height: 12),
              ],
              if (!down)
                ConstrainedBox(
                  constraints: BoxConstraints(maxHeight: math.max(phonePrimaryTap, box.maxHeight - 8 - lift)),
                  // Up under the floating 返回 (a long text on a small phone) there is no ＋: the panel has its own.
                  child: barWidget(box.maxHeight - lift - phonePrimaryTap >= phoneTap),
                ),
            ],
          );
            // Its height is how far up it reaches: the reading view and the raw terminal keep clear of it (8c, 8d).
            return _HeightReport(
              onHeight: (h) {
                if (mounted) _stackCover.value = math.max(0.0, h - 8);
              },
              child: Padding(padding: down ? EdgeInsets.zero : EdgeInsets.fromLTRB(12, 8, 12, lift), child: column),
            );
          },
        )),
      ),
    );
  }

  /// Where the reply bar's words went, as last built: kept while a hold is on (voice-keep).
  ReplyTarget? _barTarget;

  /// The card waiting on this session, the same one the home page shows (S3).
  Widget _pinnedCard(RemoteSession rs, HomeItem card) {
    final reply = _kit.cardReply(card);
    if (reply.kind == ReplyKind.none) {
      return PhoneCard(item: card, onOpen: null, onButton: null, actions: const SizedBox.shrink(), risk: _riskOf(card));
    }
    return PhoneCard(
      item: card,
      onOpen: null,
      onButton: null,
      risk: _riskOf(card),
      actions: ReplyActions(
        item: card,
        reply: reply,
        replies: _nav.replies,
        voice: _kit.canVoice(card, reply)
            ? (label, use) => _kit.voiceFor(
                card,
                reply,
                label,
                use,
                editIn: (item, text) => _toDraft(rs, text),
                mounted: () => mounted,
              )
            : null,
        onGotIt: reply.kind == ReplyKind.done ? () => setState(() => _kit.gotIt(card)) : null,
      ),
    );
  }
}

/// The room the pinned card needs while the composer is open: its text and two 64 buttons one above the other.
const _pinnedMinRoom = 200.0;

/// The lines over the bar: how the last reply went, the send of attachments that the folded text area does not show, the
/// hold's hint.
class _BarLines extends StatelessWidget {
  const _BarLines(
      {required this.replies, required this.ids, required this.onLook, required this.session, this.port, this.hold});
  final PhoneReplies replies;

  /// Whose outcome it shows: the first that has one.
  final List<String> ids;
  final VoidCallback onLook;
  final RemoteSession session;

  /// The terminal's, while its text area is folded; null: nothing of a send.
  final TermSessionPort? port;
  final VoiceHold? hold;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: Listenable.merge([replies, session, session.composer, hold]),
        builder: (context, _) {
          final o = ids.map(replies.outcomeOf).nonNulls.firstOrNull;
          final p = port, h = hold, c = session.composer;
          final sending = session.transferStatus;
          final failed = c.failed.where((o) => o.attaches).lastOrNull;
          return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            if (o != null)
              Padding(
                padding: const EdgeInsets.only(bottom: 12),
                child: Row(children: [
                  Expanded(
                    child: Text(o.word,
                        style: Theme.of(context).textTheme.bodyMedium!.copyWith(color: RappTokens.of(context).muted)),
                  ),
                  if (o.failed) ...[
                    const SizedBox(width: 12),
                    PhoneButton(label: context.phoneWords.widgetsGoLook, tall: true, onPressed: onLook),
                  ],
                ]),
              ),
            if (p != null && (sending != null || failed != null))
              Padding(
                padding: const EdgeInsets.only(bottom: 12),
                child: sending != null
                    ? stageLine(context, sending, PhoneButton(label: context.commonWords.cancel, onPressed: () => p.cancelTransfer(session.sid)))
                    // 重试 and 放回输入框 are there.
                    : stageLine(context, failed!.failure ?? '', PhoneButton(label: context.phoneWords.sessionViewOpenTextBox, onPressed: () => c.open = true),
                        wrap: true),
              ),
            if (h != null && h.hint != null && !h.active)
              Padding(padding: const EdgeInsets.only(bottom: 8), child: voiceHint(h, maxWidth: double.infinity)),
          ]);
        },
      );
}

/// Builds with whether the recogniser is at work: from a press until its words are handed on.
class _Talking extends StatefulWidget {
  const _Talking({required this.voice, required this.builder});
  final VoiceInput? voice;
  final Widget Function(BuildContext context, bool talking) builder;

  @override
  State<_Talking> createState() => _TalkingState();
}

class _TalkingState extends State<_Talking> {
  late bool _on = _now;
  bool get _now => (widget.voice?.phase ?? VoicePhase.idle) != VoicePhase.idle;

  @override
  void initState() {
    super.initState();
    widget.voice?.addListener(_changed);
  }

  @override
  void didUpdateWidget(_Talking old) {
    super.didUpdateWidget(old);
    if (identical(old.voice, widget.voice)) return;
    old.voice?.removeListener(_changed);
    widget.voice?.addListener(_changed);
    _on = _now;
  }

  @override
  void dispose() {
    widget.voice?.removeListener(_changed);
    super.dispose();
  }

  // A moment later: a hold that is disposed ends the recogniser while the tree is locked.
  void _changed() {
    if (_now == _on) return;
    scheduleMicrotask(() {
      if (mounted && _now != _on) setState(() => _on = _now);
    });
  }

  @override
  Widget build(BuildContext context) => widget.builder(context, _on);
}

/// Tells [onHeight] its child's height after a layout that changed it (after the frame: it may set state).
class _HeightReport extends SingleChildRenderObjectWidget {
  const _HeightReport({required this.onHeight, super.child});
  final ValueChanged<double> onHeight;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderHeightReport(onHeight);

  @override
  void updateRenderObject(BuildContext context, _RenderHeightReport renderObject) => renderObject.onHeight = onHeight;
}

class _RenderHeightReport extends RenderProxyBox {
  _RenderHeightReport(this.onHeight);
  ValueChanged<double> onHeight;
  double? _last;

  @override
  void performLayout() {
    super.performLayout();
    final h = size.height;
    if (h == _last) return;
    _last = h;
    final report = onHeight;
    SchedulerBinding.instance.addPostFrameCallback((_) => report(h));
  }
}
