// Devices tab of the side panel: 本机, each remote device's apps, add device.
import 'package:flutter/material.dart';

import '../hub_client.dart';
import '../l10n/words.dart';
import '../name_line.dart';
import '../pages/app_profile_page.dart';
import '../permissions.dart';
import '../shares.dart';
import '../state/service_switch.dart';
import '../term/term_id.dart';
import 'add_device_form.dart';
import 'card_lines.dart';
import 'controls.dart';
import 'host_badge.dart';
import 'device_apps.dart';
import 'inline_edit.dart';
import 'lamp.dart';
import 'overview_model.dart' show relayCutWord, revokedWord;
import 'lifecycle.dart';
import 'main_state.dart';
import 'password_prompt.dart';
import 'session_block.dart' show nestItems;
import 'session_model.dart';
import 'tab_chip.dart';
import 'term_apps.dart';
import 'term_restore_dialog.dart';
import 'term_status.dart';
import 'term_tree.dart' show termIndent;
import 'shares_section.dart';
import 'state_service_row.dart';
import 'terms_entry.dart';
import 'tokens.dart';
import 'workspace_store.dart' show AppRef;

TextStyle _mono(RappTokens t, {Color? color}) => TextStyle(
      fontFamily: t.mono,
      fontFamilyFallback: t.monoFallback,
      color: color ?? t.muted,
    );

class DevicesTab extends StatefulWidget {
  const DevicesTab(
      {super.key,
      required this.state,
      required this.local,
      this.localBadge = false,
      this.shares,
      this.serviceSwitch});
  final MainState state;

  /// The 本机 content, assembled by the caller.
  final Widget local;

  /// A new version is on its way in: a still, muted dot on 本机 (K27).
  final bool localBadge;

  /// Asked for each device's shared ports; null leaves the 端口 section out.
  final SharesApi? shares;

  /// Turns each device's 中心服务 on or off; null leaves the row out.
  final ServiceSwitchApi? serviceSwitch;

  @override
  State<DevicesTab> createState() => _DevicesTabState();
}

class _DevicesTabState extends State<DevicesTab> {
  final _requested = <String>{};

  /// The ＋ is open: the add form shows right under the top row.
  bool _adding = false;

  /// Per device: the shell button being opened, and the words of the last refused open.
  final _shellBusy = <String, String>{};
  final _shellErrors = <String, String>{};

  /// Per device: the words of the last refused rename.
  final _renameErrors = <String, String>{};

  MainState get state => widget.state;

  @override
  void initState() {
    super.initState();
    _adding = state.takeAddDeviceAsk();
    state.addListener(_onAsk);
    // After the first frame: probing notifies listeners, which must not
    // happen while the tree is being built.
    WidgetsBinding.instance.addPostFrameCallback((_) => state.refreshDevices());
  }

  /// 添加设备 on the 还没有设备 card while this tab is already up.
  void _onAsk() {
    if (state.addDeviceAsked && mounted) setState(() => _adding = state.takeAddDeviceAsk());
  }

  @override
  void dispose() {
    state.removeListener(_onAsk);
    super.dispose();
  }

  void _select(String? id) {
    state.selectDevice(id);
    if (id == null) return;
    final p = state.probes[id];
    if (p == null || p.lamp != Lamp.connecting) {
      state.readApps(id);
    } else {
      state.loadInstalled(id);
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final hosts = state.hub?.hosts ?? const [];
        final sel = state.deviceTab;
        final known = sel != null && hosts.any((h) => h.id == sel);
        // Hosts that arrived after the first probe pass get probed once.
        final fresh = [
          for (final h in hosts)
            if (!state.probes.containsKey(h.id) && _requested.add(h.id)) h.id,
        ];
        if (fresh.isNotEmpty) {
          WidgetsBinding.instance.addPostFrameCallback((_) {
            for (final id in fresh) {
              if (!state.probes.containsKey(id)) state.probe(id);
            }
          });
        }
        // Fixed, keyed slots: the add form's State (typed text, its error) must survive device switches.
        return ListView(
          padding: const EdgeInsets.all(10),
          children: [
            _topRow(context, hosts, known ? sel : null),
            if (_adding && state.hub != null)
              Padding(
                key: const ValueKey('add-slot'),
                padding: const EdgeInsets.only(top: 10),
                child: Container(
                  key: const Key('add-device-box'),
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(RappTokens.of(context).r),
                    border: RappTokens.of(context).frame(),
                  ),
                  child: AddDeviceForm(
                    hub: state.hub!,
                    enabled: state.hubUsable,
                    relaySet: state.relaySet,
                    onAdded: (id) {
                      setState(() => _adding = false);
                      state.selectDevice(id);
                      state.probe(id);
                    },
                  ),
                ),
              ),
            Column(
              key: const ValueKey('device-body'),
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const SizedBox(height: 10),
                if (!known) widget.local else ..._remote(context, sel),
                const SizedBox(height: 16),
              ],
            ),
          ],
        );
      },
    );
  }

  /// The device's name and its probe word, as the picker and its menu show it.
  String _label(String id) {
    final p = state.probes[id];
    final name = state.deviceName(id);
    final w = context.uiAWords;
    if (state.deviceRevoked(id)) return w.devicesTabNameState(name, revokedWord);
    if (state.relayCut.contains(id)) return w.devicesTabNameState(name, relayCutWord);
    return p == null ? name : w.devicesTabNameState(name, p.word);
  }

  /// 本机 first and on its own, then one picker for every other device (any number of them stays reachable, where
  /// a row of chips ran off the panel's side), then the ＋ that opens the add form right under this row.
  Widget _topRow(BuildContext context, List<HubHost> hosts, String? sel) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final label = sel == null ? (hosts.isEmpty ? w.devicesTabNoOthers : w.devicesTabOthers) : _label(sel);
    // Paper draws a picked box as a solid black block: what is in it goes white (the lamp keeps its shape).
    final block = t.eink && sel != null;
    final picker = RappDropdown<String>(
        key: const Key('device-picker'),
        expand: true,
        menuConstraints: (w) => BoxConstraints(minWidth: w, maxWidth: w),
        enabled: hosts.isNotEmpty,
        arrow: hosts.isNotEmpty,
        semanticLabel: w.devicesTabOthersSemantics(label),
        selected: sel != null,
        dim: sel == null,
        current: sel,
        label: Row(children: [
          if (sel != null) ...[
            block
                ? ColorFiltered(colorFilter: ColorFilter.mode(t.pickInk, BlendMode.srcIn), child: StatusLamp(_lamp(sel)))
                : StatusLamp(_lamp(sel)),
            const SizedBox(width: 8),
          ],
          Expanded(child: Text(label, key: const Key('device-picker-label'))),
          if (hosts.isNotEmpty) ...[
            const SizedBox(width: 6),
            Text(w.devicesTabCount(hosts.length), style: TextStyle(color: block ? t.pickInk : t.muted, fontWeight: FontWeight.normal)),
          ],
        ]),
        items: [
          for (final h in hosts)
            RappMenuItem<String>(
              key: Key('device-${h.id}'),
              value: h.id,
              label: _label(h.id),
              lead: StatusLamp(_lamp(h.id)),
            ),
        ],
        onSelected: _select,
      );
    return Row(children: [
      // The dot is hidden from screen readers; the name says it instead.
      Semantics(
        container: true,
        button: true,
        selected: sel == null,
        label: widget.localBadge ? w.devicesTabHereUpdate : w.devicesTabHere,
        excludeSemantics: true,
        onTap: () => _select(null),
        child: TabChip(
          key: const Key('device-local'),
          label: w.devicesTabHere,
          selected: sel == null,
          leading: widget.localBadge ? const _UpdateDot() : null,
          onTap: () => _select(null),
        ),
      ),
      const SizedBox(width: 6),
      Expanded(child: picker),
      if (state.hub != null) ...[
        const SizedBox(width: 6),
        _adding
            ? RappButton.secondary(
                key: const Key('add-device-toggle'),
                label: w.devicesTabHideAdd,
                semanticLabel: w.devicesTabHideAdd,
                icon: Icons.close,
                onPressed: () => setState(() => _adding = false),
              )
            : RappButton.primary(
                key: const Key('add-device-toggle'),
                label: w.devicesTabAdd,
                semanticLabel: w.devicesTabAdd,
                icon: Icons.add,
                onPressed: () => setState(() => _adding = true),
              ),
      ],
    ]);
  }

  Lamp _lamp(String id) => state.lampOf(id);

  SessionEntry? _session(String id, String app) {
    // Every listed session, whatever the scope: devices are not filtered (scope spec §3.2).
    for (final e in state.listed) {
      if (e.key == '$id/$app' && e.standby == null) return e;
    }
    return null;
  }

  List<Widget> _remote(BuildContext context, String id) {
    final t = RappTokens.of(context);
    final p = state.probes[id];
    final apps = p?.apps;
    final name = state.deviceName(id);
    // Folded on 全景 (SF-261212-11): nothing is read of it here either; 「重连」 opens it.
    if (state.deviceFolded(id)) {
      return [
        Wrap(crossAxisAlignment: WrapCrossAlignment.center, spacing: 10, runSpacing: 4, children: [
          Text(name, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
          Text(id, style: _mono(t)),
        ]),
        const SizedBox(height: 6),
        Text(MainState.foldedWords,
            key: Key('folded-words-$id'), style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
        const SizedBox(height: 8),
        Align(
          alignment: Alignment.centerLeft,
          child: RappButton.secondary(
              key: Key('folded-reconnect-$id'),
              label: context.uiAWords.devicesTabReconnect,
              onPressed: state.hubUsable ? () => state.reconnectDevice(id) : null),
        ),
      ];
    }
    final graphical = apps?.capabilities?['graphical'] != false;
    final applications = graphical && apps?.capabilities?['applications'] != false;
    final missing = graphical ? missingPermissions(apps?.permissions) : <Permission>[];
    final forced = state.forcedRelay(id);
    final pathWord = routeWord(state.pathOf(id), forced: forced);
    final terms = state.hub?.termLists[id];
    final groups = state.appGroupsOf(id);
    // A Mac's installed apps, read once when its page first shows; picking the device again reads them again.
    if (state.listsInstalled(id) && !state.installedApps.containsKey(id)) {
      WidgetsBinding.instance.addPostFrameCallback((_) => state.loadInstalled(id, again: false));
    }
    final desktop = (apps?.apps ?? const <HubApp>[]).where((a) => a.app == 'desktop:').firstOrNull;
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    return [
      Wrap(
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 10,
        runSpacing: 4,
        children: [
          Text(name, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
          Text(id, style: _mono(t)),
          // Revoked on the relay: said in words, as the other states are.
          if (state.deviceRevoked(id))
            Text(revokedWord, key: Key('device-revoked-$id'), style: TextStyle(color: t.muted))
          else if (p != null)
            Row(mainAxisSize: MainAxisSize.min, children: [
              StatusLamp(state.relayCut.contains(id) ? Lamp.disconnected : p.lamp),
              const SizedBox(width: 6),
              Text(state.relayCut.contains(id) ? relayCutWord : p.word, style: TextStyle(color: t.muted)),
            ]),
          // 网络弱: a session of it through the relay is slow on the relay-to-host part.
          if (pathWord.isNotEmpty)
            Text(state.peerWeak(id) ? context.uiAWords.devicesTabPathWeak(pathWord) : pathWord, style: TextStyle(color: t.muted)),
          // Only with a relay set: without one there is nothing to force onto.
          if (state.relaySet)
            RappButton.secondary(
              key: const Key('route-toggle'),
              label: forced ? context.uiAWords.devicesTabRouteAuto : context.uiAWords.devicesTabForceRelay,
              onPressed: state.hubUsable ? () => state.setRoute(id, !forced) : null,
            ),
          // Keyed per device: an armed confirm never carries over to another device.
          KeyedSubtree(
            key: ValueKey('remove:$id'),
            child: ConfirmButton(
              key: const Key('remove-device'),
              label: context.uiAWords.devicesTabRemove,
              onConfirmed: state.hubUsable ? () => state.removeDevice(id) : null,
            ),
          ),
        ],
      ),
      if (p?.error != null)
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Text(disconnectWord(p!.error), style: TextStyle(color: t.accent)),
        ),
      if (needsPassword(p?.error))
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Align(
            alignment: Alignment.centerLeft,
            child: RappButton.secondary(
              key: const Key('enter-password'),
              label: context.uiAWords.devicesTabEnterPassword,
              onPressed: state.hubUsable
                  ? () => askDevicePassword(context, device: name, login: (pw) => state.loginDevice(id, pw))
                  : null,
            ),
          ),
        ),
      if (missing.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Text(remoteHint(name, missing), style: TextStyle(color: t.accent)),
        ),
      if (hostPermissionError(apps?.permissions) case final permErr?)
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Text(permErr, style: TextStyle(color: t.accent)),
        ),
      if (apps?.prelogin == true)
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Text(preloginCardText, style: TextStyle(color: t.muted)),
        ),
      const SizedBox(height: 8),
      if (apps != null && apps.apps.isEmpty && !groups.any((g) => g.idle.isNotEmpty))
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Text(
              apps.capabilities?['graphical'] == false
                  ? context.uiAWords.devicesTabNoAppScreens
                  : context.uiAWords.devicesTabNoWindows,
              style: TextStyle(color: t.muted)),
        ),
      // 终端 first, 桌面 second (user, 2026-11-30), the rest in their order.
      ..._termsEntry(context, id, terms, apps?.apps ?? const [], graphical: applications),
      // 桌面 under its title, and one level in under it the apps ranked as in 打开应用 (plan
      // 2026-12-04-rapp-pick-apps): ★ 常用 → 经常打开 → 正在运行 → 最近打开过 → 其他应用. All of them open streamed.
      if (groups.any((g) => g.kind == AppGroupKind.desk))
        Padding(
          key: const Key('apps-group-desk'),
          padding: const EdgeInsets.fromLTRB(2, 6, 2, 4),
          child: Text(groupDesk, style: small?.copyWith(letterSpacing: t.labelSpacing * t.textSize)),
        ),
      if (desktop != null) _appRow(context, id, desktop),
      for (final g in groups)
        if (g.ranked) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(2 + subGroupIndent, 6, 2, 4),
            child: Text(g.title, style: small?.copyWith(letterSpacing: t.labelSpacing * t.textSize)),
          ),
          for (final a in g.apps)
            Padding(
              padding: const EdgeInsets.only(left: subGroupIndent),
              child: _appRow(context, id, a, running: g.running(a)),
            ),
        ],
      if (widget.shares != null) SharesSection(key: ValueKey('shares-$id'), api: widget.shares!, to: id),
      if (widget.serviceSwitch != null)
        StateServiceRow(
            key: ValueKey('state-service-$id'),
            api: widget.serviceSwitch!,
            to: id,
            nameOf: state.deviceName,
            localId: state.localLoadId),
    ];
  }

  Widget _appRow(BuildContext context, String id, HubApp a, {bool running = true}) => Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: _AppRow(
          id: id,
          app: a.app,
          name: a.name,
          running: running,
          session: _session(id, a.app),
          enabled: state.hubUsable,
          favorite: state.isFavorite(id, a.app),
          onFavorite: () => state.toggleFavorite(id, a.app, a.name),
          onProfile: () => openAppProfilePage(context, state.profiles, appId: a.app, appName: a.name),
          onOpen: () => state.openOrSwitch(id, a.app, a.name),
        ),
      );

  /// The 终端 row and, below it and always expanded, its sessions, terminal apps and 打开方式.
  List<Widget> _termsEntry(BuildContext context, String id, TermList? list, List<HubApp> apps, {required bool graphical}) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    if (list != null && !list.off && list.error != null) {
      return [Padding(padding: const EdgeInsets.only(bottom: 6), child: Text(w.devicesTabTermsError('${list.error}'), style: TextStyle(color: t.accent)))];
    }
    if (!showsTermsEntry(list)) return const [];
    final launchers = list!.own?.launchers ?? const <String>[];
    final termsRef = AppRef(id, termsEntry, termsEntryName);
    final mode = graphical ? state.prefs.termOpenFor(id) : 'text';
    final shells = list.hosts.where((h) => h.host == null).firstOrNull?.shells;
    // (key, label, path); an old device lists none and gets one 默认 shell that sends no shell.
    final shellButtons = shells == null
        ? [('default', w.devicesTabDefaultShell, null as String?)]
        : [
            for (final x in [...shells.where((x) => x.isDefault), ...shells.where((x) => !x.isDefault)])
              (x.name, x.name, x.path as String?),
          ];
    return [
      Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: _AppRow(
          id: id,
          app: termsEntry,
          name: termsEntryLabel(context.uiMWords),
          session: null,
          enabled: state.hubUsable,
          favorite: state.isFavorite(id, termsEntry),
          onFavorite: () => state.toggleFavorite(id, termsEntry, termsEntryName),
          // As the overview's 终端 card: 新建 (or 打开 in pixels), 恢复 the list when only saved ones are left; a running
          // terminal opens from its own row below.
          verb: state.favoriteVerb(termsRef),
          onOpen: () => state.favoriteAction(termsRef) == FavoriteAction.restore
              ? showTermRestore(context, state, id)
              : state.openFavorite(termsRef),
        ),
      ),
      Padding(
        padding: const EdgeInsets.only(left: 16, bottom: 6),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (list.terms.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                child: Text(w.devicesTabNoTerms, style: TextStyle(color: t.muted)),
              ),
            for (final (item: r, :depth, :by) in nestItems(state, list.terms, device: (_) => id, term: (r) => r.id))
              Padding(
                // A row that moves takes a rename in progress with it.
                key: ValueKey(r.id),
                padding: EdgeInsets.only(left: termIndent * depth, bottom: 6),
                child: _TermRow(
                  row: r,
                  deviceId: id,
                  by: by,
                  session: _session(id, r.id),
                  enabled: state.hubUsable && state.embeds,
                  onOpen: () => state.openOrSwitch(id, r.id, termDisplayName(r.shown, r.host)),
                  onRename: shells == null ? null : (v) => _rename(id, r, v),
                ),
              ),
            if (state.savedTerms(id).isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 6,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(w.devicesTabSavedTerms(state.savedTerms(id).length), key: const Key('saved-terms-label'), style: TextStyle(color: t.text)),
                    RappButton.secondary(
                      key: const Key('saved-terms-restore'),
                      label: w.devicesTabRestore,
                      onPressed: state.hubUsable ? () => showTermRestore(context, state, id) : null,
                    ),
                  ],
                ),
              ),
            if (_renameErrors[id] != null)
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: Text(_renameErrors[id]!, key: const Key('rename-error'), style: TextStyle(color: t.accent)),
              ),
            for (final a in graphical ? terminalAppsOf(apps) : const <HubApp>[])
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: _PixelsRow(
                  app: a,
                  session: _session(id, a.app),
                  enabled: state.hubUsable,
                  onOpen: () => state.openOrSwitch(id, a.app, a.name),
                ),
              ),
            if (launchers.isNotEmpty) ...[
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 6,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(w.devicesTabOpenNew, style: TextStyle(color: t.text)),
                    for (final (key, label, path) in shellButtons)
                      RappButton.secondary(
                        key: Key('new-shell-$key'),
                        label: label,
                        onPressed: state.hubUsable && !_shellBusy.containsKey(id) ? () => _openShell(id, key, path) : null,
                      ),
                  ],
                ),
              ),
              if (_shellErrors[id] != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: 6),
                  child: Text(_shellErrors[id]!, key: const Key('new-shell-error'), style: TextStyle(color: t.accent)),
                ),
              termAppsOf(state, id),
            ],
            Row(
              children: [
                Text(w.devicesTabOpenAs, style: TextStyle(color: t.text)),
                const SizedBox(width: 12),
                RappChoice(
                    key: const Key('term-open-text'),
                    label: w.devicesTabText,
                    selected: mode == 'text',
                    onTap: () => state.setTermOpen(id, 'text')),
                if (graphical) ...[
                  const SizedBox(width: 12),
                  RappChoice(
                      key: const Key('term-open-pixels'),
                      label: w.devicesTabPixels,
                      selected: mode == 'pixels',
                      onTap: () => state.setTermOpen(id, 'pixels')),
                ],
              ],
            ),
          ],
        ),
      ),
    ];
  }

  /// Renames [r] on [id]; an unchanged name sends nothing, a refusal shows under the list.
  Future<void> _rename(String id, TermRow r, String name) async {
    if (name.trim() == r.shown) {
      if (_renameErrors.containsKey(id)) setState(() => _renameErrors.remove(id));
      return;
    }
    setState(() => _renameErrors.remove(id));
    try {
      await state.renameTerm(id, r.id, name);
    } catch (e) {
      final words = e is HubException ? e.message : e is FormatException ? e.message : '$e';
      if (mounted) setState(() => _renameErrors[id] = words);
    }
  }

  /// Opens [path] (null: the device's default) on [id]; the button stays busy until the answer.
  Future<void> _openShell(String id, String key, String? path) async {
    setState(() {
      _shellBusy[id] = key;
      _shellErrors.remove(id);
    });
    try {
      await state.waits.run(context.uiAWords.devicesTabOpening, () => state.openText(id, shell: path, from: state.newTermSource(id)),
          detail: state.deviceName(id), words: MainState.newTermWords, asks: MainState.consentError);
    } catch (e) {
      if (mounted) setState(() => _shellErrors[id] = e is HubException ? e.message : '$e');
    } finally {
      if (mounted) setState(() => _shellBusy.remove(id));
    }
  }

}

/// 8 px, `--muted`, never moves: an update waits at the edge (design language §0 check 2).
class _UpdateDot extends StatelessWidget {
  const _UpdateDot();

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
        child: Container(
          key: const Key('update-dot'),
          width: 8,
          height: 8,
          decoration: BoxDecoration(color: RappTokens.of(context).muted, shape: BoxShape.circle),
        ),
      );
}

class _AppRow extends StatelessWidget {
  const _AppRow({
    required this.id,
    required this.app,
    required this.name,
    required this.session,
    required this.enabled,
    required this.favorite,
    required this.onFavorite,
    this.onProfile,
    required this.onOpen,
    this.running = true,
    this.verb,
  });
  final String id, app, name;

  /// The open button's word in place of the session's ([openVerb]): the 终端 entry's 新建 / 恢复 / 打开.
  final String? verb;

  /// False: an app opened before that is not running now; 打开 starts it.
  final bool running;
  final SessionEntry? session;
  final bool enabled;
  final bool favorite;
  final VoidCallback onFavorite;

  /// Null leaves the ⋯ out (the 终端 entry has no app 配置).
  final VoidCallback? onProfile;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final lamp = session?.lamp ?? Lamp.notOpened;
    final word = lampWord(lamp);
    final connecting = lamp == Lamp.connecting;
    final verb = this.verb ?? openVerb(session?.lamp, takenOver: session?.takenOver ?? false);
    final w = context.uiAWords;
    final favLabel = favorite ? w.devicesTabUnfavorite : w.devicesTabFavorite;
    final backdrop = rowBackdrop(lamp, t);
    final dashed = lamp == Lamp.notOpened;
    final border = rowBorder(lamp, t);
    final radius = BorderRadius.circular(t.r);
    return SizedBox(
      key: Key('app-$app'),
      height: 68,
      child: CustomPaint(
        foregroundPainter: dashed ? DashedOutline(t.line, t.r, width: t.stroke) : null,
        child: Container(
          decoration: dashed
              ? t.panelBox(border: Colors.transparent)
              : t.panelBox(border: border),
          child: ClipRRect(
            borderRadius: radius,
            child: Stack(
              children: [
                if (backdrop != null) Positioned.fill(child: DecoratedBox(decoration: backdrop)),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  child: Row(
                    children: [
                      StatusLamp(lamp),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              name,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(color: t.text, fontWeight: FontWeight.w600),
                            ),
                            // Never the app's id: the user goes by names (plan 2026-12-04-rapp-pick-apps).
                            if (!running) Text(notRunningWord, maxLines: 1, style: TextStyle(color: t.muted)),
                          ],
                        ),
                      ),
                      const SizedBox(width: 8),
                      if (onProfile != null) ...[
                        IconButton(
                          key: Key('profile-$app'),
                          icon: Icon(Icons.more_horiz, size: 20, color: t.text),
                          tooltip: w.devicesTabAppProfile,
                          constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
                          onPressed: onProfile,
                        ),
                        const SizedBox(width: 6),
                      ],
                      RappButton.secondary(
                        key: Key('fav-$app'),
                        label: favLabel,
                        semanticLabel: '$favLabel $name',
                        onPressed: onFavorite,
                      ),
                      const SizedBox(width: 6),
                      RappButton.secondary(
                        key: Key('open-$app'),
                        label: verb,
                        semanticLabel: w.devicesTabOpenSemantics(verb, name, word),
                        onPressed: (enabled && !connecting) ? onOpen : null,
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _TermRow extends StatelessWidget {
  const _TermRow({
    required this.row,
    required this.deviceId,
    this.by,
    required this.session,
    required this.enabled,
    required this.onOpen,
    this.onRename,
  });
  final TermRow row;

  /// The device it is on.
  final String deviceId;

  /// Who opened it, in words; null when a person did, or it is under the one that did.
  final String? by;
  final SessionEntry? session;
  final bool enabled;
  final VoidCallback onOpen;

  /// Null on a device too old to rename: the name is then plain text.
  final ValueChanged<String>? onRename;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final name = termDisplayName(row.shown, row.host);
    final status = termStatus(row, now);
    final verb = openVerb(session?.lamp, takenOver: session?.takenOver ?? false);
    return Container(
      key: Key('term-${row.id}'),
      constraints: const BoxConstraints(minHeight: 68),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: t.panelBox(border: t.line),
      child: Row(
        children: [
          StatusLamp(termLamp(row, now)),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(children: [
                  Flexible(
                    child: onRename == null
                        ? Text(name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(color: t.text, fontWeight: FontWeight.w600))
                        : InlineEdit(
                            key: Key('term-name-${row.id}'),
                            text: row.shown,
                            semanticLabel: context.uiAWords.devicesTabRenameSemantics(name),
                            style: TextStyle(color: t.text, fontWeight: FontWeight.w600),
                            inputFormatters: const [OneLineNameFormatter()],
                            onCommit: onRename!,
                          ),
                  ),
                  if (row.hostAgent) ...[const SizedBox(width: 6), HostBadge(deviceId: deviceId)],
                ]),
                CardSecondLine(
                  cardLines(
                    title: name,
                    kind: CardKind.cli,
                    program: row.fg ?? row.ps?.app,
                    status: row.ps != null && !row.dead ? programPart(row.ps!) : CardPart(status),
                    message: programMessage(row.ps),
                  ),
                  style: TextStyle(color: t.muted),
                ),
                Text(row.command, maxLines: 1, overflow: TextOverflow.ellipsis, style: _mono(t)),
                if (by case final words?)
                  Text(words, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.muted)),
              ],
            ),
          ),
          const SizedBox(width: 8),
          RappButton.secondary(
            key: Key('open-${row.id}'),
            label: verb,
            semanticLabel: context.uiAWords.devicesTabOpenSemantics(verb, name, status),
            onPressed: enabled ? onOpen : null,
          ),
        ],
      ),
    );
  }
}

/// A terminal app inside 终端: its windows are seen as pictures only.
class _PixelsRow extends StatelessWidget {
  const _PixelsRow({required this.app, required this.session, required this.enabled, required this.onOpen});
  final HubApp app;
  final SessionEntry? session;
  final bool enabled;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final lamp = session?.lamp ?? Lamp.notOpened;
    return Container(
      key: Key('term-app-${app.app}'),
      constraints: const BoxConstraints(minHeight: 68),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: t.panelBox(border: t.line),
      child: Row(
        children: [
          StatusLamp(lamp),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(app.name,
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
                Text(context.uiAWords.devicesTabPixelsOnly, style: TextStyle(color: t.muted)),
              ],
            ),
          ),
          const SizedBox(width: 8),
          RappButton.secondary(
            key: Key('pixels-${app.app}'),
            label: context.uiAWords.devicesTabPixels,
            semanticLabel: context.uiAWords.devicesTabPixelsSemantics(app.name, lampWord(lamp)),
            onPressed: enabled && lamp != Lamp.connecting ? onOpen : null,
          ),
        ],
      ),
    );
  }
}
