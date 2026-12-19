// Service components (components spec 2026-12-01 §5, §8): one item of a device's list, as both this machine's service
// and the hub hand it over, and the words the screens use for its status.
import 'l10n/language.dart';
import 'l10n/service/service_l10n.dart';
import 'l10n/service/service_words.dart';
import 'l10n/root/root_l10n.dart';
import 'l10n/root/root_now.dart';

/// One component of a device: `{id, name, desc, on, default, status, reason?, reason_codes?, fix?, fix_codes?, supported,
/// config_version, rev, config?}`. Its words come out in the app's language when it knows them (i18n spec §2.3): the
/// name and sentence by its id, the reason and fix by their codes; else as the service said them.
class ComponentItem {
  const ComponentItem({
    required this.id,
    required String name,
    String desc = '',
    this.on = false,
    this.isDefault = false,
    this.status = 'off',
    String? reason,
    String? fix,
    this.nameCode,
    this.descCode,
    this.reasonCodes,
    this.fixCodes,
    this.supported = true,
    this.configVersion = 0,
    this.rev = 0,
    this.config,
  }) : // The words as the service said them; the getters say them in the app's language (named parameters cannot be
       // private, so these cannot be initializing formals).
       // ignore: prefer_initializing_formals
       _name = name,
       // ignore: prefer_initializing_formals
       _desc = desc,
       // ignore: prefer_initializing_formals
       _reason = reason,
       // ignore: prefer_initializing_formals
       _fix = fix;

  final String id;
  final String _name, _desc;
  final String? _reason, _fix;

  /// `name_code` / `desc_code` as sent: they say exactly the service's name and sentence; null from an older service.
  final String? nameCode, descCode;

  /// `reason_codes` / `fix_codes` as sent (`[{code, args}]`); null when there are none.
  final Object? reasonCodes, fixCodes;

  static ServiceL10n get _words => lookupServiceL10n(currentLanguage.locale);

  /// Shown: 「系统资源」.
  String get name => serviceWord(_words, nameCode, const {}) ?? _name;

  /// One sentence, beside its switch; empty when the service gave none.
  String get desc => _desc.isEmpty ? _desc : serviceWord(_words, descCode, const {}) ?? _desc;

  final bool on;

  /// Whether it is on when nobody switched it (`default`).
  final bool isDefault;

  /// `off`, `starting`, `running`, `degraded`, `error` or `unsupported`.
  final String status;

  /// Why it is `degraded` or in `error`; null when it says nothing.
  String? get reason => _reason == null ? null : serviceWordsNow(reasonCodes) ?? _reason;

  /// What to do about it, for 「怎么改 ▾」; null when there is nothing to say.
  String? get fix => _fix == null ? null : serviceWordsNow(fixCodes) ?? _fix;
  final bool supported;

  /// Above 0: it has settings of its own (「设置 ›」).
  final int configVersion;

  /// The settings' revision, sent back with a new `config` (a stale one is refused).
  final int rev;
  final Map<String, dynamic>? config;

  bool get hasSettings => configVersion > 0;

  /// This device cannot run it: the switch is greyed.
  bool get unsupported => !supported || status == 'unsupported';

  static ComponentItem? fromJson(Object? v) {
    if (v is! Map) return null;
    final id = v['id'];
    if (id is! String || id.isEmpty) return null;
    final name = v['name'], desc = v['desc'], status = v['status'], reason = v['reason'], fix = v['fix'];
    final cv = v['config_version'], rev = v['rev'], config = v['config'];
    return ComponentItem(
      id: id,
      name: name is String && name.isNotEmpty ? name : id,
      desc: desc is String ? desc : '',
      on: v['on'] == true,
      isDefault: v['default'] == true,
      status: status is String ? status : (v['on'] == true ? 'running' : 'off'),
      reason: reason is String && reason.isNotEmpty ? reason : null,
      fix: fix is String && fix.isNotEmpty ? fix : null,
      nameCode: v['name_code'] is String ? v['name_code'] as String : null,
      descCode: v['desc_code'] is String ? v['desc_code'] as String : null,
      reasonCodes: v['reason_codes'] is List ? v['reason_codes'] : null,
      fixCodes: v['fix_codes'] is List ? v['fix_codes'] : null,
      supported: v['supported'] != false,
      configVersion: cv is num ? cv.toInt() : 0,
      rev: rev is num ? rev.toInt() : 0,
      config: config is Map ? Map<String, dynamic>.from(config) : null,
    );
  }

  static List<ComponentItem> listFrom(Iterable<Object?> raw) => [for (final c in raw) ?ComponentItem.fromJson(c)];
}

/// What a `set_component` came back with: the item as it is now; [stale] when another device saved first (the
/// item is the newest one, for the person to redo their change on).
class ComponentSet {
  const ComponentSet(this.item, {this.stale = false});
  final ComponentItem item;
  final bool stale;
}

/// The status as the screens say it (spec §5): 关、正在开启…、运行中、部分可用、出错、这台设备不支持. In [w]; the app's
/// language now if none.
String componentStatusWord(ComponentItem c, [RootL10n? w]) {
  final words = w ?? rootNow;
  if (c.unsupported) return words.componentStatusUnsupported;
  return switch (c.status) {
    'starting' => words.componentStatusStarting,
    'running' => words.componentStatusRunning,
    'degraded' => words.componentStatusDegraded,
    'error' => words.componentStatusError,
    _ => c.on ? words.componentStatusStarting : words.componentStatusOff,
  };
}
