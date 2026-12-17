import '../hub_client.dart';
import '../service_client.dart';
import 'prefs.dart';

/// A step of the computer's first-run card (first-run spec 5.4).
enum FirstRunStep {
  /// 加上你的另一台设备: another device connected in once.
  addDevice,

  /// 开第一个终端: a text terminal here is watched from another device.
  firstTerm,

  /// 让这台电脑可以被连: the two permissions (macOS).
  connectable,
}

/// The order the card walks; to move a step, change this list only. The permissions last (the owner, 2026-12-18): a
/// text terminal works without them.
const firstRunOrder = [FirstRunStep.addDevice, FirstRunStep.firstTerm, FirstRunStep.connectable];

/// The steps of this computer: without the two permissions (not macOS) there is no [FirstRunStep.connectable].
List<FirstRunStep> firstRunSteps({required bool permissions, List<FirstRunStep> order = firstRunOrder}) =>
    [for (final s in order) if (permissions || s != FirstRunStep.connectable) s];

/// The sessions of other devices: not a file side connection, and not this computer connecting to itself.
List<ServiceSession> peerSessions(ServiceStatus? st) =>
    st == null ? const [] : [for (final s in st.sessions) if (!s.side && s.id != st.id) s];

/// This computer's own text terminals that another device is watching.
List<TermRow> watchedTerms(TermList? local) =>
    local == null ? const [] : [for (final t in local.terms) if (t.host == null && !t.dead && t.attached > 0) t];

/// What the computer's first-run card shows, and the two marks it keeps in [UiPrefs] (first-run spec 5.4).
class FirstRun {
  FirstRun({required this.prefs, required this.write, required this.permissions});

  final UiPrefs prefs;

  /// Saves [prefs].
  final void Function() write;

  /// Whether this computer asks for the two permissions (macOS).
  final bool permissions;

  bool _checked = false;
  bool _hidden = false;
  ServiceStatus? _status;
  TermList? _terms;
  ({int devices, int terms})? _finished;

  /// Step 2's code already came up by itself this run: from then on only 显示二维码 brings it.
  bool codeOffered = false;

  /// The counts the moment the last step was done; null until then (also after a restart).
  ({int devices, int terms})? get finished => _finished;

  /// Whether the card is up: both the hub and the service have answered, and it was not done before this run.
  bool get showCard => _checked && !_hidden && (!prefs.firstRunDone || _finished != null);

  List<FirstRunStep> get steps => firstRunSteps(permissions: permissions);

  bool isDone(FirstRunStep s) => switch (s) {
        FirstRunStep.connectable => (_status?.screenRecording ?? false) && (_status?.accessibility ?? false),
        FirstRunStep.addDevice => prefs.firstRunPeerSeen,
        FirstRunStep.firstTerm => watchedTerms(_terms).isNotEmpty,
      };

  /// The first step not done; null when all are.
  FirstRunStep? get current => steps.where((s) => !isDone(s)).firstOrNull;

  String get _seen => [showCard, current, _finished, for (final s in steps) isDone(s)].join(',');

  /// Takes what the hub ([hosts] once [hostsKnown]) and the service now say; whether what the card shows changed.
  /// The first time both have answered, a computer already in use (it added a device, or another device is connected
  /// in before 接入过 was ever kept) is marked done without a card.
  bool update({required bool hostsKnown, required int hosts, required ServiceStatus? status, required TermList? localTerms}) {
    final before = _seen;
    if (status != null) _status = status;
    _terms = localTerms;
    if (!_checked && hostsKnown && status != null) {
      _checked = true;
      if (!prefs.firstRunDone && (hosts > 0 || (!prefs.firstRunPeerSeen && peerSessions(status).isNotEmpty))) {
        prefs.firstRunDone = true;
        write();
      }
    }
    if (_checked && !prefs.firstRunDone) {
      final peers = peerSessions(_status);
      if (peers.isNotEmpty && !prefs.firstRunPeerSeen) {
        prefs.firstRunPeerSeen = true;
        write();
      }
      if (current == null) {
        prefs.firstRunDone = true;
        _finished = (devices: {for (final p in peers) p.id ?? p.peer}.length, terms: watchedTerms(_terms).length);
        write();
      }
    }
    return _seen != before;
  }

  /// 收起: the card goes, for good.
  void hide() {
    _hidden = true;
    if (!prefs.firstRunDone) {
      prefs.firstRunDone = true;
      write();
    }
  }
}
