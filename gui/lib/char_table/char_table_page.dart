// The character table on a phone or tablet (iOS spec §10, §11, §14; plan Tasks 12 and 13): the page in its web view with
// its title in a corner, a seat's chat over half the window on an iPad or pushed on an iPhone, and a way back when the
// page broke. On an iPhone it asks to be sideways while it is on top and lets go ([]) when it is covered or left.
import 'dart:async';
import 'dart:io' show Directory;
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../chat/chat_model.dart';
import '../chat/chat_source.dart';
import '../chat/chat_words.dart' show chatWhyWord;
import '../chat/metric_source.dart' show HubMetricSource;
import '../chat/chat_reach.dart' show hubChatSourceOf;
import '../hub_client.dart' show NetLevel;
import '../l10n/chat/chat_l10n.dart';
import '../l10n/embed/embed_words.dart';
import '../l10n/language.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../phone/phone_nav.dart';
import '../roundtable/roundtable_page.dart' show rtChatMinWidth;
import '../term/files_api.dart' show FileError, FileList, SaidFiles;
import '../term/open_file.dart' show fileWords, openTarget;
import '../term/term_select.dart' show FileTarget;
import '../ui/main_state.dart';
import '../ui/popup_motion.dart';
import '../ui/tokens.dart';
import '../view/reader.dart' show readerShows;
import '../view/show_copy.dart' show ViewKind, shownKindOf;
import '../view/view_ask.dart' show shownBrowser, shownFolder, shownReader, shownSystem, shownViewer;
import '../view/web_page.dart' show browserHere, openLink;
import 'bridge.dart';
import 'cache.dart';
import 'center.dart';
import 'char_chat.dart';
import 'char_table_controller.dart';
import 'char_table_pane.dart';
import 'onboard.dart';
import 'speak.dart';
import 'sync.dart';
import 'tv.dart';

/// One Host's chat: over the table ([over], an iPad's half window) or on a page of its own; [onClose] puts it away.
typedef CharChatBuilder = Widget Function(BuildContext context, String device, ChatHost? host,
    {required VoidCallback onClose, required bool over});

/// What the probe page is opened with from the title (debug builds, spec §9.3).
const charProbeQueries = ['gl=32', 'wasm=1', 'live=3'];

const _sideways = [DeviceOrientation.landscapeLeft, DeviceOrientation.landscapeRight];

String _same(String device) => device;

class CharTablePage extends StatefulWidget {
  const CharTablePage({super.key, required this.make, required this.pad, this.chat, this.deviceName = _same, this.bridge});

  /// The controller, made once with the page and dropped with it (its pane closed).
  final CharTableController Function() make;

  /// An iPad: the chat comes over half the window and the orientation is left alone. Else an iPhone.
  final bool pad;

  /// A seat's chat; null: a tap on a seat opens nothing.
  final CharChatBuilder? chat;

  /// A device's name, for 「角色来自 …」.
  final String Function(String device) deviceName;

  /// The page's `rt` bridge, made once with the page over its context (`view` opens over it), with the controller's
  /// board; null: the page's calls are rejected, and it shows none of what they need.
  final CharTableBridge Function(BuildContext context, ChatBoard? Function() board)? bridge;

  @override
  State<CharTablePage> createState() => _CharTablePageState();
}

bool _front(AppLifecycleState? s) => switch (s) {
      null || AppLifecycleState.resumed || AppLifecycleState.inactive => true,
      _ => false,
    };

class _CharTablePageState extends State<CharTablePage> {
  late final CharTableController _c = widget.make();
  late final AppLifecycleListener _life;
  CharTableBridge? _rt;
  bool _inFront = true, _top = true, _locked = false, _pushed = false;

  /// The chat over the table (an iPad).
  String? _chat;

  final _stackKey = GlobalKey(), _barKey = GlobalKey();

  /// Where the title's corner reaches in the table's view, told to the page so its banner keeps clear of it.
  void _measure() {
    if (!mounted) return;
    final stack = _stackKey.currentContext?.findRenderObject() as RenderBox?;
    final bar = _barKey.currentContext?.findRenderObject() as RenderBox?;
    if (stack == null || bar == null || !stack.hasSize || !bar.hasSize) return;
    final r = bar.localToGlobal(Offset.zero, ancestor: stack) & bar.size;
    _c.bar(r.right.roundToDouble(), r.bottom.roundToDouble());
  }

  @override
  void initState() {
    super.initState();
    _inFront = _front(WidgetsBinding.instance.lifecycleState);
    _life = AppLifecycleListener(onStateChange: (s) {
      _inFront = _front(s);
      _apply();
    });
    _c.onSeat = _openChat;
    _c.addListener(_changed);
    final rt = _rt = widget.bridge?.call(context, () => _c.board);
    if (rt != null) {
      _c.pane.rt = rt.call;
      rt.voice?.push = (v) => unawaited(_c.pane.voice(v));
      rt.speak?.push = (v) => unawaited(_c.pane.speak(v));
      // Where the page may ask the app to play a line (iOS: out of the ring switch's reach).
      rt.speak?.sound = _c.pane.sound;
      // Not while hold to talk records: its audio session is the microphone's until it ends.
      rt.speak?.ready = () async {
        if (!(rt.voice?.live ?? false)) await _c.pane.audio();
      };
      rt.tv?.allow = _c.pane.tvAllow;
    }
    unawaited(_c.open());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // Whether this page is on top: false while another route covers it (the chat pushed over it on a phone included).
    _top = ModalRoute.isCurrentOf(context) ?? true;
    _apply();
  }

  /// Sideways on an iPhone while on top ([] lets go: nothing forces it upright); the table moves only while it is seen.
  void _apply() {
    if (!widget.pad && _top != _locked) {
      _locked = _top;
      unawaited(SystemChrome.setPreferredOrientations(_top ? _sideways : const []));
    }
    _c.shown(_top && _inFront);
  }

  void _changed() {
    if (!mounted) return;
    // A Host gone from the table takes its chat with it.
    final open = _chat;
    if (open != null && _c.board != null && !_c.board!.hosts.any((h) => h.device == open)) _closeChat();
    setState(() {});
  }

  ChatHost? _hostOf(String device) => _c.board?.hosts.where((h) => h.device == device).firstOrNull;

  void _openChat(String device) {
    final chat = widget.chat;
    if (chat == null || !mounted) return;
    if (widget.pad) {
      setState(() => _chat = device);
      _c.focus(device);
      return;
    }
    if (_pushed) return;
    _pushed = true;
    unawaited(Navigator.of(context)
        .push(MaterialPageRoute<void>(
          builder: (page) => Scaffold(
            resizeToAvoidBottomInset: false,
            body: SafeArea(
              child: ListenableBuilder(
                listenable: _c,
                builder: (context, _) =>
                    chat(context, device, _hostOf(device), onClose: () => Navigator.of(page).maybePop(), over: false),
              ),
            ),
          ),
        ))
        .whenComplete(() => _pushed = false));
  }

  void _closeChat() {
    if (_chat == null) return;
    setState(() => _chat = null);
    _c.focus(null);
  }

  Future<void> _probeMenu(BuildContext title) async {
    final box = title.findRenderObject() as RenderBox?;
    final overlay = Overlay.of(context).context.findRenderObject() as RenderBox?;
    if (box == null || overlay == null) return;
    final at = box.localToGlobal(Offset(0, box.size.height), ancestor: overlay);
    final q = await showMenu<String>(
      context: context,
      popUpAnimationStyle: popupMotion(context),
      position: RelativeRect.fromRect(at & const Size(1, 1), Offset.zero & overlay.size),
      items: [
        for (final q in charProbeQueries) PopupMenuItem(value: q, child: Text(q)),
        const PopupMenuItem(value: '', child: Text('index.html')),
      ],
    );
    if (q == null || !mounted) return;
    q.isEmpty ? _c.reopen() : _c.probe(q);
  }

  @override
  void dispose() {
    _life.dispose();
    if (_locked) unawaited(SystemChrome.setPreferredOrientations(const []));
    _c.removeListener(_changed);
    final pane = _c.pane;
    pane.rt = null;
    _rt?.voice?.dispose();
    _rt?.speak?.dispose();
    _rt?.tv?.dispose();
    _c.dispose();
    unawaited(pane.close());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final chat = _chat, build = widget.chat;
    return Scaffold(
      backgroundColor: t.bg,
      resizeToAvoidBottomInset: false,
      body: LayoutBuilder(builder: (context, box) {
        final width = box.maxWidth;
        final chatWidth = math.min(math.max(rtChatMinWidth, width / 2), math.max(rtChatMinWidth, width - 120));
        WidgetsBinding.instance.addPostFrameCallback((_) => _measure());
        return Stack(key: _stackKey, children: [
          Positioned.fill(child: _c.failed ? _failedView(context) : _c.pane.view()),
          // A table drawn here until the page has drawn its own: the page takes seconds the first time.
          if (!_c.failed)
            Positioned.fill(
              child: IgnorePointer(
                ignoring: _c.laid,
                child: AnimatedOpacity(
                  opacity: _c.laid ? 0 : 1,
                  duration: const Duration(milliseconds: 280),
                  child: const CharTableLaying(),
                ),
              ),
            ),
          Positioned(top: 0, left: 0, child: SafeArea(right: false, bottom: false, child: _bar(context))),
          if (chat != null && build != null)
            Positioned(
              top: 0,
              bottom: 0,
              right: 0,
              width: chatWidth,
              child: TweenAnimationBuilder<double>(
                tween: Tween(begin: 1, end: 0),
                duration: const Duration(milliseconds: 180),
                curve: Curves.easeOutCubic,
                builder: (context, v, child) => FractionalTranslation(translation: Offset(v, 0), child: child),
                child: DecoratedBox(
                  key: const Key('char-table-chat'),
                  decoration: BoxDecoration(color: t.bg, border: Border(left: t.side())),
                  child: SafeArea(left: false, child: build(context, chat, _hostOf(chat), onClose: _closeChat, over: true)),
                ),
              ),
            ),
        ]);
      }),
    );
  }

  /// Back, the page's name, and where the characters came from: small, in the top left corner, off the table.
  Widget _bar(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final from = _c.from;
    return Padding(
      padding: const EdgeInsets.all(6),
      child: DecoratedBox(
        key: _barKey,
        decoration: BoxDecoration(color: t.bg.withValues(alpha: .72), borderRadius: BorderRadius.circular(10)),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          IconButton(
            key: const Key('char-table-back'),
            tooltip: context.commonWords.back,
            icon: Icon(Icons.chevron_left, color: t.text),
            onPressed: () => Navigator.of(context).maybePop(),
          ),
          Builder(
            builder: (title) => GestureDetector(
              onLongPress: kDebugMode ? () => unawaited(_probeMenu(title)) : null,
              child: Text(w.charTable,
                  key: const Key('char-table-title'), style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
            ),
          ),
          if (from != null) ...[
            const SizedBox(width: 10),
            Text(w.charTableFrom(widget.deviceName(from)),
                key: const Key('char-table-from'),
                style: style.copyWith(color: t.muted, fontSize: (style.fontSize ?? t.textSize) * .85)),
          ],
          const SizedBox(width: 12),
        ]),
      ),
    );
  }

  /// The page broke and the shell gave up on it (spec §14): one line; a tap makes it again.
  Widget _failedView(BuildContext context) {
    final t = RappTokens.of(context);
    return GestureDetector(
      key: const Key('char-table-failed'),
      behavior: HitTestBehavior.opaque,
      onTap: _c.reopen,
      child: ColoredBox(
        color: t.bg,
        child: Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Text(context.chatWords.charTableFailed,
                textAlign: TextAlign.center, style: Theme.of(context).textTheme.bodyLarge!.copyWith(color: t.text)),
          ),
        ),
      ),
    );
  }
}

/// The table before the page has drawn it: the hall and the table as the page draws them without pictures (its
/// `.hall` and `.table:before`), and 「正在摆桌子…」.
class CharTableLaying extends StatelessWidget {
  const CharTableLaying({super.key});

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyLarge!;
    return CustomPaint(
      key: const Key('char-table-laying'),
      painter: const _TablePainter(),
      child: Align(
        alignment: const Alignment(0, -.3),
        child: Text(context.chatWords.charTableLaying,
            style: style.copyWith(color: const Color(0xCCE8D9C2), fontSize: (style.fontSize ?? t.textSize))),
      ),
    );
  }
}

class _TablePainter extends CustomPainter {
  const _TablePainter();

  @override
  void paint(Canvas canvas, Size size) {
    final all = Offset.zero & size;
    canvas.drawRect(
        all,
        Paint()
          ..shader = const RadialGradient(
            center: Alignment(0, -.44),
            radius: .9,
            colors: [Color(0xFF3A2F24), Color(0xFF1D1812), Color(0xFF0C0B0A)],
            stops: [0, .55, 1],
          ).createShader(all));
    final table = Rect.fromLTRB(size.width * .03, size.height * .5, size.width * .97, size.height * .96);
    canvas.drawOval(
        table,
        Paint()
          ..shader = const RadialGradient(
            center: Alignment(0, -.4),
            colors: [Color(0xFF5B4632), Color(0xFF3A2C1F), Color(0xFF2A2017)],
            stops: [0, .6, 1],
          ).createShader(table));
    canvas.drawOval(
        table,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2
          ..color = const Color(0xFF6E5640));
  }

  @override
  bool shouldRepaint(_TablePainter old) => false;
}

/// The computers online now, as this phone's hub lists them: where the pictures are asked for.
List<String> charTableOnline(MainState s) => [
      for (final h in s.hub?.hosts ?? const []) if (s.deviceOnline(h.id)) h.id,
    ];

/// The pictures from the center service this app uses, and by this phone's hub from the computers online
/// ([charTableOnline]) what it lacks, into [cache].
CharTableSync charTableSyncOf(MainState s, CharTableCache cache) => CharTableSync(
    api: HubRtExport(s.hub!),
    cache: cache,
    online: () => charTableOnline(s),
    center: () => switch (s.stateSync?.link) { final l? => LinkRtCenter(l), null => null });

/// The page with what it needs from the app, on a phone or tablet (the hub is in the app): the Hosts and the bars by the
/// hub, as the round table has them there; a seat's chat as [charChatPage] gives it.
Widget charTablePageOf(MainState s, PhoneNav nav, {required bool pad, required CharTableSync sync}) {
  final hub = s.hub!;
  String? via() => charTableOnline(s).firstOrNull;
  final source = hubChatSourceOf(s, via);
  return CharTablePage(
    pad: pad,
    deviceName: s.deviceName,
    bridge: (context, board) => charTableBridgeOf(context, s, source, board: board, cache: sync.cache.root),
    make: () => CharTableController(
      source: source,
      metrics: HubMetricSource(hub, via: via).ls,
      pane: newCharTablePane(),
      sync: sync,
      pad: pad,
      hubUp: () => hub.alive && hub.net?.level != NetLevel.down,
      hubWhy: () => hub.net?.error ?? hub.lastError ?? '',
    ),
    chat: (context, device, host, {required onClose, required over}) => charChatPage(
      source: source,
      device: device,
      host: host,
      onClose: onClose,
      askCard: charAskCard(s, nav),
      closeAtEnd: over,
    ),
  );
}

/// The page's `rt` bridge on a phone or tablet (bridge.dart has each op's way): the chat by this one's hub, a line to the
/// Host's own device as the chat page sends it, `view` over [context], `voice` with hold to talk's recogniser when there is one,
/// `tv` with the center service this app uses and the hub (files played from [cache], the page's own), `speak` with the
/// gateway in this app's settings, `onboard` by the computers online and the center service (its candidates into [cache]).
CharTableBridge charTableBridgeOf(BuildContext context, MainState s, HubChatSource source,
    {required ChatBoard? Function() board, Directory? cache}) {
  final hub = s.hub!;
  return CharTableBridge(
    log: (device, limit) => source.logAnswer(device, limit: limit),
    // As [HubChatSource.say]: to the Host's own device, which takes a line from a paired phone as the owner's.
    say: (device, text, {required queue, trace, required spoken, required all}) => hub.chat(device, 'say',
        {'device': device, 'text': text, if (queue) 'queue': true, 'trace': ?trace, if (spoken) 'spoken': true, if (all) 'all': true}),
    // say-all: the Hosts in the order they sit, online or not (one that cannot be reached says so).
    seated: () async {
      final b = await source.ls().timeout(const Duration(seconds: 10));
      return [for (final h in b.hosts) if (h.seat != null) h.device];
    },
    lead: () async {
      final b = await source.ls().timeout(const Duration(seconds: 10));
      return b.hosts.where((h) => h.device == b.lead && h.status != ChatStatus.offline).firstOrNull?.device;
    },
    stop: (device) => hub.chat(device, 'stop', {'device': device}),
    view: (target, device, {addr}) => charTableView(context, s, target, device: device, addr: addr, board: board()),
    voice: s.voice == null ? null : CharTableVoice(() => s.voice),
    tv: cache == null
        ? null
        : CharTableTv(
            center: () => switch (s.stateSync?.link) { final l? => LinkTvCenter(l), null => null },
            logic: () => hub.alive ? HubTvLogic(hub) : null,
            here: HubTvHere(hub, cache: cache, isOnline: s.deviceOnline, base: charTableBase),
            names: () => {
              for (final h in board()?.hosts ?? const <ChatHost>[])
                if (h.name.isNotEmpty) h.device: h.name,
            },
            own: () => s.names?.selfId,
          ),
    // Each line's timings beside the held ones in rt-say.log (phone-speak-stutter): no words, no key.
    speak: CharTableSpeak(() => s.llm)..onStats = s.rtSayLog.speak,
    onboard: cache == null
        ? null
        : CharTableOnboard(
            ask: HubOnboardAsk(hub, devices: () => charTableOnline(s)),
            center: () => switch (s.stateSync?.link) { final l? => LinkRtCenter(l), null => null },
            cache: cache,
            base: charTableBase,
            deviceName: s.deviceName,
          ),
    deviceName: s.deviceName,
  );
}

/// `view` on a phone or tablet: a web address in the built-in browser ([openLink]: another device's own address is leased
/// from it); a path as the phone's file list opens it: from [device]'s Host's terminal (with [addr], the session of that
/// address: `charRtAddrOf`), which hands over only what is on its list, then the reader or the viewer. Getting it is a
/// person's tap, which tells that device the owner opened it (rt-docs).
Future<CharRtAnswer> charTableView(BuildContext context, MainState s, String target,
    {String? device, String? addr, ChatBoard? board, ChatL10n? words}) async {
  final w = words ?? lookupChatL10n(currentLanguage.locale);
  switch (charRtTargetOf(target)) {
    case null:
      return charRtFailed('unsupported', phoneWordsNow.viewLinkLeadsOut);
    case CharRtTarget.url:
      if (!context.mounted) return charRtFailed('failed', phoneWordsNow.viewLinkLeadsOut);
      unawaited(openLink(context, target, device: device == null ? '' : s.deviceName(device), deviceId: device));
      return {'ok': true, 'shown': browserHere ? shownBrowser : shownSystem};
    case CharRtTarget.path:
      final session = charRtAddrOf(addr)?.term ?? board?.hosts.where((h) => h.device == device).firstOrNull?.term;
      if (device == null || session == null) return charRtFailed('not_found', embedNow.openFileNotHanded);
      final opener = s.fileOpenerFor(device, session);
      if (opener == null) return charRtFailed('unsupported', phoneWordsNow.viewLinkLeadsOut);
      final FileList? list;
      try {
        list = await opener.list().timeout(const Duration(seconds: 10));
      } catch (e) {
        return charRtFailed('offline', chatWhyWord(w, 'offline', device: s.deviceName(device)));
      }
      var f = list?.items.where((f) => (addr != null && f.addr == addr) || f.path == target || f.seen.contains(target)).firstOrNull;
      // Not on its list (gone from the screen, never handed over: only in the Host's answer): its device looks for it in what
      // the Host said, from where it works (rt-doc-open).
      final api = opener.api;
      final said = api is SaidFiles ? api as SaidFiles : null;
      if (f == null && addr == null && said != null) {
        try {
          f = await said.find(device, session, target).timeout(const Duration(seconds: 25));
        } on TimeoutException {
          return charRtFailed('offline', chatWhyWord(w, 'offline', device: s.deviceName(device)));
        } on FileError catch (e) {
          return charRtFailed(charRtSaidCode(e.why), charRtSaidWords(e.why, w, s.deviceName(device)));
        }
      }
      if (f == null) return charRtFailed('not_found', embedNow.openFileNotHanded);
      if (!context.mounted) return charRtFailed('failed', embedNow.openFileNotHanded);
      openTarget(context, FileTarget(f, target), opener, phone: true);
      return {'ok': true, 'shown': f.dir ? shownFolder : charTableShown(f.path)};
  }
}

/// The page's code for why a path a Host said was not found on its device (rt-doc-open), from that device's refusal.
String charRtSaidCode(String why) => switch (why) {
      'offline' => 'offline',
      'denied' || 'not handed over' => 'denied',
      'gone' || 'no session' => 'not_found',
      'unknown op' || 'old version' => 'unsupported',
      _ => 'failed',
    };

/// The words for it: [device] is that device's name.
String charRtSaidWords(String why, ChatL10n w, String device) => switch (why) {
      'offline' => chatWhyWord(w, 'offline', device: device),
      'unknown op' || 'old version' => embedNow.folderPageOldVersion,
      _ => fileWords(why),
    };

/// Where a file of a phone's [openTarget] shows ([openView]'s choice).
String charTableShown(String path) => switch (shownKindOf(path)) {
      ViewKind.markdown || ViewKind.text => readerShows ? shownReader : shownViewer,
      ViewKind.html => shownBrowser,
      _ => shownViewer,
    };
