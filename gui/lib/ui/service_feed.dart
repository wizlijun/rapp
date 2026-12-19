// What MainState feeds the service-down watch (spec 2026-12-18-rapp-service-down-banner §3.1), worked out from what
// the hub, this computer's service and the center link say. Pure, so the rules can be tested without a window.
import '../hub_client.dart' show HubHost, NetLevel, NetStatus;
import '../l10n/ui_m/ui_m_words.dart';
import '../service_client.dart' show ServiceStatus;
import '../state/service_watch.dart';
import '../state/state_sync.dart' show StateStatus;
import '../term/files_api.dart' show FileError;
import '../term/link_api.dart';

/// Whether the relay got through: this computer's service (others reaching in) and the hub (this device reaching
/// out) each have a say; either failing is failing. Null: neither can tell.
bool? relayOk(ServiceStatus? service, NetStatus? net) {
  bool? fromService;
  if (service != null && service.relayAddr != null) {
    fromService = switch (service.relay) {
      'connected' => true,
      'error' => false,
      'connecting' => service.relayError == null ? null : false,
      _ => null,
    };
    // Its own way out (maps, port lists) failing is failing too, whatever its registration says (2026-12-18).
    if (service.relayOut == 'error') fromService = false;
  }
  final fromHub = switch (net?.level) {
    null => null,
    NetLevel.down => false,
    _ => true,
  };
  if (fromService == false || fromHub == false) return false;
  if (fromService == true || fromHub == true) return true;
  return null;
}

/// [h] goes through the relay now, or would if it were to be reached: forced onto it, its path is the relay, or it is
/// not connected (connected while the relay is down means the LAN works).
bool needsRelay(HubHost h, {required bool offline, String? path}) => h.forcedRelay || path == 'relay' || offline;

/// The relay's reading (§3.1): needed with a relay set and a device that goes through it (a computer with none
/// added still is: others reach it through the relay); [affected] are the devices it keeps away, by name.
ServiceReading relayReading({
  required bool relaySet,
  required bool computer,
  ServiceStatus? service,
  NetStatus? net,
  String? accessRelay,
  required List<HubHost> hosts,
  required bool Function(String id) offline,
  required bool Function(String id) folded,
  Map<String, String> paths = const {},
  required String Function(String id) name,
  DateTime? nextTry,
}) {
  final set = relaySet || (service?.relaySet ?? false);
  final live = [for (final h in hosts) if (!folded(h.id)) h];
  final going = [for (final h in live) if (needsRelay(h, offline: offline(h.id), path: paths[h.id])) h];
  final needed = set && (going.isNotEmpty || (computer && hosts.isEmpty));
  final ok = relayOk(service, net);
  // Only this computer's way out fails: sessions (the hub's) work, maps and port lists do not.
  final outOnly = ok == false && service?.relayOut == 'error' && service?.relay == 'connected' && net?.level != NetLevel.down;
  return ServiceReading(
    needed: needed,
    ok: ok,
    error: outOnly ? service?.relayOutError : service?.relayError ?? service?.relayOutError ?? net?.error,
    addr: service?.relayAddr ?? accessRelay,
    nextTry: nextTry,
    effect: outOnly ? relayOutEffect : null,
    affected: ok == false ? [for (final h in going) if (offline(h.id)) name(h.id)] : const [],
  );
}

/// What the relay bar says is stopped when only this computer's way out fails (§5).
String get relayOutEffect => uiMNow.serviceFeedRelayOutEffect;

/// The devices whose lamp says 「中继连不上」 instead of 「离线」 (§3.5): the relay fails now (no 30 s wait) and they
/// are not connected and not folded.
Set<String> relayCutIds({
  required bool relaySet,
  ServiceStatus? service,
  NetStatus? net,
  required List<HubHost> hosts,
  required bool Function(String id) offline,
  required bool Function(String id) folded,
}) {
  if (!(relaySet || (service?.relaySet ?? false)) || relayOk(service, net) != false) return const {};
  // Only the service's way out fails: sessions still reach them, so they are not cut off.
  if (service?.relayOut == 'error' && service?.relay == 'connected' && net?.level != NetLevel.down) return const {};
  return {for (final h in hosts) if (!folded(h.id) && offline(h.id)) h.id};
}

/// The center service's reading: needed unless it is off or there is none; [url] gives the address.
ServiceReading centerReading({required StateStatus status, Uri? url, Object? error, DateTime? nextTry}) => ServiceReading(
      needed: status != StateStatus.off && status != StateStatus.none,
      ok: switch (status) {
        StateStatus.connected => true,
        StateStatus.unreachable => false,
        _ => null,
      },
      error: error,
      addr: url == null ? null : (url.hasPort ? '${url.host}:${url.port}' : url.host),
      nextTry: nextTry,
    );

/// A share link's outcome: `no worker` (nothing answered) is the service down; a link made is it working; any other
/// answer (a wrong key, a file too big) says nothing about whether it can be reached.
ServiceReading? shareLinkReading({required bool made, String? why, String? base}) {
  final addr = base == null ? null : (Uri.tryParse(base)?.host ?? base);
  if (made) return ServiceReading(needed: true, ok: true, addr: addr);
  if (why == 'no worker') return ServiceReading(needed: true, ok: false, error: why, addr: addr);
  return null;
}

/// A [LinkApi] that tells [watch] how each link went (§3.1 分享外链服务), and keeps the last one that found the
/// service down for 「重试」: made again, its link goes to [copy] as a link made from the menu does.
class WatchedLinkApi implements LinkApi {
  WatchedLinkApi(this.inner, this.watch, {required this.base, required this.copy});
  final LinkApi inner;
  final ServiceWatch watch;
  final String Function() base;
  final Future<void> Function(String url) copy;

  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    try {
      final l = await inner.link(device, term: term, path: path, settings: settings);
      _tell(shareLinkReading(made: true, base: base()));
      return l;
    } catch (e) {
      final r = shareLinkReading(made: false, why: e is FileError ? e.why : null, base: base());
      if (r != null) {
        watch.retries[PublicService.shareLink] = () async {
          try {
            await copy((await link(device, term: term, path: path, settings: settings)).url);
          } catch (_) {
            // Still down: the bar stays and says so.
          }
        };
      }
      _tell(r);
      rethrow;
    }
  }

  void _tell(ServiceReading? r) {
    if (r != null) watch.feed(PublicService.shareLink, r);
  }
}
