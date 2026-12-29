// The Host settings page (Host settings spec 2026-12-10 §2–§3): who the Host is and how it does at the top, then one
// kind of setting per tab, held on the page until 「写入」.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart' show listEquals;
import 'package:flutter/material.dart';

import '../components_model.dart';
import '../host_presence.dart' show HostKind;
import '../host_profile_model.dart';
import '../host_settings_model.dart';
import '../host_soul.dart';
import '../l10n/language.dart';
import '../l10n/service/comp_words.dart';
import '../l10n/service/service_args.dart';
import '../l10n/service/service_words.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import '../model_tier.dart';
import '../name_line.dart';
import '../platform_caps.dart';
import '../project_pm_model.dart';
import '../l10n/root/root_now.dart';
import '../term/attach_source.dart';
import 'card_quit.dart' show confirmQuit;
import 'command_fold.dart';
import 'components_page.dart';
import 'controls.dart' show RappButton, RappDropdown, RappMenuItem;
import 'host_act_dialogs.dart' show confirmHostRestart;
import 'host_avatar.dart';
import 'host_cron_dialog.dart';
import 'host_onboard.dart';
import 'main_state.dart';
import 'model_mark.dart';
import 'step_slider.dart';
import 'tokens.dart';
import 'alert_marks.dart';
import 'popup_motion.dart';
import 'say_bar.dart';

part 'host_roles.dart';

// Words outside a widget, in the app's language ([currentLanguage]); widgets read `context.uiAWords`.
UiAL10n get _w => lookupUiAL10n(currentLanguage.locale);
String get hostOldText => _w.hostSettingsOld;
String get hostNoneText => _w.hostSettingsNone;

/// Under the soul matrix (soul matrix spec §8).
String get soulNoteText => _w.hostSettingsSoulNote;

/// The soul matrix's tab: its [HostTab.key], the same in every language.
const soulTab = '灵魂矩阵';

/// What the 范围 box asks for (who-directory spec §5.5).
String get hostScopeHint => _w.hostSettingsScopeHint;

/// The model policy's tab (model tier spec §5): its [HostTab.key], the same in every language.
const modelsTab = '模型';

/// The page's tabs, judged by value, not by their words (i18n spec §1.4 D8). [key] stays in the widget keys
/// (`host-tab-<key>`) whatever the language; [label] is what shows.
enum HostTab {
  profile('档案'),
  soul(soulTab),
  models(modelsTab),
  patrol('巡检'),
  post('岗位');

  const HostTab(this.key);
  final String key;
  String label(UiAL10n w) => switch (this) {
        HostTab.profile => w.hostSettingsTabProfile,
        HostTab.soul => w.hostSettingsTabSoul,
        HostTab.models => w.hostSettingsTabModels,
        HostTab.patrol => w.hostSettingsTabPatrol,
        HostTab.post => w.hostSettingsTabPost,
      };
}

/// The 定时任务 of a device whose service does not know them: its old 定时送话 shows, greyed.
String get hostCronOldText => _w.hostSettingsCronOld;

/// From this width the page is laid out in landscape: two columns per tab (all five tabs kept).
const hostWideAt = 1000.0;

/// A tablet held landscape lays its tabs out in two columns from this width already (the unfolded Duo is 951).
/// Narrower, the band's name and chips would be cut.
const hostPadWideAt = 900.0;

/// A landscape tablet lower than this gets the short layout: a lower bar and band, closer rows.
const _shortAt = 800.0;

/// What the page asks through: [MainState] in the app ([MainStateHostLink]).
abstract class HostSettingsLink {
  /// The Host component's list of device [deviceId]; null when there is nothing to ask.
  ComponentsSource? componentsOf(String deviceId);
  String deviceName(String deviceId);

  /// Whose rApp it is when a 写入 to [deviceId] comes back without what it wrote ([hostOldWho]).
  String oldWho(String deviceId);
  Future<Map<String, dynamic>> hostGet(String deviceId);
  Future<Map<String, dynamic>> hostSet(String deviceId, Map body);
  Future<Map<String, dynamic>> hostInit(String deviceId, Map body);

  /// The Host's scheduled jobs (`host_cron`, cron spec §7).
  Future<Map<String, dynamic>> hostCron(String deviceId, Map body);

  /// Approves command job [job] as it is at [sig] (cron spec §10); null when done, else why not.
  Future<String?> approveHostCron(String deviceId, String job, String sig);

  /// `host_act` (apply-now spec §6.1): the device's answer, `ok` or not; a refusal is thrown.
  Future<Map<String, dynamic>> hostAct(String deviceId, Map body);

  /// 立即上岗 and 重新上岗 (apply-now spec §4), the page staying where it is; null: one is already under way.
  Future<HostActResult?> onboardHost(String deviceId);
  Future<HostActResult?> restartHost(String deviceId);

  /// How the Host is now; null: not known.
  HostKind? hostKind(String deviceId);

  /// What the Host is doing that 重新上岗 would cut off (「干活」「等你确认」); null: nothing.
  String? hostBusy(String deviceId);

  /// 「所有 Host 都这么叫我」: every other Host is told [call].
  void callEveryHost(String call, {String? except});

  /// The call the owner gave last (synced, spec §7), else one some Host was not told yet; null when neither.
  String? get lastCall;

  /// The owner gave [call] (the settings page or 上岗): it is the last one now, on every device.
  void noteCall(String call);

  /// The phone shell is on (also on a tablet): 上岗 is a whole page there, never a dialog.
  bool get phoneForm;

  /// [f] under the app's wait card while it is slow: [what] (「正在打开 Host 设置…」), on [detail].
  Future<T> waitFor<T>(String what, Future<T> Function() f, {String? detail});

  /// Whether this app can pick a picture for the avatar (a photo or a file).
  bool get canPickAvatar;

  /// A picture picked for the avatar, as PNG bytes small enough for `host_set`; null when cancelled.
  Future<Uint8List?> pickAvatar();

  /// 「职责」 (host roles and maze spec §11): the managers and the gardener in the center service; null: the page shows
  /// neither 「职责」 nor 「迷宫」, nor the band's tags.
  HostRoles? get roles;
}

/// The longest side of an avatar as it is sent: the band shows it at 78, the ring box is 128.
const avatarSide = 256;

/// [raw] (any picture Flutter decodes) as a PNG at most [avatarSide] on its longer side. Throws when it is no picture.
Future<Uint8List> avatarBytes(Uint8List raw) async {
  final buf = await ui.ImmutableBuffer.fromUint8List(raw);
  try {
    final desc = await ui.ImageDescriptor.encoded(buf);
    try {
      final scale = math.min(1.0, avatarSide / math.max(desc.width, desc.height));
      final codec = await desc.instantiateCodec(
          targetWidth: math.max(1, (desc.width * scale).round()), targetHeight: math.max(1, (desc.height * scale).round()));
      try {
        final frame = await codec.getNextFrame();
        final png = await frame.image.toByteData(format: ui.ImageByteFormat.png);
        frame.image.dispose();
        if (png == null) throw FormatException(lookupUiAL10n(currentLanguage.locale).hostSettingsPictureUnreadable);
        return png.buffer.asUint8List();
      } finally {
        codec.dispose();
      }
    } finally {
      desc.dispose();
    }
  } finally {
    buf.dispose();
  }
}

class MainStateHostLink implements HostSettingsLink {
  MainStateHostLink(this.state);
  final MainState state;

  bool _local(String id) => id == state.localLoadId;

  @override
  ComponentsSource? componentsOf(String deviceId) => componentsSourceOf(state, _local(deviceId) ? null : deviceId);
  @override
  String deviceName(String deviceId) => _local(deviceId)
      ? switch (state.monitor?.status?.name) { final n? when n.isNotEmpty => n, _ => lookupUiAL10n(currentLanguage.locale).hostSettingsThisDevice }
      : state.deviceName(deviceId);
  @override
  String oldWho(String deviceId) => hostOldWho(ownService: caps.hasService, local: _local(deviceId), name: deviceName(deviceId));
  @override
  Future<Map<String, dynamic>> hostGet(String deviceId) => state.hostGet(deviceId);
  @override
  Future<Map<String, dynamic>> hostSet(String deviceId, Map body) => state.hostSet(deviceId, body);
  @override
  Future<Map<String, dynamic>> hostInit(String deviceId, Map body) => state.hostInit(deviceId, body);
  @override
  Future<Map<String, dynamic>> hostCron(String deviceId, Map body) => state.hostCron(deviceId, body);
  @override
  Future<String?> approveHostCron(String deviceId, String job, String sig) => state.approveHostCron(deviceId, job, sig);
  @override
  Future<Map<String, dynamic>> hostAct(String deviceId, Map body) => state.hostAct(deviceId, body);
  @override
  Future<HostActResult?> onboardHost(String deviceId) => state.onboardHost(deviceId, reveal: false);
  @override
  Future<HostActResult?> restartHost(String deviceId) => state.restartHost(deviceId, reveal: false);
  @override
  HostKind? hostKind(String deviceId) => state.hostPresenceOf(deviceId)?.kind;
  @override
  String? hostBusy(String deviceId) => state.hostBusy(deviceId);
  @override
  void callEveryHost(String call, {String? except}) => state.callEveryHost(call, except: except);
  @override
  String? get lastCall => state.lastCall;
  @override
  void noteCall(String call) => state.noteCall(call);
  @override
  bool get phoneForm => state.phoneForm;
  @override
  Future<T> waitFor<T>(String what, Future<T> Function() f, {String? detail}) => state.waits.run(what, f, detail: detail);

  @override
  bool get canPickAvatar => state.termPort?.attachSource != null;

  @override
  HostRoles? get roles => HostRoles(
        pms: state.projectPms,
        projectNames: () => {for (final p in state.projects) p.id: p.name},
        info: state.pmDevice,
      );

  @override
  Future<Uint8List?> pickAvatar() async {
    final src = state.termPort?.attachSource;
    if (src == null) return null;
    final paths = await src.pick(src.kinds.contains(AttachKind.photos) ? AttachKind.photos : AttachKind.files);
    if (paths.isEmpty) return null;
    try {
      return await avatarBytes(await File(paths.first).readAsBytes());
    } on FileSystemException catch (e) {
      throw FormatException(lookupUiAL10n(currentLanguage.locale).hostSettingsFileUnreadable(e.osError?.message ?? e.message));
    } on Exception {
      throw FormatException(lookupUiAL10n(currentLanguage.locale).hostSettingsNotPicture);
    } finally {
      // Copies made for this: each alone in a directory of its own.
      if (src.givesCopies) {
        for (final p in paths) {
          try {
            File(p).parent.deleteSync(recursive: true);
          } on FileSystemException {
            // gone already
          }
        }
      }
    }
  }

  @override
  bool operator ==(Object other) => other is MainStateHostLink && identical(other.state, state);
  @override
  int get hashCode => identityHashCode(state);
}

/// Hands the [HostSettingsLink] to the badges and the page; above the root Navigator, like [HostProfilesScope].
class HostSettingsScope extends InheritedWidget {
  const HostSettingsScope({super.key, required this.link, required super.child});
  final HostSettingsLink link;

  static HostSettingsLink? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<HostSettingsScope>()?.link;

  @override
  bool updateShouldNotify(HostSettingsScope o) => o.link != link;
}

/// The devices being asked whether they have a Host: a second tap meanwhile opens nothing more.
final _deciding = <String>{};

/// Opens device [deviceId]'s Host settings. A device whose Host component is on opens at once (the page reads the
/// rest). Else, under the wait card, a device without a Host (no rapp-host.json, the component off) gets 上岗 first,
/// and the settings once the Host is at work.
Future<void> openHostSettings(BuildContext context, String deviceId) async {
  final nav = Navigator.of(context);
  final link = HostSettingsScope.maybeOf(context);
  if (link == null) {
    return nav.push<void>(MaterialPageRoute<void>(builder: (_) => HostSettingsPage(deviceId)));
  }
  final on = link.componentsOf(deviceId)?.items?.any((c) => c.id == 'host' && c.on) ?? false;
  if (!on) {
    if (!_deciding.add(deviceId)) return;
    final bool none;
    try {
      none = await link.waitFor(context.uiAWords.hostSettingsOpening, () => _noHost(link, deviceId), detail: link.deviceName(deviceId));
    } finally {
      _deciding.remove(deviceId);
    }
    if (none) {
      if (!nav.mounted) return;
      return _onboardThenSettings(nav, deviceId);
    }
  }
  if (!nav.mounted) return;
  return nav.push<void>(MaterialPageRoute<void>(builder: (_) => HostSettingsPage(deviceId)));
}

/// What every way to set up a Host is called: the device menu's 「设置 Host…」, 需要你's 「设置 Host ›」 (SF-261213-22).
String get hostSetUpWord => _w.hostSettingsSetUp;

/// 「设置 Host ›」 (the 需要你 reminder, the phone's card) and the device menu's 「设置 Host…」: 上岗 for device [deviceId],
/// then its settings, saying 「上岗了，Host 正在启动」 (spec §5). Closed before the Host is at work: nothing more opens. A
/// second tap meanwhile opens nothing more.
Future<void> openHostSetUp(BuildContext context, String deviceId) {
  final nav = Navigator.of(context);
  if (!_deciding.add(deviceId)) return Future.value();
  return _onboardThenSettings(nav, deviceId).whenComplete(() => _deciding.remove(deviceId));
}

Future<void> _onboardThenSettings(NavigatorState nav, String deviceId) async {
  if (!await openHostOnboard(nav.context, deviceId) || !nav.mounted) return;
  return nav.push<void>(MaterialPageRoute<void>(builder: (_) => HostSettingsPage(deviceId, hint: lookupUiAL10n(currentLanguage.locale).hostOnboardDone)));
}

/// `host_get` says no rapp-host.json and the Host component is off (or not in a list asked for once). When
/// `host_get` fails, or the list cannot be had in time, there may be a Host: the settings page says what it can. A list
/// that cannot be asked at all (an old or offline device) counts as off.
Future<bool> _noHost(HostSettingsLink link, String deviceId) async {
  try {
    if ((await link.hostGet(deviceId))['config'] != null) return false;
  } catch (_) {
    return false;
  }
  final comps = link.componentsOf(deviceId);
  if (comps != null && comps.items == null && !comps.old && !comps.offline) {
    try {
      await comps.refresh().timeout(const Duration(seconds: 5));
    } catch (_) {
      return false;
    }
  }
  return !(comps?.items?.where((c) => c.id == 'host').firstOrNull?.on ?? false);
}

/// The Host row's 「设置 ›」 on the 组件 page.
Widget hostSettingsBuilder(BuildContext context, ComponentsSource source, ComponentItem item) => switch (source.deviceId) {
      final id? => HostSettingsPage(id),
      _ => Scaffold(appBar: AppBar(title: const Text('Host')), body: Center(child: Text(context.uiAWords.hostSettingsDeviceNotRead))),
    };

String hostToday() {
  final d = DateTime.now();
  String two(int n) => n.toString().padLeft(2, '0');
  return '${d.year}-${two(d.month)}-${two(d.day)}';
}

/// A directory without its trailing separator.
String _bare(String p) => p.length > 1 ? p.replaceFirst(RegExp(r'[/\\]+$'), '') : p;

/// PNG or JPEG, by the first bytes: what `host_set` takes for an avatar.
bool _isPicture(Uint8List b) =>
    b.length >= 4 && (b[0] == 0x89 && b[1] == 0x50 && b[2] == 0x4e && b[3] == 0x47 || b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff);

class HostSettingsPage extends StatefulWidget {
  const HostSettingsPage(this.deviceId, {super.key, this.hint});
  final String deviceId;

  /// Said once when the page opens (「上岗了，Host 正在启动」).
  final String? hint;

  @override
  State<HostSettingsPage> createState() => _HostSettingsPageState();
}

class _HostSettingsPageState extends State<HostSettingsPage> {
  HostSettingsLink? _link;
  ComponentsSource? _comps;
  HostSettingsDraft? _draft;

  /// What `host_get` said; null before it answered or when it failed.
  Map<String, dynamic>? _got;

  /// The device's rApp has no `host_get`.
  bool _old = false;

  /// Why `host_get` failed otherwise.
  String? _getProblem;
  HostTab? _tab;
  bool _writing = false;

  /// MODELS.md as the device said it (model tier spec §5); null: the device says nothing of it (an older rApp).
  HostModels? _models;

  /// A 模型 edit is on its way: the next waits.
  bool _modelsBusy = false;

  /// 它叫你 to tell every other Host on the next 写入.
  String? _callAll;

  /// 它叫你 as typed, kept as the last call once it is written.
  String? _callTyped;
  bool _callAllBox = true;

  /// 「启动命令是你自己写的，没改」 after a tool switch that left the command.
  String? _toolNote;

  /// Redraws the status bar's minutes.
  Timer? _clock;

  /// 写入 then 生效, and the banner of what did not take effect (apply-now spec §3).
  late final HostApply _apply = HostApply(
    write: () => _writeAll(_draft!, _link!),
    apply: (parts) => askHostAct('apply', () => _link!.hostAct(_id, {'act': 'apply', 'parts': parts})),
  )..addListener(_redraw);

  String get _id => widget.deviceId;

  ComponentItem? get _item => _comps?.items?.where((c) => c.id == 'host').firstOrNull;

  @override
  void initState() {
    super.initState();
    if (widget.hint case final h?) WidgetsBinding.instance.addPostFrameCallback((_) => _say(h));
  }

  void _say(String s) {
    if (mounted) sayBar(ScaffoldMessenger.maybeOf(context), s);
  }

  /// 「上岗」 on a device without a Host; once it is at work the page reads it again.
  Future<void> _onboard() async {
    if (!await openHostOnboard(context, _id) || !mounted) return;
    final done = context.uiAWords.hostOnboardDone;
    final profiles = HostProfilesScope.maybeOf(context);
    if (profiles != null) unawaited(profiles.load(_id));
    _comps?.refresh().catchError((_) {});
    final was = _draft;
    await _load();
    if (!identical(was, _draft)) was?.dispose();
    _say(done);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_link != null) return;
    final link = _link = HostSettingsScope.maybeOf(context);
    if (link == null) return;
    final c = _comps = link.componentsOf(_id);
    c?.addListener(_onComps);
    if (c != null && c.items == null && !c.old && !c.offline) c.refresh().catchError((_) {});
    final profiles = HostProfilesScope.maybeOf(context);
    if (profiles != null) unawaited(profiles.load(_id));
    unawaited(_load());
    _clock = Timer.periodic(const Duration(seconds: 30), (_) => _redraw());
    final roles = _roles = link.roles;
    roles?.pms.addListener(_redraw);
    if (roles != null) unawaited(roles.pms.refreshSoon());
  }

  /// 「职责」, from the app; null: none on this page.
  HostRoles? _roles;

  @override
  void dispose() {
    _clock?.cancel();
    _roles?.pms.removeListener(_redraw);
    _apply.dispose();
    _comps?.removeListener(_onComps);
    _draft?.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final w = context.uiAWords;
    Map<String, dynamic>? got;
    try {
      got = await _link!.hostGet(_id);
    } catch (e) {
      final s = '$e';
      _old = s == 'old version' || s.contains('unknown');
      if (!_old) _getProblem = w.hostSettingsHostFileUnreadable(s);
    }
    if (!mounted) return;
    final item = _item;
    final config = got?['config'];
    setState(() {
      _got = got;
      _models = got?['models'] is Map ? HostModels.from(got!['models'] as Map) : null;
      _fromItem = item != null;
      final cron = got?['cron'];
      _draft = HostSettingsDraft(item?.config ?? const {}, item?.rev ?? 0, config is Map ? config : null, got?['rev'] as String?,
          soul: got?['soul'] is Map ? got!['soul'] as Map : null,
          cron: cron is Map ? cron : null,
          scope: got?['scope'] is Map ? got!['scope'] as Map : null)
        ..installable = hostInstallable(got)
        ..addListener(_redraw);
    });
  }

  void _redraw() {
    if (mounted) setState(() {});
  }

  /// The draft's component part came from the list (not the empty stand-in before the list came).
  bool _fromItem = false;

  /// The list changed: the component part of the draft follows it.
  void _onComps() {
    final d = _draft, item = _item;
    if (d != null && item != null && (!_fromItem || item.rev != d.componentRev)) {
      _fromItem = true;
      d.rebase(component: item.config ?? const {}, componentRev: item.rev);
    }
    _redraw();
  }

  bool get _hostEditable => !_old && _getProblem == null && (_draft?.hasHostFile ?? false);

  /// The soul matrix can be written: the device reads SOUL.md for it.
  bool get _soulEditable => !_old && _getProblem == null && (_draft?.hasSoul ?? false);

  /// The line that says why the soul matrix is greyed.
  String? get _soulLine {
    if (_old) return context.uiAWords.hostSettingsOld;
    if (_getProblem case final p?) return p;
    if (_draft?.soulProblem case final p?) return context.uiAWords.hostSettingsSoulUnreadable(p);
    if (!(_draft?.hasSoul ?? false)) return context.uiAWords.hostSettingsOld;
    return null;
  }

  bool get _compEditable {
    final c = _comps;
    return _item != null && c != null && !c.offline && !c.old;
  }

  /// The line that says why rapp-host.json's fields are greyed.
  String? get _hostLine {
    if (_old) return context.uiAWords.hostSettingsOld;
    if (_getProblem case final p?) return p;
    if (_draft != null && !_draft!.hasHostFile) {
      // The device writes the default for a Host at work within a round (host component's heal).
      return (_item?.on ?? false) ? context.uiAWords.hostSettingsHostFileHealing : context.uiAWords.hostSettingsHostFileMissing;
    }
    return null;
  }

  /// The Host's directory: as the component sets it, else the one the device uses.
  String get _dir => switch (_draft?.dir) { final d? when d.isNotEmpty => d, _ => '${_got?['dir'] ?? ''}' };

  // ---- writing ----

  Future<void> _write() async {
    final d = _draft, link = _link;
    if (d == null || link == null || _writing || _apply.busy) return;
    setState(() => _writing = true);
    final call = _callAll, typed = _callTyped, callChanged = d.callChanged;
    final profiles = HostProfilesScope.maybeOf(context);
    // The picture the Host has now, for 退回上次 when a new one goes.
    final had = d.avatar == null ? null : profiles?.avatarOf(_id);
    final out = await _apply.save(d, avatarBefore: had);
    if (!mounted) return;
    if (out.wrote) {
      if (call != null && callChanged) link.callEveryHost(call, except: _id);
      if (typed != null) link.noteCall(typed);
      _callAll = _callTyped = null;
    }
    _written(out.said);
  }

  /// After a 写入, a 重试 or a 退回上次: the button back, what took effect said, the profile read again.
  void _written(String? said) {
    final profiles = HostProfilesScope.maybeOf(context);
    if (profiles != null) unawaited(profiles.load(_id));
    setState(() => _writing = false);
    if (said != null) _say(said);
  }

  /// The banner's 「重试」 ([back]: false) or 「退回上次」.
  Future<void> _fix({required bool back}) async {
    final d = _draft;
    if (d == null || _link == null || _writing || _apply.busy) return;
    setState(() => _writing = true);
    final out = back ? await _apply.back(d) : await _apply.retry(d);
    if (!mounted) return;
    _written(out.said);
  }

  /// The Host's name as the page shows it.
  String get _shownName => switch (_draft?.name) {
        final n? when n.isNotEmpty => n,
        _ => HostProfilesScope.maybeOf(context)?.profileOf(_id)?.name ?? 'Host',
      };

  /// 「立即上岗」 (not at work) or 「重新上岗…」 (at work, asked first) from the status area (apply-now spec §4).
  Future<void> _act({required bool restart}) async {
    final link = _link;
    if (link == null || _writing || _apply.busy) return;
    final name = _shownName;
    if (restart && (!await confirmHostRestart(context, name, link.hostBusy(_id)) || !mounted)) return;
    final said = restart
        ? await _apply.act(() => link.restartHost(_id), (r) => hostRestartedText(name, r), restart: true)
        : await _apply.act(() => link.onboardHost(_id), (_) => hostOnboardedText(name));
    _acted(said);
  }

  /// The act banner's 「重试」: 重新上岗 is asked again, with what the Host is doing now (it may be back and at work).
  Future<void> _retryAct() async {
    final link = _link;
    if (link == null || _writing || _apply.busy) return;
    if (_apply.retryAsks && (!await confirmHostRestart(context, _shownName, link.hostBusy(_id)) || !mounted)) return;
    _acted(await _apply.retryAct());
  }

  void _acted(String? said) {
    if (!mounted) return;
    _comps?.refresh().catchError((_) {});
    if (said != null) _say(said);
  }

  /// The Host is at work: as the app sees it, else as its component says.
  bool get _atWork => switch (_link?.hostKind(_id)) { final k? => k == HostKind.on, _ => _item?.status == 'running' };

  Future<String?> _writeAll(HostSettingsDraft d, HostSettingsLink link) async {
    final w = context.uiAWords;
    final comps = _comps ?? _NoComponents();
    final c = d.pending().component;
    final to = '${c?['config']?['dir'] ?? ''}';
    // A new directory: the component goes there first, so the Host part is written in the new one; one without
    // rapp-host.json is put to work there, with the profile as it is (spec §3.3).
    if (c != null && to.isNotEmpty && _bare(to) != _bare('${_got?['dir'] ?? ''}')) {
      final want = (c['config'] as Map).cast<String, dynamic>();
      final wasOn = _item?.on;
      // 档案用当前的 (spec §3.3): the profile as the page has it, versions and picture with it.
      final profile = d.profile;
      final pic = d.avatar ?? HostProfilesScope.maybeOf(context)?.avatarOf(_id);
      try {
        final r = await comps.set('host', config: (c['config'] as Map).cast<String, dynamic>(), rev: c['rev'] as int);
        d.rebase(component: r.item.config ?? const {}, componentRev: r.item.rev);
        if (r.stale) return hostStaleText;
      } catch (e) {
        return w.hostSettingsComponentNotSaved('$e');
      }
      var got = await link.hostGet(_id);
      if (got['config'] == null) {
        final tool = d.tool;
        final init = await link.hostInit(_id, {
          'dir': to,
          'harness': hostProgramOk(tool) && (d.installable?.contains(tool) ?? true)
              ? tool
              : (hostToolChoices(_got).firstOrNull?.program ?? 'claude'),
          'name': d.name.isEmpty ? 'Host' : d.name,
          'since': d.since.isEmpty ? hostToday() : d.since,
          if (d.call.isNotEmpty) 'call': d.call,
        });
        if (!hostInitOk(init)) {
          final failed = [for (final s in (init['steps'] as List? ?? const [])) if (s is Map && s['ok'] != true) s].firstOrNull;
          final why = failed == null
              ? compFailureNow(init) ?? init['error']
              : serviceWordNow(failed['why_code'] as String?, argsOf(failed['why_args'])) ?? failed['why'] ?? init['error'];
          return w.hostSettingsNewDirNotReady('${failed?['step'] ?? ''}', '${why ?? ''}').trim();
        }
        // Putting the Host to work set the component as a new Host has it (the bare tool, patrol on, switched on):
        // what this 写入 asked for goes back over that.
        if (await _componentAgain(comps, d, want, wasOn) case final why?) return why;
        got = await link.hostGet(_id);
        if (await _carryProfile(link, d, profile, pic, got['rev']) case final why?) return why;
        got = await link.hostGet(_id);
      }
      _got = got;
      d.rebase(
          hostConfig: got['config'] is Map ? got['config'] as Map : null,
          hostRev: got['rev'] as String?,
          soul: got['soul'] is Map ? got['soul'] as Map : null,
          scope: got['scope'] is Map ? got['scope'] as Map : null);
    }
    return writeDraft(d,
        comps: comps,
        hostSet: (body) => link.hostSet(_id, body),
        hostGet: () => link.hostGet(_id),
        oldWho: link.oldWho(_id),
        hostCron: (body) => link.hostCron(_id, body));
  }

  /// The whole [profile] (and the picture [pic], when it is one the service takes) into the new directory's
  /// rapp-host.json at [rev]: 上岗 wrote only the name, the first day and the call.
  Future<String?> _carryProfile(HostSettingsLink link, HostSettingsDraft d, Map<String, dynamic> profile, Uint8List? pic, Object? rev) async {
    final w = context.uiAWords;
    final p = {...profile}..remove('avatar'); // named in the old directory; the service names the new one
    final send = pic != null && pic.length <= 512 * 1024 && _isPicture(pic);
    try {
      final r = await link.hostSet(_id, {'rev': rev, 'set': {'profile': p}, if (send) 'avatar': base64Encode(pic)});
      if (r['error'] != null || r['ok'] == false) {
        return w.hostSettingsNewDirProfileNotSaved(compFailureNow(r) ?? '${r['error'] ?? w.hostSettingsUnknownError}');
      }
    } catch (e) {
      return w.hostSettingsNewDirProfileNotSaved('$e');
    }
    if (send && d.avatar != null) d.avatar = null;
    return null;
  }

  /// Writes the component settings [want] (and the switch as it was, [on]) again, at whatever revision the device has now.
  Future<String?> _componentAgain(ComponentsSource comps, HostSettingsDraft d, Map<String, dynamic> want, bool? on) async {
    final w = context.uiAWords;
    var rev = d.componentRev;
    try {
      for (var i = 0; i < 3; i++) {
        final r = await comps.set('host', on: on, config: want, rev: rev);
        if (!r.stale) {
          d.rebase(component: r.item.config ?? const {}, componentRev: r.item.rev);
          return null;
        }
        rev = r.item.rev;
      }
      return w.hostSettingsComponentBusy;
    } catch (e) {
      return w.hostSettingsComponentNotSaved('$e');
    }
  }

  /// 「上一轮巡检 N 分钟前 · 下一轮 N 分钟后」: from the last round `host_get` read and the interval in the file.
  String get _rounds {
    final w = context.uiAWords;
    final item = _item;
    if (item != null && (!item.on || item.config?['patrol'] != true)) return w.hostSettingsPatrolOff;
    final r = _got?['round'];
    final epoch = r is Map ? r['epoch'] : null;
    if (epoch is! num || epoch <= 0) return w.hostSettingsRoundsUnknown;
    final cfg = _got?['config'];
    final every = switch (cfg is Map ? cfg['every_minutes'] : null) { final num n when n > 0 => n, _ => 15 };
    final now = DateTime.now().millisecondsSinceEpoch / 1000;
    final ago = math.max(0, ((now - epoch) / 60).floor());
    final next = ((epoch + every * 60 - now) / 60).ceil();
    return next > 0 ? w.hostSettingsRounds(ago, next) : w.hostSettingsRoundsNextNow(ago);
  }

  void _revert() {
    _callAll = _callTyped = null;
    _toolNote = null;
    _draft?.revert();
  }

  /// Back: asks first when there are changes. Pops with [NavigatorState.pop], which the [PopScope] does not stop.
  Future<void> _leave() async {
    final n = _draft?.changes ?? 0;
    final nav = Navigator.of(context);
    if (n == 0) {
      if (nav.canPop()) nav.pop();
      return;
    }
    final drop = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => AlertDialog(
        content: Text(ctx.uiAWords.hostSettingsLeaveAsk(n)),
        actions: [
          TextButton(onPressed: () => Navigator.of(ctx).pop(false), child: Text(ctx.uiAWords.hostSettingsKeep)),
          TextButton(onPressed: () => Navigator.of(ctx).pop(true), child: Text(ctx.uiAWords.hostSettingsDiscard)),
        ],
      ),
    );
    if (drop != true || !mounted) return;
    _revert();
    if (nav.canPop()) nav.pop();
  }

  // ---- building ----

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final link = _link;
    final d = _draft;
    final profiles = HostProfilesScope.maybeOf(context);
    return PopScope(
      canPop: (d?.changes ?? 0) == 0,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) _leave();
      },
      child: Scaffold(
        backgroundColor: t.bg,
        body: SafeArea(
          child: LayoutBuilder(builder: (context, box) {
            // Two columns: a wide page, and a tablet held landscape (the screen's shape: a keyboard does not change it).
            final screen = MediaQuery.sizeOf(context);
            final platform = Theme.of(context).platform;
            final pad = (platform == TargetPlatform.iOS || platform == TargetPlatform.android) &&
                !(link?.phoneForm ?? false) &&
                screen.shortestSide >= _narrowAt;
            final full = box.maxWidth >= hostWideAt;
            final wide = full || (pad && screen.width > screen.height && screen.width >= hostPadWideAt);
            final short = wide && pad && screen.height < _shortAt;
            const tabs = HostTab.values;
            // Landscape lands on 巡检, portrait on 档案 (spec §2).
            final tab = _tab ?? (wide ? HostTab.patrol : HostTab.profile);
            final none = d != null && _got != null && _got!['config'] == null && !(_item?.on ?? false);
            Widget body;
            if (link == null) {
              body = _center(context, context.uiAWords.hostSettingsCantRead);
            } else if (d == null) {
              body = const Center(child: BusyMark(spinner: CircularProgressIndicator()));
            } else if (none) {
              body = _NoHost(key: const Key('host-none'), onOnboard: _onboard);
            } else {
              body = Column(children: [
                _Band(
                  deviceId: _id,
                  wide: wide,
                  short: short,
                  profile: profiles?.profileOf(_id),
                  avatar: d.avatar ?? profiles?.avatarOf(_id),
                  asks: switch (_got?['ask_open']) { final num n => n.toInt(), _ => null },
                  name: d.name,
                  call: d.call,
                  onDuty: _item?.status == 'running',
                  deviceName: link.deviceName(_id),
                  pm: _roles?.pms.projectsOf(_id).isNotEmpty ?? false,
                  gardener: _roles != null && _roles!.pms.gardener == _id,
                ),
                Divider(height: t.stroke, color: t.line),
                Expanded(child: _tabBody(context, tab, wide, short, d, profiles?.profileOf(_id))),
                Divider(height: t.stroke, color: t.line),
                _StatusBar(
                  _rounds,
                  atWork: _atWork,
                  onAct: _writing || _apply.busy ? null : (restart) => _act(restart: restart),
                ),
              ]);
            }
            return Column(children: [
              _TopBar(
                tabs: none || d == null ? const [] : tabs,
                tab: tab,
                short: short,
                onTab: (x) => setState(() => _tab = x),
                changes: d?.changes ?? 0,
                // Not while 立即上岗 / 重新上岗 runs either: the two would answer into one banner.
                writing: _writing || _apply.busy,
                onBack: _leave,
                onRevert: _revert,
                onWrite: _write,
              ),
              Divider(height: t.stroke, color: t.line),
              // What did not take effect: until a button is used, the page closes or a later 写入 takes.
              if (_apply.problem case final p?)
                _ApplyBanner(
                  problem: p,
                  busy: _writing || _apply.busy,
                  onRetry: () => _fix(back: false),
                  onBack: () => _fix(back: true),
                ),
              // 立即上岗 / 重新上岗's, under the 写入's: 「重试」 only.
              if (_apply.actProblem case final p?)
                _ApplyBanner(
                  problem: p,
                  busy: _writing || _apply.busy,
                  onRetry: _retryAct,
                  onBack: () {},
                  keys: 'host-act-banner',
                ),
              // Why the Host component itself is degraded / in error (e.g. arrived from 「没起来 · 打开设置」).
              if (_item case final item? when !none && (item.status == 'degraded' || item.status == 'error') && item.reason != null)
                _TroubleBanner(reason: item.reason!, fix: item.fix),
              Expanded(child: body),
            ]);
          }),
        ),
      ),
    );
  }

  Widget _center(BuildContext context, String s) =>
      Center(child: Text(s, style: _base(context).copyWith(color: RappTokens.of(context).muted)));

  Widget _tabBody(BuildContext context, HostTab tab, bool wide, bool short, HostSettingsDraft d, HostProfile? p) {
    if (tab == HostTab.soul) {
      // Landscape: the sliders scroll on their own and the radar stays put (SF-261213-09); portrait: the tab scrolls.
      if (wide) return _soul(context, d, wide, short);
      return LayoutBuilder(
        builder: (context, box) => SingleChildScrollView(
          child: ConstrainedBox(constraints: BoxConstraints(minHeight: box.maxHeight), child: _soul(context, d, wide, short)),
        ),
      );
    }
    final models = tab == HostTab.models;
    final line = models ? _modelsLine : _hostLine;
    final (left, right) = switch (tab) {
      HostTab.profile => (_identity(context, d, p), _workload(context, p)),
      HostTab.post => (_postLeft(context, d), _watch(context, d, short)),
      HostTab.models => (_modelsLeft(context, wide), _modelsUses(context)),
      HostTab.patrol || HostTab.soul => (_patrolLeft(context, d, short), _schedule(context, d)),
    };
    // 盯着的文件 needs more room on a short tablet: its chips would not fit a narrow column.
    final (flexLeft, flexRight) = tab == HostTab.profile || (short && tab == HostTab.post) ? (1, 1) : (3, 2);
    return LayoutBuilder(builder: (context, box) {
      final content = Padding(
        padding: EdgeInsets.symmetric(horizontal: wide ? 28 : 24, vertical: short ? 4 : 12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (line != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: alertText(context, line, key: const Key('host-line'), style: _base(context)),
            ),
          if (models && line == null) ?_modelsBanner(context),
          // 模型: the matrix across the page, 「哪类活用哪一档」 under it (SF-261213-03, plan A).
          if (models) ...[
            left,
            const SizedBox(height: 16),
            right,
          ] else if (wide)
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(flex: flexLeft, child: left),
              const SizedBox(width: 32),
              Expanded(flex: flexRight, child: right),
            ])
          else ...[
            left,
            SizedBox(height: tab == HostTab.profile ? 12 : 16),
            right,
          ],
          if (tab == HostTab.post) ?_rolesRow(d, wide),
        ]),
      );
      // A phone scrolls; an iPad has room for every tab.
      return SingleChildScrollView(child: ConstrainedBox(constraints: BoxConstraints(minHeight: box.maxHeight), child: content));
    });
  }

  /// 「职责」 and 「迷宫」 under the post's row (host roles and maze spec §11): side by side when wide, else roles first.
  Widget? _rolesRow(HostSettingsDraft d, bool wide) {
    final roles = _roles;
    if (roles == null) return null;
    final left = HostRolesBlock(deviceId: _id, pms: roles.pms, projectNames: roles.projectNames(), info: roles.info);
    final maze = _got?['maze'];
    final pms = roles.pms;
    final right = HostMazeBlock(
      d: d,
      maze: maze is Map ? maze : null,
      hasRole: hostHasRole(pms, _id),
      editable: _hostEditable,
      why: switch (pms.blocked) {
        // Not known whether it has a role: say why, not that it has none (spec §6).
        final b? when !pms.loaded => pmBlockWords(b),
        // A service from before the maze would refuse the block (rapp-patrol `edit::KEYS`), and the rest of the 写入 with it.
        _ when _got != null && maze == null => hostOldText,
        _ => null,
      },
    );
    return Padding(
      padding: const EdgeInsets.only(top: 16),
      child: wide
          ? Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(child: left),
              const SizedBox(width: 32),
              Expanded(child: right),
            ])
          : Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [left, const SizedBox(height: 16), right]),
    );
  }

  // 灵魂矩阵
  /// 12 sliders in 4 groups, each group under a line and its name; the groups' averages on a radar, and what it is
  /// (soul matrix spec §8). Every row is 48 high (the touch size), never squeezed. In landscape (SF-261213-09) the
  /// sliders are one column on the left, the groups in their order, scrolling on their own where the page is too low
  /// for them (iPad mini, the unfolded Duo); the radar stays put on the right. In portrait the radar is under them and
  /// the whole tab scrolls ([_tabBody]).
  Widget _soul(BuildContext context, HostSettingsDraft d, bool wide, bool short) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final narrow = MediaQuery.sizeOf(context).width < _narrowAt;
    final line = _soulLine;
    final edit = _soulEditable;
    const gap = 4.0, lineH = 28.0, rowH = 48.0;
    final levels = d.soulLevels;
    Widget slider(SoulTrait s) {
      final level = levels[s.key];
      return StepSlider(
        key: Key('soul-${s.key}'),
        label: s.name,
        en: s.en,
        index: (level ?? 3) - 1,
        word: level == null ? unsetWord : s.short[level - 1],
        unset: level == null,
        detail: level == null ? null : s.lines[level - 1],
        height: rowH,
        labelWidth: narrow ? 84 : 140,
        wordWidth: narrow ? 96 : 110,
        onChanged: edit ? (i) => d.setSoul(s.key, i + 1) : null,
      );
    }

    Widget group(SoulGroup g) => SizedBox(
          key: Key('soul-group-${g.name}'),
          height: rowH * 3,
          child: Row(children: [
            Container(width: 2, color: t.line),
            const SizedBox(width: 8),
            SizedBox(
              width: 22,
              child: Column(mainAxisAlignment: MainAxisAlignment.center, children: [
                for (final ch in g.name.characters) Text(ch, style: base.copyWith(color: t.muted, height: 1.2)),
              ]),
            ),
            const SizedBox(width: 10),
            Expanded(child: Column(children: [for (final s in g.traits) slider(s)])),
          ]),
        );
    final sliders = Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      for (final (i, g) in soulGroups.indexed) ...[
        if (i > 0) const SizedBox(height: gap),
        group(g),
      ],
    ]);
    final radar = SoulRadar(key: const Key('soul-radar'), values: soulAverages(levels), names: [for (final g in soulGroups) g.name]);
    final note = Text(context.uiAWords.hostSettingsSoulNote, style: base.copyWith(color: t.muted));
    final warn = line == null
        ? null
        : SizedBox(
            height: lineH,
            child: alertText(context, line, key: const Key('soul-line'), maxLines: 1, overflow: TextOverflow.ellipsis, style: base),
          );
    if (wide) {
      final vpad = short ? 4.0 : 12.0;
      return Padding(
        padding: const EdgeInsets.symmetric(horizontal: 28),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (warn != null) Padding(padding: EdgeInsets.only(top: vpad), child: warn),
          Expanded(
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(
                flex: 3,
                child: SingleChildScrollView(
                  key: const Key('soul-scroll'),
                  padding: EdgeInsets.symmetric(vertical: vpad),
                  child: sliders,
                ),
              ),
              const SizedBox(width: 32),
              Expanded(
                flex: 2,
                child: Padding(
                  padding: EdgeInsets.symmetric(vertical: vpad),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    _Head(context.uiAWords.hostSettingsSoulAverage, 'AVERAGE'),
                    // 260 high where there is room; a low page gives it less, the note stays under it.
                    Flexible(child: SizedBox(height: 260, child: radar)),
                    const SizedBox(height: 8),
                    note,
                  ]),
                ),
              ),
            ]),
          ),
        ]),
      );
    }
    return Padding(
      padding: EdgeInsets.symmetric(horizontal: narrow ? 16 : 24, vertical: 12),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        ?warn,
        sliders,
        const SizedBox(height: 12),
        Row(children: [
          SizedBox.square(dimension: 140, child: radar),
          const SizedBox(width: 16),
          Expanded(child: note),
        ]),
      ]),
    );
  }

  // 模型 (model tier spec §5): MODELS.md's rows as a matrix, a maker a line and a tier a column, across the page;
  // 「哪类活用哪一档」 under it (SF-261213-03, plan A). Each edit is written at once and confirmed with it: the page's 写入
  // is not for these.

  /// Why the 模型 tab is greyed; null when it can be used.
  String? get _modelsLine {
    if (_old) return context.uiAWords.hostSettingsOld;
    if (_getProblem case final p?) return p;
    final m = _models;
    if (m == null) return context.uiAWords.hostSettingsOld;
    if (m.problem case final p?) return context.uiAWords.hostSettingsModelsUnreadable(p);
    return null;
  }

  bool get _modelsEditable => _modelsLine == null && !_modelsBusy;

  /// Whether a row edit may be written: not while lines are unread (writing the rows would drop them unseen).
  bool get _rowsEditable => _modelsEditable && (_models?.errors.isEmpty ?? false);

  /// Over both columns: not confirmed yet with 「确认」, confirmed, or the lines that could not be read.
  Widget? _modelsBanner(BuildContext context) {
    final m = _models;
    if (m == null) return null;
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final base = _base(context);
    final quiet = m.confirmed && m.errors.isEmpty;
    final say = m.errors.isNotEmpty
        ? hostModelsErrorsText
        : (quiet ? hostModelsConfirmedText : (m.rows.isEmpty ? hostModelsEmptyText : hostModelsUnconfirmedText));
    return Container(
      key: const Key('models-banner'),
      margin: const EdgeInsets.only(bottom: 8),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: quiet
          ? null
          // Paper: no wash, only the orange frame.
          : BoxDecoration(color: t.eink ? null : t.warn.withValues(alpha: 0.10), borderRadius: BorderRadius.circular(t.r), border: t.frame(t.warn)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          Expanded(child: Text(say, key: const Key('models-state'), style: base.copyWith(color: quiet ? t.muted : t.text))),
          if (!quiet) ...[
            if (m.errors.isNotEmpty)
              TextButton(
                key: const Key('models-drop-bad'),
                onPressed: _modelsEditable ? () => _sendModels(rows: m.rows, confirm: false, dropUnreadable: true) : null,
                child: Text(w.hostSettingsModelsDropBad),
              ),
            const SizedBox(width: 8),
            FilledButton(
              key: const Key('models-confirm'),
              onPressed: _modelsEditable && m.canConfirm ? () => _sendModels() : null,
              child: Text(w.hostSettingsModelsConfirm),
            ),
          ],
        ]),
        for (final e in m.errors)
          Padding(
            key: Key('models-error-${e.line}'),
            padding: const EdgeInsets.only(top: 4),
            child: Text(e.why.isEmpty ? w.hostSettingsModelsErrorLine(e.line, e.text) : w.hostSettingsModelsErrorLineWhy(e.line, e.text, e.why),
                style: _mono(context, (base.fontSize ?? 15) - 2, t.warn)),
          ),
      ]),
    );
  }

  /// The matrix; [wide]: the makers' column has room for the icon and the name on one line.
  Widget _modelsLeft(BuildContext context, bool wide) {
    final m = _models;
    final t = RappTokens.of(context);
    final rows = m?.rows ?? const <HostModelRow>[];
    final edit = _rowsEditable;
    // A maker's empty cells have 「＋」 where there is a model of it to add.
    final addable = {
      for (final g in _modelChoices(rows))
        if (g.first.isNotEmpty || g.more.isNotEmpty) g.vendor,
    };
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Head(
        context.uiAWords.hostSettingsTabModels,
        'MODELS',
        trailing: TextButton(key: const Key('models-add'), onPressed: edit ? _addModel : null, child: Text(context.uiAWords.hostSettingsAddOne)),
      ),
      if (m != null && rows.isEmpty)
        Text(hostModelsEmptyText, style: _base(context).copyWith(color: t.muted))
      else if (rows.isNotEmpty)
        _ModelMatrix(
          key: const Key('models-matrix'),
          lines: hostModelMatrix(rows),
          wide: wide,
          onModel: edit ? _editModel : null,
          onAdd: edit ? _addModelAt : null,
          addable: addable,
        ),
    ]);
  }

  Widget _modelsUses(BuildContext context) {
    final t = RappTokens.of(context);
    final uses = _models?.uses?.trim() ?? '';
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Head(context.uiAWords.hostSettingsUses, 'USES'),
      InkWell(
        key: const Key('models-uses'),
        onTap: _modelsEditable ? _editUses : null,
        borderRadius: BorderRadius.circular(t.r),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Expanded(
              child: Text(uses.isEmpty ? hostModelsNoUsesText : uses,
                  style: _base(context).copyWith(color: uses.isEmpty || !_modelsEditable ? t.muted : t.text)),
            ),
            if (_modelsEditable) Icon(Icons.chevron_right, color: t.muted, size: 20),
          ]),
        ),
      ),
    ]);
  }

  /// Writes the model policy: [rows] and [uses] where they change, confirmed with them unless [confirm] is false (lines
  /// not read are never confirmed). Stale: the page takes what the device has now and says so.
  Future<void> _sendModels({List<HostModelRow>? rows, String? uses, bool confirm = true, bool dropUnreadable = false}) async {
    final m = _models, link = _link;
    if (m == null || link == null || _modelsBusy) return;
    setState(() => _modelsBusy = true);
    final body = hostModelsBody(m, rows: rows, uses: uses, confirm: confirm && m.errors.isEmpty, dropUnreadable: dropUnreadable);
    final r = await writeHostModels((b) => link.hostSet(_id, b), body, oldWho: link.oldWho(_id));
    if (!mounted) return;
    setState(() {
      _modelsBusy = false;
      if (r.now case final now?) _models = now;
    });
    if (r.said case final s?) _say(s);
    // The cards take the confirmed rows from the component list.
    if (r.said == null) _comps?.refresh().catchError((_) {});
  }

  /// The models the Host's AI tool lists itself (opencode, agy), where the device says them (SF-261214-02).
  HostToolModels? get _toolModels => hostToolModels(_got?['model_list']);

  /// What the choosers offer, but the rows [have]: the tool's own list, else the table.
  List<HostModelGroup> _modelChoices(List<HostModelRow> have) => switch (ModelTable.current) {
        final table? => hostModelChoices(table, have, tool: _toolModels),
        _ => const [],
      };

  /// A model tapped (SF-261214-02): the models of its maker to put in its place, in its cell's tier, it checked; then
  /// 「放到别的档」 and 删掉.
  Future<void> _editModel(HostModelRow r) async {
    final m = _models;
    if (m == null) return;
    final tier = tierOf(r.tier) ?? Tier.strong;
    final choices = _modelChoices([for (final x in m.rows) if (!x.sameAs(r)) x]).where((g) => g.vendor == r.vendor).toList();
    final act = await showDialog<_ModelAct>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => _ModelPickDialog(choices: choices, into: tier, current: r),
    );
    final now = _models;
    if (act == null || now == null || !mounted) return;
    final HostModelRow? put = switch (act) {
      (pick: final o?, move: _, delete: _) => o.row(tier),
      (pick: _, move: final t?, delete: _) => r.withTier(t.name),
      _ => null,
    };
    if (put != null && put.sameAs(r) && put.tier == r.tier) return;
    await _sendModels(rows: [
      for (final x in now.rows)
        if (!x.sameAs(r)) x else ?put,
    ]);
  }

  /// 「加一个」: a model·depth in the tier the table puts it.
  Future<void> _addModel() async {
    final m = _models;
    if (m == null) return;
    final act = await showDialog<_ModelAct>(context: context, animationStyle: popupMotion(context), builder: (_) => _ModelPickDialog(choices: _modelChoices(m.rows)));
    final now = _models, picked = act?.pick;
    if (picked == null || now == null || !mounted) return;
    final row = picked.row(picked.tier);
    if (now.rows.any(row.sameAs)) return;
    await _sendModels(rows: [...now.rows, row]);
  }

  /// An empty cell's 「＋」: [vendor]'s models only; the pick goes into [tier].
  Future<void> _addModelAt(String vendor, Tier tier) async {
    final m = _models;
    if (m == null) return;
    final choices = _modelChoices(m.rows).where((g) => g.vendor == vendor).toList();
    final act = await showDialog<_ModelAct>(context: context, animationStyle: popupMotion(context), builder: (_) => _ModelPickDialog(choices: choices, into: tier));
    final now = _models, picked = act?.pick;
    if (picked == null || now == null || !mounted) return;
    final row = picked.row(tier);
    if (now.rows.any(row.sameAs)) return;
    await _sendModels(rows: [...now.rows, row]);
  }

  Future<void> _editUses() async {
    final w = context.uiAWords;
    final v = await _askText(context, w.hostSettingsUses, _models?.uses ?? '', hint: w.hostSettingsUsesHint, lines: 6);
    if (v == null || !mounted || v.trim() == (_models?.uses ?? '').trim()) return;
    await _sendModels(uses: v.trim());
  }

  // 巡检
  Widget _patrolLeft(BuildContext context, HostSettingsDraft d, bool short) {
    final w = context.uiAWords;
    final host = _hostEditable;
    final r = d.report;
    final config = _got?['config'];
    final ask = switch ((_got?['ask_file'], config is Map ? config['files'] : null)) {
      (final String inUse, _) => inUse,
      (_, final Map f) when f['decide'] is String => f['decide'] as String,
      _ => 'ASK.md',
    };
    void rep({bool? bad, bool? recovered, bool? status, bool? decide, bool? daily}) => d.report = (
          bad: bad ?? r.bad,
          recovered: recovered ?? r.recovered,
          status: status ?? r.status,
          decide: decide ?? r.decide,
          daily: daily ?? r.daily,
        );
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Head(
        w.hostSettingsPatrolLoop,
        'PATROL LOOP',
        trailing: Switch(
          key: const Key('host-patrol'),
          value: d.patrol,
          onChanged: _compEditable ? (v) => d.patrol = v : null,
        ),
      ),
      StepSlider(
        label: w.hostSettingsFrequency,
        en: 'FREQUENCY',
        index: d.frequencyIndex,
        word: d.frequencyCustom ? w.hostSettingsEveryMinutes(d.everyMinutes) : frequencyStops.words[d.frequencyIndex],
        custom: d.frequencyCustom,
        onChanged: host ? (i) => d.frequencyIndex = i : null,
      ),
      StepSlider(
        label: w.hostSettingsPromptness,
        en: 'PROMPTNESS',
        index: d.promptIndex,
        word: d.promptCustom ? w.hostSettingsWaitRounds(d.blockedRounds) : promptStops.words[d.promptIndex],
        custom: d.promptCustom,
        onChanged: host ? (i) => d.promptIndex = i : null,
      ),
      const SizedBox(height: 8),
      _Head(w.hostSettingsReports, 'REPORTS'),
      _SwitchRow('bad', w.hostSettingsReportBad, w.hostSettingsReportBadDesc, r.bad, host ? (v) => rep(bad: v) : null, short: short),
      _SwitchRow('recovered', w.hostSettingsReportRecovered, w.hostSettingsReportRecoveredDesc, r.recovered, host ? (v) => rep(recovered: v) : null, short: short),
      _SwitchRow('status', w.hostSettingsReportStatus, w.hostSettingsReportStatusDesc, r.status, host ? (v) => rep(status: v) : null, short: short),
      _SwitchRow('decide', w.hostSettingsReportDecide, w.hostSettingsReportDecideDesc(ask), r.decide, host ? (v) => rep(decide: v) : null, short: short),
      _SwitchRow('daily', w.hostSettingsReportDaily, w.hostSettingsReportDailyDesc, r.daily, host ? (v) => rep(daily: v) : null, short: short),
    ]);
  }

  /// 定时任务 (cron spec §7): one row a job, 「＋ 加一条」; a command the Host added waits with 「批准」「不要」.
  Widget _schedule(BuildContext context, HostSettingsDraft d) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final ok = !_old && d.hasCron;
    final jobs = d.cronJobs;
    final muted = _base(context).copyWith(color: t.muted);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Head(
        w.hostSettingsSchedule,
        'SCHEDULE',
        trailing: ok ? TextButton(key: const Key('cron-add'), onPressed: () => _editCron(d, null), child: Text(w.hostSettingsAddLine)) : null,
      ),
      if (!ok) ...[
        if (d.say case final say? when '${say['text'] ?? ''}'.isNotEmpty)
          _ListRow(id: 'say', label: w.hostSettingsSayEvery('${say['every_minutes'] ?? '—'}'), value: w.hostSettingsSayText('${say['text']}')),
        Text(d.cronProblem != null ? w.hostSettingsCronUnreadable('${d.cronProblem}') : w.hostSettingsCronOld, key: const Key('cron-old'), style: muted),
      ] else if (jobs.isEmpty)
        Text(w.hostSettingsCronNone, key: const Key('cron-none'), style: muted)
      else
        for (final j in jobs)
          _CronRow(
            job: j,
            onTap: () => _editCron(d, j),
            onSwitch: (v) => d.setCronEnabled(j.id, v),
            answered: _cronAnswered.contains(j.id),
            edited: d.cronEdited(j.id),
            onApprove: () => _approveCron(j),
            onReject: () => _rejectCron(d, j),
          ),
    ]);
  }

  /// Jobs approved or refused here: their buttons go at once.
  final _cronAnswered = <String>{};

  Future<void> _approveCron(CronJob j) async {
    final link = _link;
    if (link == null) return;
    final why = await link.approveHostCron(_id, j.id, j.sig ?? '');
    if (!mounted) return;
    if (why == null) setState(() => _cronAnswered.add(j.id));
    _say(why ?? context.uiAWords.hostSettingsCronApproved);
  }

  Future<void> _rejectCron(HostSettingsDraft d, CronJob j) async {
    final w = context.uiAWords;
    final link = _link;
    if (link == null) return;
    String? why;
    try {
      final r = await link.hostCron(_id, {'act': 'reject', 'job': j.id});
      if (r['ok'] == false) {
        why = w.hostSettingsCronStopFailed(compFailureNow(r) ?? '${r['error'] ?? w.hostSettingsUnknownError}');
      } else {
        d.rebaseCron(r);
      }
    } catch (e) {
      why = w.hostSettingsCronStopFailed('$e');
    }
    if (!mounted) return;
    if (why == null) setState(() => _cronAnswered.add(j.id));
    _say(why ?? w.hostSettingsCronStopped);
  }

  Future<void> _editCron(HostSettingsDraft d, CronJob? j) async {
    final r = await showDialog<Object>(context: context, animationStyle: popupMotion(context), builder: (_) => CronJobDialog(job: j, taken: {for (final x in d.cronJobs) x.id}));
    if (r == null || !mounted) return;
    if (r == CronJobDialog.delete && j != null) return d.removeCronJob(j.id);
    if (r is Map<String, dynamic>) d.putCronJob(r);
  }

  // 岗位
  Widget _postLeft(BuildContext context, HostSettingsDraft d) {
    final comp = _compEditable;
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    // 范围 (who-directory spec §5.5): a device that says nothing of it has no row.
    final scopeProblem = d.scopeProblem;
    final scopeEditable = !_old && _getProblem == null && d.hasScope;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Head(w.hostSettingsTabPost, 'POST'),
      if (d.hasScope || scopeProblem != null)
        _ListRow(
          id: 'scope',
          label: w.hostSettingsScope,
          value: scopeProblem != null ? w.hostSettingsScopeUnreadable : (d.scopeText.isEmpty ? w.hostSettingsNotSet : d.scopeText),
          lines: 2,
          onTap: scopeEditable
              ? () async {
                  final v = await _askText(context, w.hostSettingsScope, d.scopeText, hint: w.hostSettingsScopeHint, lines: 3);
                  if (v != null) d.scopeText = v;
                }
              : null,
        ),
      _ListRow(
        id: 'dir',
        label: w.hostSettingsDir,
        value: _dir.isEmpty ? '—' : _dir,
        lines: 2,
        onTap: comp
            ? () async {
                final v = await _askText(context, w.hostSettingsDir, _dir, hint: w.hostSettingsDirHint);
                if (v != null && v.trim().isNotEmpty) d.dir = v.trim();
              }
            : null,
      ),
      _ListRow(
        id: 'tool',
        label: w.hostSettingsTool,
        value: hostToolName(d.tool, _got),
        onTap: comp ? () => _pickTool(d) : null,
      ),
      if (hostToolOwn(d.tool, _got))
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Text(hostAgentsMdText, key: const Key('host-tool-agents'), style: _base(context).copyWith(color: t.muted)),
        ),
      // Only Claude Code's sandbox keeps the Host out of rApp's data, its approvals among it (SF-261213-31 ②).
      if (hostToolUnguarded(d.tool))
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Text(w.hostSettingsToolUnguarded(hostToolName(d.tool, _got)),
              key: const Key('host-tool-unguarded'), style: _base(context).copyWith(color: t.accent)),
        ),
      _ListRow(
        id: 'start',
        label: w.hostSettingsStart,
        value: d.start.isEmpty ? '—' : d.start.join(' '),
        onTap: comp
            ? () async {
                final v = await _askText(context, w.hostSettingsStart, d.start.join(' '));
                if (v == null) return;
                final words = v.trim().split(RegExp(r'\s+')).where((x) => x.isNotEmpty).toList();
                if (words.isNotEmpty) {
                  _toolNote = null;
                  d.start = words;
                }
              }
            : null,
      ),
      // Read only (host-rename-fix): the terminal takes the Host's name from 「名字」, and the service renames it then. A
      // name written here opened a second terminal and left the Host running in the first.
      _ListRow(id: 'term-name', label: w.hostSettingsTermName, value: d.termName.isEmpty ? '—' : d.termName),
      Padding(
        padding: const EdgeInsets.only(bottom: 4),
        child: Text(w.hostSettingsTermNameFollows, key: const Key('host-term-name-follows'), style: _base(context).copyWith(color: t.muted)),
      ),
      const SizedBox(height: 8),
      Text(_toolNote ?? w.hostSettingsPostNote,
          key: const Key('host-post-note'), style: _base(context).copyWith(color: _toolNote == null ? t.muted : t.warn)),
    ]);
  }

  Widget _watch(BuildContext context, HostSettingsDraft d, bool short) {
    final host = _hostEditable;
    final t = RappTokens.of(context);
    final style = _base(context).copyWith(color: t.text);
    final words = context.uiAWords;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Head(words.hostSettingsWatch, 'WATCH'),
      const SizedBox(height: 4),
      // Each chip is 48 high for the finger: the rows need no gap of their own on a short tablet.
      Wrap(spacing: 8, runSpacing: short ? 0 : 8, children: [
        for (final w in d.watch)
          InputChip(
            key: Key('host-watch-$w'),
            chipAnimationStyle: chipMotion(context),
            label: Text(w, style: style),
            backgroundColor: t.bg,
            side: t.side(),
            onDeleted: host ? () => d.watch = [for (final x in d.watch) if (x != w) x] : null,
            isEnabled: host,
          ),
        ActionChip(
          key: const Key('host-watch-add'),
          chipAnimationStyle: chipMotion(context),
          label: Text(words.hostSettingsAddOne, style: style),
          backgroundColor: t.bg,
          side: t.side(),
          onPressed: host
              ? () async {
                  final v = (await _askText(context, words.hostSettingsWatch, '', hint: words.hostSettingsWatchHint))?.trim();
                  if (v != null && v.isNotEmpty && !d.watch.contains(v)) d.watch = [...d.watch, v];
                }
              : null,
        ),
      ]),
    ]);
  }

  /// Who the Host is: name and avatar, 它叫你, 入职, 版本 with 「＋ 升一版」; each edits the draft (spec §3.3).
  List<Widget> _identityRows(BuildContext context, HostSettingsDraft d, HostProfile? p) {
    final host = _hostEditable;
    final profiles = HostProfilesScope.maybeOf(context);
    final versions = d.versions;
    final n = versions.isNotEmpty ? versions.length : (d.since.isNotEmpty ? 1 : 0);
    final since = versions.isNotEmpty ? '${versions.last['since'] ?? ''}' : d.since;
    final w = context.uiAWords;
    return [
      _Head(w.hostSettingsIdentity, 'IDENTITY'),
      _ListRow(
        id: 'name',
        label: _link?.canPickAvatar ?? false ? w.hostSettingsNameAvatar : w.hostSettingsName,
        leading: HostAvatar(
            name: d.name.isEmpty ? (p?.name ?? 'Host') : d.name, id: _id, bytes: d.avatar ?? profiles?.avatarOf(_id), size: 28),
        value: d.name.isEmpty ? (p?.name ?? 'Host') : d.name,
        onTap: host ? () => _editIdentity(d) : null,
      ),
      _ListRow(id: 'call', label: w.hostSettingsCall, value: d.call.isEmpty ? w.hostSettingsCallUnset : d.call, onTap: host ? () => _editCall(d) : null),
      _ListRow(
        id: 'since',
        label: w.hostSettingsSince,
        value: d.since.isEmpty ? w.hostSettingsNotSet : d.since,
        onTap: host
            ? () async {
                final v = (await _askText(context, w.hostSettingsSinceTitle, d.since, hint: hostToday()))?.trim();
                if (v == null) return;
                if (RegExp(r'^\d{4}-\d{2}-\d{2}$').hasMatch(v)) {
                  d.since = v;
                } else if (mounted) {
                  sayBar(ScaffoldMessenger.maybeOf(this.context), w.hostSettingsDateFormat(hostToday()));
                }
              }
            : null,
      ),
      _ListRow(
        id: 'version',
        label: w.hostSettingsVersion,
        value: n == 0 ? '—' : w.hostSettingsVersionSince(n, since),
        lines: 2,
        trailing: TextButton(
          key: const Key('host-version-up'),
          onPressed: host && d.since.isNotEmpty ? () => _versionUp(d) : null,
          child: Text(w.hostSettingsVersionUp),
        ),
      ),
    ];
  }

  // 档案: who the Host is, and how much it worked
  Widget _identity(BuildContext context, HostSettingsDraft d, HostProfile? p) =>
      Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: _identityRows(context, d, p));

  Widget _workload(BuildContext context, HostProfile? p) {
    final profiles = HostProfilesScope.maybeOf(context);
    final t = RappTokens.of(context);
    final words = context.uiAWords;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Head(words.hostSettingsWorkload, 'WORKLOAD'),
      _ListRow(id: 'period-work', label: words.hostSettingsPeriodWork, value: hostHours(p?.period?.workMin)),
      _ListRow(
        id: 'period-fee',
        label: words.hostSettingsPeriodFee,
        value: switch (p?.period?.feeUsd) { final f? => '\$${hostMoney(f)}', _ => '—' },
      ),
      _ListRow(id: 'total-work', label: words.hostSettingsTotalWork, value: hostHours(p?.total?.workMin)),
      if (p == null)
        if (profiles?.problemOf(_id) case final w?)
          Padding(padding: const EdgeInsets.only(top: 8), child: Text(w, style: _base(context).copyWith(color: t.muted))),
    ]);
  }

  // ---- dialogs ----

  Future<void> _pickTool(HostSettingsDraft d) async {
    final tools = hostToolChoices(_got);
    final w = context.uiAWords;
    final picked = await showDialog<String>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => SimpleDialog(
        title: Text(w.hostSettingsTool),
        children: [
          if (tools.isEmpty) Padding(padding: const EdgeInsets.all(16), child: Text(w.hostSettingsNoTool)),
          for (final h in tools)
            SimpleDialogOption(
              key: Key('host-tool-${h.program}'),
              onPressed: () => Navigator.of(ctx).pop(h.program),
              child: Padding(padding: const EdgeInsets.symmetric(vertical: 8), child: Text(h.name)),
            ),
          if (hostOtherOk(_got))
            SimpleDialogOption(
              key: const Key('host-tool-other'),
              onPressed: () => Navigator.of(ctx).pop(''),
              child: Padding(padding: const EdgeInsets.symmetric(vertical: 8), child: Text(hostOtherTool)),
            ),
        ],
      ),
    );
    if (picked == null || !mounted) return;
    final to = picked.isNotEmpty ? picked : await askHostProgram(context);
    if (to == null || !mounted) return;
    if (!hostProgramOk(to)) return setState(() => _toolNote = hostProgramText);
    if (to == d.tool) return;
    final start = startFor(to, d.start);
    setState(() => _toolNote = start == null ? w.hostSettingsToolSelfWritten : null);
    if (start != null) d.start = start;
  }

  /// The name, or (where a picture can be picked) the avatar.
  Future<void> _editIdentity(HostSettingsDraft d) async {
    final link = _link;
    if (link == null) return;
    final w = context.uiAWords;
    if (link.canPickAvatar) {
      Widget option(BuildContext ctx, String what, String text) => SimpleDialogOption(
            key: Key('host-edit-$what'),
            onPressed: () => Navigator.of(ctx).pop(what),
            child: Padding(padding: const EdgeInsets.symmetric(vertical: 8), child: Text(text)),
          );
      final what = await showDialog<String>(
        context: context,
        animationStyle: popupMotion(context),
        builder: (ctx) => SimpleDialog(title: Text(w.hostSettingsNameAvatar), children: [option(ctx, 'name', w.hostSettingsRename), option(ctx, 'avatar', w.hostSettingsChangeAvatar)]),
      );
      if (what == null || !mounted) return;
      if (what == 'avatar') return _pickAvatar(link, d);
    }
    if (!mounted) return;
    final v = await _askText(context, w.hostSettingsName, d.name, maxLength: 40, oneLine: true);
    final n = oneLineName(v ?? '');
    if (n.isNotEmpty) d.name = n;
  }

  Future<void> _pickAvatar(HostSettingsLink link, HostSettingsDraft d) async {
    final w = context.uiAWords;
    String? why;
    try {
      final b = await link.pickAvatar();
      if (b == null || !mounted) return;
      if (b.length > 512 * 1024) {
        why = w.hostSettingsAvatarTooBig;
      } else {
        d.avatar = b;
      }
    } on PickedPartly catch (e) {
      why = e.why;
    } on FormatException catch (e) {
      why = e.message;
    } catch (e) {
      why = '$e';
    }
    if (why != null && mounted) {
      sayBar(ScaffoldMessenger.maybeOf(context), w.hostSettingsAvatarFailed(why));
    }
  }

  Future<void> _editCall(HostSettingsDraft d) async {
    final w = context.uiAWords;
    final a = await _askForm(context, w.hostSettingsCall, [_Field('host-call-field', d.call, hint: w.hostSettingsCallHint, maxLength: 20)],
        box: w.hostSettingsCallAll, boxValue: _callAllBox);
    if (a == null || !mounted) return;
    final v = a.values.first.trim();
    _callAllBox = a.box;
    d.call = v;
    _callTyped = v;
    // Telling every Host only when the call is new: else an unrelated 写入 would overwrite what the others have.
    _callAll = a.box && d.callChanged ? v : null;
  }

  Future<void> _versionUp(HostSettingsDraft d) async {
    final w = context.uiAWords;
    final note = await _askText(context, w.hostSettingsVersionNote, '', hint: w.hostSettingsVersionNoteHint);
    if (note == null) return;
    final today = hostToday();
    final v = [
      // No list yet: the first version is the first day's.
      if (d.versions.isEmpty) {'since': d.since, 'note': ''},
      ...d.versions,
      {'since': today, 'note': note.trim()},
    ];
    d.versions = v;
  }
}

TextStyle _base(BuildContext context) => Theme.of(context).textTheme.bodyLarge ?? const TextStyle(fontSize: 15);

TextStyle _mono(BuildContext context, double size, Color color) {
  final t = RappTokens.of(context);
  return TextStyle(fontFamily: t.mono, fontFamilyFallback: t.monoFallback, fontSize: size, color: color, height: 1.15);
}

TextStyle _tag(BuildContext context) => _mono(context, 12, RappTokens.of(context).muted).copyWith(letterSpacing: 1.4);

/// [UiAL10n.hostSettingsNoTool] outside a widget.
String get hostNoToolText => _w.hostSettingsNoTool;

/// 其他…: the program of an AI tool the user names, trimmed; null when cancelled.
Future<String?> askHostProgram(BuildContext context) async =>
    (await _askText(context, context.uiAWords.hostSettingsTool, '', hint: context.uiAWords.hostSettingsProgramHint))?.trim();

Future<String?> _askText(BuildContext context, String title, String initial,
    {String? hint, int? maxLength, int lines = 1, bool oneLine = false}) async {
  final a = await _askForm(context, title, [_Field('host-ask-field', initial, hint: hint, maxLength: maxLength, lines: lines, oneLine: oneLine)]);
  return a?.values.first;
}

/// One text field of [_FormDialog].
class _Field {
  const _Field(this.key, this.initial, {this.hint, this.maxLength, this.lines = 1, this.oneLine = false});
  final String key, initial;
  final String? hint;
  final int? maxLength;

  /// A name: what is typed or pasted stays on one line ([OneLineNameFormatter]).
  final bool oneLine;

  /// More than one: a text of several lines, Enter starts a new one.
  final int lines;
}

/// Asks for [fields] (and a box ticked or not, when [box] names one); null when cancelled.
Future<({List<String> values, bool box})?> _askForm(BuildContext context, String title, List<_Field> fields,
        {String? box, bool boxValue = false}) =>
    showDialog<({List<String> values, bool box})>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => _FormDialog(title: title, fields: fields, box: box, boxValue: boxValue),
    );

/// The dialog owns its controllers: they live until the dialog has gone, its closing animation included.
class _FormDialog extends StatefulWidget {
  const _FormDialog({required this.title, required this.fields, this.box, this.boxValue = false});
  final String title;
  final List<_Field> fields;
  final String? box;
  final bool boxValue;

  @override
  State<_FormDialog> createState() => _FormDialogState();
}

class _FormDialogState extends State<_FormDialog> {
  late final _controllers = [for (final f in widget.fields) TextEditingController(text: f.initial)];
  late bool _box = widget.boxValue;

  @override
  void dispose() {
    for (final c in _controllers) {
      c.dispose();
    }
    super.dispose();
  }

  void _done() => Navigator.of(context).pop((values: [for (final c in _controllers) c.text], box: _box));

  @override
  Widget build(BuildContext context) {
    final box = widget.box;
    return AlertDialog(
      title: Text(widget.title),
      content: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        for (final (i, f) in widget.fields.indexed) ...[
          if (i > 0) const SizedBox(height: 12),
          TextField(
            key: Key(f.key),
            controller: _controllers[i],
            autofocus: i == 0,
            maxLength: f.maxLength,
            inputFormatters: [if (f.oneLine) const OneLineNameFormatter()],
            minLines: f.lines > 1 ? f.lines : null,
            maxLines: f.lines > 1 ? f.lines * 2 : 1,
            keyboardType: f.lines > 1 ? TextInputType.multiline : null,
            decoration: InputDecoration(hintText: f.hint),
            onSubmitted: f.lines > 1 ? null : (_) => _done(),
          ),
        ],
        if (box != null)
          Row(children: [
            Checkbox(key: const Key('host-call-all'), value: _box, onChanged: (v) => setState(() => _box = v ?? false)),
            Flexible(child: Text(box)),
          ]),
      ]),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(context.commonWords.cancel)),
        TextButton(onPressed: _done, child: Text(context.uiAWords.hostSettingsOk)),
      ],
    );
  }
}

/// Asks nothing: a device whose components cannot be asked has no component part to write.
class _NoComponents extends ChangeNotifier implements ComponentsSource {
  @override
  String get deviceName => '';
  @override
  String? get deviceId => null;
  @override
  List<ComponentItem>? get items => null;
  @override
  bool get old => false;
  @override
  bool get offline => true;
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) =>
      Future.error(StateError(lookupUiAL10n(currentLanguage.locale).hostSettingsNoComponents));
}

// ---- pieces ----

class _TopBar extends StatelessWidget {
  const _TopBar({
    required this.tabs,
    required this.tab,
    required this.short,
    required this.onTab,
    required this.changes,
    required this.writing,
    required this.onBack,
    required this.onRevert,
    required this.onWrite,
  });
  final List<HostTab> tabs;
  final HostTab tab;
  final bool short;
  final ValueChanged<HostTab> onTab;
  final int changes;
  final bool writing;
  final VoidCallback onBack, onRevert, onWrite;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final dirty = changes > 0 && !writing;
    final w = context.uiAWords;
    // A phone: the tabs get a row of their own under the bar.
    final width = MediaQuery.sizeOf(context).width;
    final narrow = width < _narrowAt;
    // Five tabs: closer under the full width, so a pad held upright keeps them on the bar.
    final tabPad = narrow ? 10.0 : (width < hostWideAt ? 12.0 : 18.0);
    final tabBar = tabs.isEmpty
        ? null
        : Container(
              height: 44,
              decoration: BoxDecoration(borderRadius: BorderRadius.circular(t.r), border: t.frame()),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                for (final x in tabs)
                  Semantics(
                    button: true,
                    selected: x == tab,
                    child: InkWell(
                      key: Key('host-tab-${x.key}'),
                      borderRadius: BorderRadius.circular(t.r),
                      onTap: () => onTab(x),
                      child: Container(
                        alignment: Alignment.center,
                        padding: EdgeInsets.symmetric(horizontal: tabPad),
                        // Paper: the current tab is a solid black block with white words.
                        decoration: x != tab
                            ? null
                            : t.eink
                                ? BoxDecoration(color: t.pickFill, borderRadius: BorderRadius.circular(t.r))
                                : t.raiseBox(border: t.select),
                        child: Row(mainAxisSize: MainAxisSize.min, children: [
                          Text(x.label(w),
                              style: base.copyWith(
                                  color: x == tab ? t.pickInk : t.text, fontWeight: x == tab ? FontWeight.w600 : FontWeight.w400)),
                        ]),
                      ),
                    ),
                  ),
              ]),
            );
    final bar = SizedBox(
      height: short ? 56 : 64,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12),
        child: Row(children: [
          IconButton(key: const Key('host-back'), tooltip: w.hostSettingsBack, onPressed: onBack, icon: Icon(Icons.arrow_back, color: t.text)),
          const SizedBox(width: 4),
          Text('Host', style: base.copyWith(color: t.text, fontWeight: FontWeight.w600)),
          const SizedBox(width: 20),
          // Where they still do not fit (「改了 N 处」 beside them), they scroll.
          if (!narrow && tabBar != null) ...[
            Expanded(
              child: Align(
                alignment: Alignment.centerLeft,
                child: SingleChildScrollView(key: const Key('host-tabs-scroll'), scrollDirection: Axis.horizontal, child: tabBar),
              ),
            ),
            const SizedBox(width: 12),
          ] else
            const Spacer(),
          if (changes > 0) ...[
            alertText(context, w.hostSettingsChanges(changes), key: const Key('host-changes'), style: base),
            const SizedBox(width: 4),
            TextButton(key: const Key('host-revert'), onPressed: writing ? null : onRevert, child: Text(w.hostSettingsRevert)),
            const SizedBox(width: 8),
          ],
          FilledButton(
            key: const Key('host-write'),
            onPressed: dirty ? onWrite : null,
            style: FilledButton.styleFrom(
              minimumSize: const Size(96, 46),
              fixedSize: const Size(96, 46),
              backgroundColor: t.accent,
              foregroundColor: t.accentInk,
              // Paper: not a dark block with grey words (unreadable on e-ink) but the paper in a grey frame.
              disabledBackgroundColor: t.eink ? t.bg : t.line,
              disabledForegroundColor: t.muted,
              side: t.eink && !dirty ? t.side(t.muted) : null,
            ),
            child: Text(writing ? w.hostSettingsWriting : w.hostSettingsWrite),
          ),
        ]),
      ),
    );
    if (!narrow || tabBar == null) return bar;
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
      bar,
      Padding(
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 10),
        child: SingleChildScrollView(key: const Key('host-tabs-scroll'), scrollDirection: Axis.horizontal, child: tabBar),
      ),
    ]);
  }
}

/// Below this width (a phone) the top bar's tabs and the band's 14 days go on rows of their own.
const _narrowAt = 600.0;

class _NoHost extends StatelessWidget {
  const _NoHost({super.key, required this.onOnboard});
  final VoidCallback onOnboard;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Center(
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        Text(context.uiAWords.hostSettingsNone, style: _base(context).copyWith(color: t.text)),
        const SizedBox(height: 16),
        FilledButton(key: const Key('host-onboard'), onPressed: onOnboard, child: Text(context.uiAWords.hostSettingsOnboard)),
      ]),
    );
  }
}

/// What a 写入 (or 立即上岗 / 重新上岗) left that did not take effect, across the page under its bar (apply-now spec §3):
/// the reason, 「重试」 and 「退回上次」 as [problem] offers them; grey while one is under way.
class _ApplyBanner extends StatelessWidget {
  const _ApplyBanner({
    required this.problem,
    required this.busy,
    required this.onRetry,
    required this.onBack,
    this.keys = 'host-apply',
  });
  final HostApplyProblem problem;
  final bool busy;
  final VoidCallback onRetry, onBack;

  /// What its keys begin with: `-problem`, `-why`, `-retry`, `-back` follow.
  final String keys;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    return Container(
      key: Key('$keys-problem'),
      width: double.infinity,
      decoration: _warnBand(t),
      padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 8),
      child: Wrap(
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 12,
        runSpacing: 4,
        children: [
          alertText(context, problem.why, key: Key('$keys-why'), style: base.copyWith(fontWeight: FontWeight.w600)),
          if (problem.retry) TextButton(key: Key('$keys-retry'), onPressed: busy ? null : onRetry, child: Text(context.uiAWords.hostSettingsRetry)),
          if (problem.back) TextButton(key: Key('$keys-back'), onPressed: busy ? null : onBack, child: Text(context.uiAWords.hostSettingsBackToLast)),
        ],
      ),
    );
  }
}

/// A warning band's ground: a wash of orange over an orange rule; in Paper no wash (nothing see-through, no large
/// colour), a 3 px orange rule under the orange words.
BoxDecoration _warnBand(RappTokens t) => t.eink
    ? BoxDecoration(border: Border(bottom: BorderSide(color: t.warn, width: 3)))
    : BoxDecoration(
        color: t.warn.withValues(alpha: 0.12),
        border: Border(bottom: BorderSide(color: t.warn)),
      );

/// Why the Host component is degraded or in error, and how to fix it.
class _TroubleBanner extends StatelessWidget {
  const _TroubleBanner({required this.reason, this.fix});
  final String reason;
  final String? fix;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    return Container(
      key: const Key('host-status-problem'),
      width: double.infinity,
      decoration: _warnBand(t),
      padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          alertText(context, reason, key: const Key('host-status-why'), style: base.copyWith(fontWeight: FontWeight.w600)),
          if (fix case final f?)
            CommandFold(key: const Key('host-status-fix'), label: context.uiAWords.hostSettingsHowToFix, command: f, open: true, fontSize: (base.fontSize ?? 15) - 2),
        ],
      ),
    );
  }
}

/// 「立即上岗」 / 「重新上岗…」 beside the 在岗 chip, drawn like it with the accent border; grey without [onTap].
class _ActChip extends StatelessWidget {
  const _ActChip({super.key, required this.label, required this.onTap});
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final on = onTap != null;
    return Semantics(
      button: true,
      enabled: on,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(t.r),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(t.r), border: t.frame(on ? t.accent : t.line)),
          child: Text(label, maxLines: 1, style: _base(context).copyWith(color: on ? t.accent : t.muted)),
        ),
      ),
    );
  }
}

/// The height of [_StatusBar] on one line; under [_narrowAt] it takes two ([_statusBarNarrowHeight]).
const _statusBarHeight = 36.0, _statusBarNarrowHeight = 64.0;

/// The page's foot: the last and next round, 「立即上岗」 or 「重新上岗…」 (apply-now spec §4), and that the Host cannot
/// change this page.
class _StatusBar extends StatelessWidget {
  const _StatusBar(this.rounds, {required this.atWork, required this.onAct});
  final String rounds;

  /// The Host is at work: 「重新上岗…」 is offered, else 「立即上岗」 ([onAct] with whether it is 重新上岗; null: grey
  /// while something is under way).
  final bool atWork;
  final ValueChanged<bool>? onAct;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = _mono(context, _base(context).fontSize ?? 15, t.muted);
    final w = context.uiAWords;
    final act = _ActChip(
      key: Key(atWork ? 'host-restart' : 'host-onboard-now'),
      label: atWork ? w.hostSettingsRestart : w.hostSettingsOnboardNow,
      onTap: switch (onAct) { final f? => () => f(atWork), _ => null },
    );
    // A phone: the rounds get the first line to themselves, the rest goes under them (one line cut both short).
    if (MediaQuery.sizeOf(context).width < _narrowAt) {
      return SizedBox(
        height: _statusBarNarrowHeight,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(24, 6, 24, 6),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
            Text(rounds, key: const Key('host-rounds'), maxLines: 1, overflow: TextOverflow.ellipsis, style: style),
            Row(children: [
              Expanded(child: Text(w.hostSettingsReadOnly, key: const Key('host-readonly'), maxLines: 1, overflow: TextOverflow.ellipsis, style: style)),
              const SizedBox(width: 12),
              act,
            ]),
          ]),
        ),
      );
    }
    return SizedBox(
      height: _statusBarHeight,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 24),
        child: Row(children: [
          Expanded(child: Text(rounds, key: const Key('host-rounds'), maxLines: 1, overflow: TextOverflow.ellipsis, style: style)),
          const SizedBox(width: 12),
          act,
          const SizedBox(width: 12),
          Flexible(child: Text(w.hostSettingsReadOnly, key: const Key('host-readonly'), maxLines: 1, overflow: TextOverflow.ellipsis, style: style)),
        ]),
      ),
    );
  }
}

/// A section's head: its name and its English tag, something at the right.
/// One job (cron spec §7): when, what, who added it and how it last went, its switch; a command the Host added that
/// waits for its owner has 「批准」「不要」 under it.
class _CronRow extends StatelessWidget {
  const _CronRow(
      {required this.job,
      required this.onTap,
      required this.onSwitch,
      required this.answered,
      required this.onApprove,
      required this.onReject,
      this.edited = false});
  final CronJob job;
  final VoidCallback onTap, onApprove, onReject;
  final ValueChanged<bool> onSwitch;

  /// Approved or refused here already.
  final bool answered;

  /// Changed on the page and not written: what shows is not what 批准 would be for.
  final bool edited;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final waits = job.pending && !answered;
    final w = context.uiAWords;
    final color = job.enabled ? t.text : t.muted;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      InkWell(
        key: Key('cron-row-${job.id}'),
        onTap: onTap,
        borderRadius: BorderRadius.circular(t.r),
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 56),
          child: Row(children: [
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(job.when, maxLines: 1, overflow: TextOverflow.ellipsis, style: base.copyWith(color: color)),
                // A command waiting shows whole, as it will run.
                Text(job.what, maxLines: waits ? null : 1, overflow: waits ? null : TextOverflow.ellipsis, style: base.copyWith(color: color)),
                if (job.isCommand)
                  for (final l in job.runs)
                    Text(l, maxLines: waits ? null : 1, overflow: waits ? null : TextOverflow.ellipsis, style: base.copyWith(color: color)),
                Text(waits ? w.hostSettingsCronWaits(job.note) : job.note,
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: base.copyWith(color: waits ? t.warn : t.muted)),
              ]),
            ),
            Switch(key: Key('cron-switch-${job.id}'), value: job.enabled, onChanged: onSwitch),
          ]),
        ),
      ),
      if (waits) Text(cronScriptNote, style: base.copyWith(color: t.muted)),
      if (waits)
        Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: Row(mainAxisAlignment: MainAxisAlignment.end, children: [
            RappButton.secondary(key: Key('cron-reject-${job.id}'), label: w.hostSettingsCronReject, onPressed: onReject),
            const SizedBox(width: 8),
            if (edited || job.sig == null)
              alertText(context, cronWriteFirstText, key: Key('cron-write-first-${job.id}'), style: base)
            else
              RappButton.accent(key: Key('cron-approve-${job.id}'), label: w.hostSettingsCronApprove, onPressed: onApprove),
          ]),
        ),
    ]);
  }
}

/// The 模型 tab's matrix (SF-261213-03, plan A): the four tiers' boxes over four columns, 强 (each maker's default) on a
/// faint ground with 「默认」; a line for each maker, its icon and name first (icon over a small name where [wide] is
/// false); in each cell the models of that maker and tier, the deepest on top, each tapped on its own ([onModel]). An
/// empty cell has a faint 「＋」 ([onAdd]) where its maker has a model to add ([addable]: the table's makers, or the
/// makers of the Host's AI tool's own list); a maker the table does not know has no icon. A name too long for its cell
/// wraps, its last word kept with 「· depth」.
class _ModelMatrix extends StatelessWidget {
  const _ModelMatrix({super.key, required this.lines, required this.wide, this.onModel, this.onAdd, this.addable = const {}});
  final List<HostModelLine> lines;
  final bool wide;
  final void Function(HostModelRow)? onModel;
  final void Function(String, Tier)? onAdd;
  final Set<String> addable;

  /// The makers' column when not [wide]: the icon over the name.
  static const narrowVendorWidth = 76.0;
  static const _vendorIcon = 16.0, _vendorGap = 8.0, _vendorRight = 18.0, _rowMin = 48.0, _headHeight = 44.0;

  static String vendorName(HostModelLine l) => switch (l.known) { final v? => ModelTable.current?.vendorNames[v] ?? l.vendor, _ => l.vendor };

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    // No letter spacing, as on the cards' marks (and the mock): Material's 0.5 would wrap names that fit.
    final base = _base(context).copyWith(letterSpacing: 0);
    final small = base.copyWith(fontSize: (base.fontSize ?? 15) - 2, color: t.muted);
    final words = context.uiAWords;
    // Paper: no grey wash under 强 (the tier mark and 默认 say it).
    final Color? ground = t.eink ? null : t.muted.withValues(alpha: .06);
    // The makers' column: as wide as the widest icon and name, where they share a line.
    var vendorWidth = narrowVendorWidth;
    if (wide) {
      final scaler = MediaQuery.textScalerOf(context);
      vendorWidth = 0;
      for (final l in lines) {
        final p = TextPainter(text: TextSpan(text: vendorName(l), style: base), textDirection: TextDirection.ltr, textScaler: scaler, maxLines: 1)
          ..layout();
        final w = (l.known == null ? 0 : _vendorIcon + _vendorGap) + p.width + _vendorRight;
        p.dispose();
        if (w > vendorWidth) vendorWidth = w.ceilToDouble();
      }
    }
    Widget cell(Tier tier, Widget child, {Key? key}) => Expanded(
          child: Container(key: key, color: tier == Tier.strong ? ground : null, child: child),
        );
    // 默认 beside 强's box where the column has room for it whole, else under it (a phone's narrow columns); then every
    // box sits at the top, so the head's boxes stay on one line.
    final scaler = MediaQuery.textScalerOf(context);
    double measure(String s, TextStyle style, {bool high = false}) {
      final p = TextPainter(text: TextSpan(text: s, style: style), textDirection: TextDirection.ltr, textScaler: scaler, maxLines: 1)..layout();
      final v = high ? p.height : p.width;
      p.dispose();
      return v;
    }

    final boxWords = (Theme.of(context).textTheme.bodySmall ?? DefaultTextStyle.of(context).style)
        .copyWith(fontSize: modelMarkFontSize, fontWeight: FontWeight.w500, height: 1, letterSpacing: 0);
    final strongBox = measure(tierWord(Tier.strong), boxWords) + 2 * modelMarkPad;
    final head = SizedBox(
      height: _headHeight,
      child: LayoutBuilder(builder: (context, c) {
        final column = (c.maxWidth - vendorWidth) / Tier.values.length - 20;
        final under = column < strongBox + 8 + measure(words.hostSettingsModelsDefault, small);
        final top = math.max(0.0, (_headHeight - modelMarkHeight(context) - 2 - measure(words.hostSettingsModelsDefault, small, high: true)) / 2);
        return Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          SizedBox(width: vendorWidth),
          for (final tier in Tier.values)
            cell(
              tier,
              key: Key('models-head-${tier.name}'),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 10),
                child: under
                    ? Align(
                        alignment: Alignment.topLeft,
                        child: Padding(
                          padding: EdgeInsets.only(top: top),
                          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                            ModelTierBox(tier),
                            if (tier == Tier.strong) ...[
                              const SizedBox(height: 2),
                              Text(words.hostSettingsModelsDefault, key: const Key('models-default'), maxLines: 1, softWrap: false, style: small),
                            ],
                          ]),
                        ),
                      )
                    : Row(children: [
                        ModelTierBox(tier),
                        if (tier == Tier.strong) ...[
                          const SizedBox(width: 8),
                          Text(words.hostSettingsModelsDefault, key: const Key('models-default'), maxLines: 1, softWrap: false, style: small),
                        ],
                      ]),
              ),
            ),
        ]);
      }),
    );
    Widget vendor(HostModelLine l) {
      final known = l.known;
      final name = vendorName(l);
      final Widget inner;
      if (wide) {
        inner = Row(children: [
          if (known != null) ...[VendorMark(known, size: _vendorIcon), const SizedBox(width: _vendorGap)],
          Flexible(
            child: Text(name,
                key: Key('models-vendor-name-${l.vendor}'), maxLines: 1, softWrap: false, style: base.copyWith(color: known == null ? t.muted : t.text)),
          ),
        ]);
      } else {
        inner = Column(mainAxisAlignment: MainAxisAlignment.center, children: [
          if (known != null) ...[VendorMark(known, size: _vendorIcon), const SizedBox(height: 3)],
          Text(name,
              key: Key('models-vendor-name-${l.vendor}'),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: small.copyWith(fontSize: math.min(11.0, small.fontSize ?? 11))),
        ]);
      }
      return SizedBox(
        key: Key('models-vendor-${l.vendor}'),
        width: vendorWidth,
        child: Padding(padding: EdgeInsets.only(right: wide ? _vendorRight : 4), child: Align(alignment: wide ? Alignment.centerLeft : Alignment.center, child: inner)),
      );
    }

    Widget model(HostModelRow r) {
      final words = hostModelCellName(r);
      final cut = words.lastIndexOf(' ');
      // The last word and 「· depth」 do not part: no-break spaces, and no break after a hyphen in the word.
      final last = words.substring(cut + 1).replaceAll('-', '-\u{2060}');
      return InkWell(
        key: Key('models-row-${r.vendor}/${r.model}·${r.effort}'),
        onTap: onModel == null ? null : () => onModel!(r),
        borderRadius: BorderRadius.circular(t.r),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
          child: Text.rich(
            TextSpan(children: [
              if (cut > 0) TextSpan(text: words.substring(0, cut + 1)),
              TextSpan(text: last),
              TextSpan(text: '\u{a0}·\u{a0}${r.effort}', style: TextStyle(color: t.muted)),
            ]),
            semanticsLabel: hostModelCellText(r),
            style: base.copyWith(color: onModel == null ? t.muted : t.text),
          ),
        ),
      );
    }

    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      head,
      for (final l in lines)
        DecoratedBox(
          key: Key('models-line-${l.vendor}'),
          decoration: BoxDecoration(border: Border(top: t.side())),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: _rowMin),
            child: IntrinsicHeight(
              child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                vendor(l),
                for (final tier in Tier.values)
                  cell(
                    tier,
                    key: Key('models-cell-${l.vendor}-${tier.name}'),
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 4),
                      child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                        for (final r in l.cells[tier]!) model(r),
                        if (l.cells[tier]!.isEmpty && addable.contains(l.vendor) && onAdd != null)
                          Align(
                            alignment: Alignment.centerLeft,
                            child: InkWell(
                              key: Key('models-add-${l.vendor}-${tier.name}'),
                              onTap: () => onAdd!(l.vendor, tier),
                              borderRadius: BorderRadius.circular(t.r),
                              child: Padding(
                                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
                                child: Text('＋', semanticsLabel: words.hostSettingsModelsAddAt(vendorName(l), tierWord(tier)), style: base.copyWith(color: t.fade(t.muted, .55))),
                              ),
                            ),
                          ),
                      ]),
                    ),
                  ),
              ]),
            ),
          ),
        ),
    ]);
  }
}

/// What [_ModelPickDialog] gives back: a model·depth picked, a tier to move the tapped one to, or 删掉 it.
typedef _ModelAct = ({HostModelOption? pick, Tier? move, bool delete});

/// The model chooser of the 模型 tab: each maker under its icon, the rare depths under 「更多」, folded. 「加一个」 (no
/// [into]): every maker, each option with the tier box it goes into. An empty cell's 「＋」 ([into]): one maker, the pick
/// goes into that tier, those the table has in it first. A model tapped ([current], SF-261214-02): the same as 「＋」 for
/// its cell, it checked, then 「放到别的档」 (the four tiers) and 删掉.
class _ModelPickDialog extends StatefulWidget {
  const _ModelPickDialog({required this.choices, this.into, this.current});
  final List<HostModelGroup> choices;
  final Tier? into;
  final HostModelRow? current;

  @override
  State<_ModelPickDialog> createState() => _ModelPickDialogState();
}

class _ModelPickDialogState extends State<_ModelPickDialog> {
  final _open = <String>{};
  late final List<HostModelGroup> _groups;

  @override
  void initState() {
    super.initState();
    final c = widget.current;
    var groups = widget.choices;
    if (c != null) {
      final has = groups.any((g) => [...g.first, ...g.more].any((o) => o.isRow(c)));
      // The tapped model is one of the list: a row the list does not have (another tool's, written by hand) on top.
      if (!has) {
        final own = HostModelOption(
            vendor: c.vendor, model: c.model, effort: effortOfAbbr(c.effort) ?? Effort.high, name: hostModelCellName(c), tier: widget.into ?? Tier.strong);
        final at = groups.indexWhere((g) => g.vendor == c.vendor);
        groups = at < 0
            ? [(vendor: c.vendor, first: [own], more: const <HostModelOption>[]), ...groups]
            : [for (final (i, g) in groups.indexed) i == at ? (vendor: g.vendor, first: [own, ...g.first], more: g.more) : g];
      }
      // Under 「更多」: open.
      for (final g in groups) {
        if (g.more.any((o) => o.isRow(c))) _open.add(g.vendor);
      }
    }
    _groups = groups;
  }

  /// [os] with those the table has in [_ModelPickDialog.into] first, else as they are.
  List<HostModelOption> _first(List<HostModelOption> os) => switch (widget.into) {
        final i? => [...os.where((o) => o.tier == i), ...os.where((o) => o.tier != i)],
        _ => os,
      };

  void _done(_ModelAct a) => Navigator.of(context).pop(a);

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final table = ModelTable.current;
    final current = widget.current, into = widget.into;
    final w = context.uiAWords;
    String makerName(String v) => switch (vendorOf(v)) { final k? => table?.vendorNames[k] ?? v, _ => v };
    Widget option(HostModelOption o) {
      final on = current != null && o.isRow(current);
      return SimpleDialogOption(
        key: Key('models-add-option-${o.id}'),
        onPressed: () => _done((pick: o, move: null, delete: false)),
        child: Row(children: [
          Expanded(child: Text(o.label, style: on ? const TextStyle(fontWeight: FontWeight.w600) : null)),
          if (into == null) ...[const SizedBox(width: 12), ModelTierBox(o.tier)],
          if (on) ...[const SizedBox(width: 12), const Icon(Icons.check, key: Key('models-current'), size: 18)],
        ]),
      );
    }

    final title = switch ((current, into)) {
      (final c?, final i?) => w.hostSettingsModelsPickTitle(makerName(c.vendor), tierWord(i)),
      (null, final i?) => w.hostSettingsModelsAddTo(tierWord(i)),
      _ => w.hostSettingsModelsAdd,
    };
    return SimpleDialog(
      title: Text(title),
      // Above the page's foot (「重新上岗…」), so that its last line is never under it; the list scrolls.
      insetPadding: const EdgeInsets.fromLTRB(40, 24, 40, 24 + _statusBarHeight),
      children: [
        for (final g in _groups)
          if (g.first.isNotEmpty || g.more.isNotEmpty) ...[
            // A tapped model's maker is in the title.
            if (current == null)
              Padding(
                padding: const EdgeInsets.fromLTRB(24, 12, 24, 4),
                child: Row(children: [
                  if (vendorOf(g.vendor) case final v?) ...[VendorMark(v, size: 16), const SizedBox(width: 8)],
                  Text(makerName(g.vendor), style: TextStyle(color: t.muted)),
                ]),
              ),
            for (final o in _first(g.first)) option(o),
            if (g.more.isNotEmpty)
              if (_open.contains(g.vendor))
                for (final o in _first(g.more)) option(o)
              else
                SimpleDialogOption(
                  key: Key('models-add-more-${g.vendor}'),
                  onPressed: () => setState(() => _open.add(g.vendor)),
                  child: Text(w.hostSettingsMore, style: TextStyle(color: t.muted)),
                ),
          ],
        if (current != null) ...[
          const Divider(height: 16),
          // Second to the models: a model put in the wrong column.
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 4, 16, 4),
            child: Row(children: [
              Expanded(child: Text(w.hostSettingsModelsMove, style: TextStyle(color: t.muted))),
              for (final tier in Tier.values)
                InkWell(
                  key: Key('models-tier-${tier.name}'),
                  onTap: () => _done((pick: null, move: tier, delete: false)),
                  borderRadius: BorderRadius.circular(t.r),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 8),
                    child: Semantics(
                      selected: current.tier == tier.name,
                      label: w.hostSettingsTier(tierWord(tier)),
                      child: Opacity(opacity: current.tier == tier.name ? 1 : .55, child: ModelTierBox(tier)),
                    ),
                  ),
                ),
            ]),
          ),
          SimpleDialogOption(
            key: const Key('models-delete'),
            onPressed: () => _done((pick: null, move: null, delete: true)),
            child: Padding(padding: const EdgeInsets.symmetric(vertical: 6), child: Text(w.hostSettingsModelsDelete(hostModelCellText(current)))),
          ),
        ],
      ],
    );
  }
}

class _Head extends StatelessWidget {
  const _Head(this.name, this.en, {this.trailing});
  final String name, en;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return SizedBox(
      height: 44,
      child: Row(crossAxisAlignment: CrossAxisAlignment.center, children: [
        Text(name, style: _base(context).copyWith(color: t.text, fontWeight: FontWeight.w600)),
        const SizedBox(width: 10),
        Text(en, style: _tag(context)),
        const Spacer(),
        ?trailing,
      ]),
    );
  }
}

class _SwitchRow extends StatelessWidget {
  const _SwitchRow(this.id, this.name, this.desc, this.value, this.onChanged, {this.short = false});
  final bool short;
  final String id, name, desc;
  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    return SizedBox(
      height: short ? 48 : 52,
      child: Row(children: [
        Text(name, style: base.copyWith(color: onChanged == null ? t.muted : t.text)),
        const SizedBox(width: 12),
        Expanded(child: Text(desc, maxLines: 1, overflow: TextOverflow.ellipsis, style: base.copyWith(color: t.muted))),
        Semantics(label: name, child: Switch(key: Key('host-report-$id'), value: value, onChanged: onChanged)),
      ]),
    );
  }
}

class _ListRow extends StatelessWidget {
  const _ListRow({required this.id, required this.label, required this.value, this.onTap, this.leading, this.trailing, this.lines = 1});
  final String id, label, value;

  /// How many lines the value may take before it is cut (two fit the row's 56).
  final int lines;
  final VoidCallback? onTap;
  final Widget? leading, trailing;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    return InkWell(
      key: Key('host-row-$id'),
      onTap: onTap,
      borderRadius: BorderRadius.circular(t.r),
      child: SizedBox(
        height: 56,
        child: Row(children: [
          SizedBox(width: 120, child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: base.copyWith(color: t.muted))),
          if (leading != null) ...[leading!, const SizedBox(width: 10)],
          Expanded(
            child: Text(value,
                key: Key('host-row-$id-value'),
                maxLines: lines,
                overflow: TextOverflow.ellipsis,
                style: base.copyWith(color: onTap == null && trailing == null ? t.muted : t.text)),
          ),
          ?trailing,
          if (onTap != null) Icon(Icons.chevron_right, color: t.muted, size: 20),
        ]),
      ),
    );
  }
}

/// Who the Host is and how it does: the ring and avatar, name, chips, four numbers, the last 14 days (spec §3.1).
class _Band extends StatelessWidget {
  const _Band({
    required this.deviceId,
    required this.wide,
    required this.short,
    required this.profile,
    required this.avatar,
    required this.name,
    required this.call,
    required this.onDuty,
    required this.deviceName,
    this.asks,
    this.pm = false,
    this.gardener = false,
  });
  final String deviceId, name, call, deviceName;

  /// The Host's roles, as tags after 叫你 (host roles and maze spec §11).
  final bool pm, gardener;

  /// How many items of the ASK file wait for the owner; null: not known.
  final int? asks;
  final bool wide, short, onDuty;
  final HostProfile? profile;
  final Uint8List? avatar;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final p = profile;
    final shown = name.isNotEmpty ? name : (p?.name ?? 'Host');
    final up = p?.today.upPct;
    final ring = SizedBox.square(
      dimension: short ? 84 : 128,
      child: CustomPaint(
        key: const Key('host-ring'),
        painter: HostRingPainter(t, up == null ? 0 : (up / 100).clamp(0.0, 1.0).toDouble(), 'HOST ID $deviceId',
            // A line box as tall as the letters: the ring is laid out by it, so the tag sits outside the ticks.
            _tag(context).copyWith(fontSize: short ? 10 : 12, height: 1)),
        child: Center(child: HostAvatar(name: shown, id: deviceId, bytes: avatar, size: short ? 44 : 78)),
      ),
    );
    final v = p?.version;
    final nameText = Text(shown,
        key: const Key('host-name'), maxLines: 1, overflow: TextOverflow.ellipsis, style: base.copyWith(fontSize: 22, color: t.text, fontWeight: FontWeight.w600));
    Widget chip(String s, {Color? color}) => Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(t.r), border: t.frame()),
          child: Text(s, maxLines: 1, overflow: TextOverflow.ellipsis, style: base.copyWith(color: color ?? t.text)),
        );
    // A landscape band under 1000 (or a short one) has one line for the chips: the call gives way.
    final tight = wide && (short || MediaQuery.sizeOf(context).width < hostWideAt);
    final w = context.uiAWords;
    final onDutyChip = chip(onDuty ? w.hostSettingsOnDuty : w.hostSettingsOffDuty, color: onDuty ? t.on : t.muted);
    final callChip = chip(call.isEmpty ? w.hostSettingsCallChipOwner : w.hostSettingsCallChip(call));
    final tags = [
      if (pm) KeyedSubtree(key: const Key('host-tag-pm'), child: chip(w.hostTagPm)),
      if (gardener) KeyedSubtree(key: const Key('host-tag-gardener'), child: chip(w.hostTagGardener)),
    ];
    final who = Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisAlignment: MainAxisAlignment.center, children: [
      nameText,
      SizedBox(height: short ? 0 : 4),
      // Portrait has the height for a second line (a phone's width cuts it at one).
      Text(v == null ? deviceName : [w.hostSettingsVersionN(v.n), if (v.note?.trim() case final n? when n.isNotEmpty) n, deviceName].join(' · '),
          key: const Key('host-version-line'), maxLines: wide ? 1 : 2, overflow: TextOverflow.ellipsis, style: base.copyWith(color: t.muted)),
      SizedBox(height: short ? 2 : 8),
      if (tight)
        Row(children: [
          onDutyChip,
          const SizedBox(width: 8),
          Flexible(child: callChip),
          for (final g in tags) ...[const SizedBox(width: 8), Flexible(child: g)],
        ])
      else
        Wrap(spacing: 8, runSpacing: 4, children: [onDutyChip, callChip, ...tags]),
    ]);
    final fill = p?.today.fill;
    final narrow = !wide && MediaQuery.sizeOf(context).width < _narrowAt;
    // The numbers' size: a short band's, a phone's (four in its width), else the full one.
    final size = short ? 28.0 : (narrow ? 32.0 : 40.0);
    final vitals = [
      _Vital(w.hostSettingsSince, 'DAY', p?.day == null ? '—' : '${p!.day}', w.hostSettingsUnitDays, size: size),
      _Vital(w.hostSettingsVitalToday, 'WORK', p?.today.workMin == null ? '—' : (p!.today.workMin! / 60).toStringAsFixed(1), 'h', size: size),
      // A ratio, in 倍.
      _Vital(w.hostSettingsVitalFill, 'LOAD', fill == null ? '—' : fill.toStringAsFixed(1), w.hostSettingsUnitTimes, size: size),
      _Vital(w.hostSettingsVitalAsk, 'ASK', asks == null ? '—' : '$asks', w.hostSettingsUnitItems, size: size),
    ];
    final days = _Days(p?.recent ?? const []);
    if (wide) {
      // Under 1000 (and on a short tablet) the numbers and the days take less, so it stays one row.
      final vital = MediaQuery.sizeOf(context).width < 900 ? 80.0 : 92.0;
      return SizedBox(
        height: short ? 88 : 132,
        child: Padding(
          padding: EdgeInsets.symmetric(horizontal: tight ? 16 : 24, vertical: 2),
          child: Row(children: [
            ring,
            SizedBox(width: tight ? 12 : 16),
            Expanded(child: who),
            SizedBox(width: tight ? 12 : 16),
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              // Full width: the gap on top of each number's own width, so all four tags keep their room. A tight band: the
              // gap out of the number's width (its tag goes anyway), so the name and version keep theirs.
              for (final x in vitals)
                SizedBox(width: tight ? vital : 112 + _vitalGap, child: Padding(padding: const EdgeInsets.only(right: _vitalGap), child: x)),
            ]),
            SizedBox(width: tight ? 12 : 16),
            SizedBox(width: tight ? 176 : 200, child: days),
          ]),
        ),
      );
    }
    return Padding(
      padding: EdgeInsets.fromLTRB(narrow ? 16 : 24, 8, narrow ? 16 : 24, 12),
      child: Column(children: [
        SizedBox(
          height: 128,
          child: Row(children: [
            ring,
            const SizedBox(width: 16),
            Expanded(child: who),
            if (!narrow) ...[const SizedBox(width: 16), SizedBox(width: 200, child: days)],
          ]),
        ),
        const SizedBox(height: 8),
        // Labels on one line whatever a number does; a phone's four take a smaller gap and size, so they keep their size.
        Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          for (final (i, x) in vitals.indexed)
            Expanded(child: Padding(padding: EdgeInsets.only(right: i == vitals.length - 1 ? 0 : (narrow ? 8 : _vitalGap)), child: x)),
        ]),
        if (narrow) ...[const SizedBox(height: 8), days],
      ]),
    );
  }
}

/// The space between two of the band's numbers: their labels never touch.
const _vitalGap = 12.0;

class _Vital extends StatelessWidget {
  const _Vital(this.name, this.en, this.number, this.unit, {required this.size});
  final String name, en, number, unit;

  /// The number's font size.
  final double size;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final n = int.tryParse(number);
    final warn = en == 'ASK' && n != null && n > 0;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      // The English tag only when it fits whole: a narrow number drops it, the Chinese name stays.
      LayoutBuilder(builder: (context, c) {
        final nameStyle = base.copyWith(color: t.muted), tag = _tag(context);
        final scaler = MediaQuery.textScalerOf(context);
        double width(String s, TextStyle style) {
          final p = TextPainter(text: TextSpan(text: s, style: style), textDirection: TextDirection.ltr, textScaler: scaler, maxLines: 1)..layout();
          final w = p.width;
          p.dispose();
          return w;
        }

        final withTag = width(name, nameStyle) + 6 + width(en, tag) <= c.maxWidth;
        return Row(
            key: Key('host-vital-$en'),
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.baseline,
            textBaseline: TextBaseline.alphabetic,
            children: [
              Flexible(child: Text(name, maxLines: 1, softWrap: false, overflow: TextOverflow.clip, style: nameStyle)),
              if (withTag) ...[const SizedBox(width: 6), Text(en, maxLines: 1, softWrap: false, style: tag)],
            ]);
      }),
      // A long number shrinks rather than spill into its neighbour.
      FittedBox(
        fit: BoxFit.scaleDown,
        alignment: Alignment.centerLeft,
        child: Row(crossAxisAlignment: CrossAxisAlignment.baseline, textBaseline: TextBaseline.alphabetic, children: [
          Text(number, style: _mono(context, size, warn ? t.warn : (number == '—' ? t.muted : t.text))),
          const SizedBox(width: 4),
          Text(unit, style: base.copyWith(color: t.muted)),
        ]),
      ),
    ]);
  }
}

/// The last 14 days on duty: a bar each, oldest first, and the average.
class _Days extends StatelessWidget {
  const _Days(this.recent);
  final List<HostDay> recent;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final days = recent.take(14).toList().reversed.toList();
    final known = [for (final d in days) ?d.upPct];
    final avg = known.isEmpty ? null : known.fold<num>(0, (a, b) => a + b) / known.length;
    return Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      SizedBox(
        height: 48,
        child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          for (var i = 0; i < 14; i++)
            Expanded(
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 1.5),
                child: switch (i - (14 - days.length)) {
                  final k when k >= 0 && days[k].upPct != null => Container(
                      height: math.max(2, 48 * (days[k].upPct! / 100).clamp(0, 1).toDouble()),
                      color: t.fade(t.on, .8),
                    ),
                  _ => Container(height: 2, color: t.line),
                },
              ),
            ),
        ]),
      ),
      const SizedBox(height: 6),
      Text(context.uiAWords.hostSettingsDaysOnDuty(avg == null ? '—' : '${avg.round()}%'),
          maxLines: 1, overflow: TextOverflow.ellipsis, style: _base(context).copyWith(color: t.muted)),
    ]);
  }
}

/// One letter of the ring's tag: its box's centre, the angle it is turned by (its top faces out), its size.
typedef HostRingGlyph = ({Offset center, double angle, Size size});

/// The on-duty ring around the avatar: ticks only, today's share of them lit, and `HOST ID` with the device id along the upper
/// left (spec §3.1, §3.7: the maze's outer ring is its inner edge). The tag runs outside the ticks, its letters' outer edge
/// on the box's edge; the ticks take what is left inside it (SF-261213-13: the tag used to sit on the ring).
class HostRingPainter extends CustomPainter {
  HostRingPainter(this.t, this.lit, this.label, this.style);
  final RappTokens t;
  final double lit;
  final String label;
  final TextStyle style;

  static const ticks = 60;

  /// A tick's stroke; its round cap reaches half of it past each end.
  static const stroke = 2.0;

  /// Between the ticks' caps and the tag's letters.
  static const gap = 2.0;

  /// Painted words miss the app's bold text: Paper sets it here.
  TextStyle get _style => t.eink ? style.copyWith(fontWeight: FontWeight.w700) : style;

  List<TextPainter> _letters() =>
      [for (final ch in label.characters) TextPainter(text: TextSpan(text: ch, style: _style), textDirection: TextDirection.ltr)..layout()];

  /// Where the ticks run (from the centre, without their caps) and where each letter of the tag goes, in a box of [s].
  ({double inner, double outer, List<HostRingGlyph> glyphs}) geometry(Size s) {
    final letters = _letters();
    final o = s.center(Offset.zero);
    final r = s.shortestSide / 2;
    final h = letters.fold<double>(0, (a, p) => math.max(a, p.height));
    final outer = r - h - gap - stroke / 2;
    final inner = outer - r * .10;
    final tr = r - h / 2;
    final space = _style.letterSpacing ?? 0;
    final total = letters.fold<double>(0, (a, p) => a + p.width + space);
    var at = -3 * math.pi / 4 - total / tr / 2;
    final glyphs = <HostRingGlyph>[];
    for (final p in letters) {
      final w = p.width + space;
      final mid = at + w / tr / 2;
      glyphs.add((center: o + Offset(math.cos(mid), math.sin(mid)) * tr, angle: mid + math.pi / 2, size: p.size));
      at += w / tr;
    }
    for (final p in letters) {
      p.dispose();
    }
    return (inner: inner, outer: outer, glyphs: glyphs);
  }

  @override
  void paint(Canvas c, Size s) {
    final o = s.center(Offset.zero);
    final g = geometry(s);
    final on = (lit * ticks).round();
    // Paper: an unlit tick is also shorter, so lit and unlit part by shape as well as colour.
    final short = t.eink ? g.inner + (g.outer - g.inner) * .4 : g.outer;
    for (var i = 0; i < ticks; i++) {
      final a = -math.pi / 2 + 2 * math.pi * i / ticks;
      final d = Offset(math.cos(a), math.sin(a));
      c.drawLine(o + d * g.inner, o + d * (i < on ? g.outer : short), Paint()
        ..color = i < on ? t.on : t.line
        ..strokeWidth = stroke
        ..strokeCap = StrokeCap.round);
    }
    // The tag, letter by letter along an arc centred on the upper left.
    final letters = _letters();
    for (final (i, p) in letters.indexed) {
      final x = g.glyphs[i];
      c.save();
      c.translate(x.center.dx, x.center.dy);
      c.rotate(x.angle);
      p.paint(c, Offset(-p.width / 2, -p.height / 2));
      c.restore();
      p.dispose();
    }
  }

  @override
  bool shouldRepaint(covariant HostRingPainter o) => o.t != t || o.lit != lit || o.label != label || o.style != style;
}

/// The soul matrix's 4 groups on a radar: each axis is a group (top, right, bottom, left), its point the average level
/// (1–5) of the traits set in it. A group with none set sits in the middle (3), its point hollow and its edges dashed.
class SoulRadar extends StatelessWidget {
  const SoulRadar({super.key, required this.values, required this.names});
  final List<double?> values;
  final List<String> names;

  @override
  Widget build(BuildContext context) => CustomPaint(
        painter: SoulRadarPainter(RappTokens.of(context), values, names, _base(context).copyWith(color: RappTokens.of(context).muted)),
        child: const SizedBox.expand(),
      );
}

class SoulRadarPainter extends CustomPainter {
  SoulRadarPainter(this.t, this.values, this.names, this.style);
  final RappTokens t;
  final List<double?> values;
  final List<String> names;
  final TextStyle style;

  @override
  void paint(Canvas c, Size s) {
    final n = values.length;
    if (n < 3) return;
    // Painted words miss the app's bold text: Paper sets it here.
    final style = t.eink ? this.style.copyWith(fontWeight: FontWeight.w700) : this.style;
    final o = s.center(Offset.zero);
    final r = math.max(0.0, math.min(s.width, s.height) / 2 - (style.fontSize ?? 15) * 1.8);
    Offset dir(int i) => Offset(math.cos(-math.pi / 2 + 2 * math.pi * i / n), math.sin(-math.pi / 2 + 2 * math.pi * i / n));
    final grid = Paint()
      ..color = t.line
      ..style = PaintingStyle.stroke
      ..strokeWidth = t.stroke;
    for (var level = 1; level <= 5; level++) {
      c.drawPath(Path()..addPolygon([for (var i = 0; i < n; i++) o + dir(i) * (r * level / 5)], true), grid);
    }
    for (var i = 0; i < n; i++) {
      c.drawLine(o, o + dir(i) * r, grid);
    }
    final pts = [for (var i = 0; i < n; i++) o + dir(i) * (r * (values[i] ?? 3).clamp(1, 5) / 5)];
    // Paper: no see-through fill; the edges carry it.
    if (!t.eink) c.drawPath(Path()..addPolygon(pts, true), Paint()..color = t.on.withValues(alpha: t.on.a * .15));
    final edge = Paint()
      ..color = t.on
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    for (var i = 0; i < n; i++) {
      final j = (i + 1) % n;
      if (values[i] == null || values[j] == null) {
        _dashed(c, pts[i], pts[j], edge);
      } else {
        c.drawLine(pts[i], pts[j], edge);
      }
    }
    for (var i = 0; i < n; i++) {
      final set = values[i] != null;
      c.drawCircle(pts[i], 4, Paint()
        ..color = set ? t.on : t.fade(t.on, t.on.a * .6)
        ..style = set ? PaintingStyle.fill : PaintingStyle.stroke
        ..strokeWidth = t.eink ? 2 : 1.5);
      if (i < names.length) {
        final tp = TextPainter(text: TextSpan(text: names[i], style: style), textDirection: TextDirection.ltr)..layout();
        final at = o + dir(i) * (r + tp.height * .9);
        tp.paint(c, at - Offset(tp.width / 2, tp.height / 2));
      }
    }
  }

  static void _dashed(Canvas c, Offset a, Offset b, Paint p) {
    final len = (b - a).distance;
    if (len == 0) return;
    final step = (b - a) / len;
    for (var d = 0.0; d < len; d += 10) {
      c.drawLine(a + step * d, a + step * math.min(d + 6, len), p);
    }
  }

  @override
  bool shouldRepaint(covariant SoulRadarPainter o) =>
      o.t != t || !listEquals(o.values, values) || !listEquals(o.names, names) || o.style != style;
}
