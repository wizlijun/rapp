// A tap on a link to another device's own localhost: that port is leased from it and reached here on the same number
// when free (localhost-lease spec).
import 'dart:io' show InternetAddress;

import '../hub_client.dart' show HubClient, HubException, HubLeases;
import '../l10n/embed/embed_words.dart';
import '../platform_caps.dart';
import '../service_client.dart' show ServiceException, ServiceLeases, ServiceMonitor;

/// A link to a device's own loopback: its [port] (80/443 when it names none) and [proto] (`http` or `https`).
class LoopbackLink {
  const LoopbackLink(this.uri, this.port, this.proto);
  final Uri uri;
  final int port;
  final String proto;
}

/// The loopback link [url] is; null when it is none (another host, another scheme, no URL).
LoopbackLink? loopbackOf(String url) {
  final uri = Uri.tryParse(url);
  if (uri == null || (uri.scheme != 'http' && uri.scheme != 'https')) return null;
  final host = uri.host.toLowerCase();
  if (host.isEmpty) return null;
  final ip = InternetAddress.tryParse(host);
  final loopback = ip == null
      ? host == 'localhost' || host.endsWith('.localhost')
      : ip.isLoopback || ip == InternetAddress.anyIPv4 || ip == InternetAddress.anyIPv6;
  return loopback ? LoopbackLink(uri, uri.port, uri.scheme) : null;
}

/// The link reached here on port [local]: an any-address host becomes `localhost`, the port is replaced only when it
/// differs, the rest stays.
String rewritten(LoopbackLink l, int local) {
  final ip = InternetAddress.tryParse(l.uri.host);
  final any = ip != null && (ip == InternetAddress.anyIPv4 || ip == InternetAddress.anyIPv6);
  if (!any && local == l.port) return l.uri.toString();
  return l.uri.replace(host: any ? 'localhost' : null, port: local).toString();
}

/// Who leases a port of another device for this one and maps it here.
abstract class LeaseApi {
  /// Leases [port] of [device] (an id) for [proto], tied to its terminal [term] when known: the port it is reached on
  /// here, and whether the lease is temporary. Throws [ServiceException] / [HubException] with the reason.
  Future<({int local, bool temp})> lease(String device, int port, String proto, {String? term});
}

/// Who leases ports here: a computer's service, a phone's or tablet's hub; null when it is not there.
LeaseApi? leaseApiFor({HubClient? hub, ServiceMonitor? monitor}) => caps.hasService
    ? (monitor == null ? null : ServiceLeases(monitor))
    : (hub == null ? null : HubLeases(hub));

/// Why no port was leased, in the app's words; [deviceName] is the device that was asked ('' when not known).
String leaseWords(String why, String deviceName) => switch (why) {
      'old version' || 'unknown op' || 'unknown cmd' => embedNow.folderPageOldVersion,
      'not supported' || 'policy' =>
        deviceName.isEmpty ? embedNow.leaseNotAllowed : embedNow.leaseNotAllowedNamed(deviceName),
      'not allowed' => embedNow.leaseNotForThis,
      'offline' => embedNow.termSessionPortOffline,
      'limit' => embedNow.leaseLimit,
      'no answer' => embedNow.leaseNoAnswer,
      _ => embedNow.leaseFailed,
    };

/// The link to open for [url] tapped in a session of [device] (its terminal [term] when known): a loopback link is
/// leased and rewritten for the port it is reached on here, with a [notice] when that number differs (临时 only for a
/// temporary share: a share there already is used as it is); on a refusal
/// no url and why. Any other link is given back as it is, and nothing is asked. The url itself (it may carry a
/// token) is never sent or logged.
Future<({String? url, String? notice})> leaseLink(LeaseApi api,
    {required String url, required String device, required String deviceName, String? term}) async {
  final l = loopbackOf(url);
  if (l == null) return (url: url, notice: null);
  try {
    final (:local, :temp) = await api.lease(device, l.port, l.proto, term: term);
    final to = rewritten(l, local);
    // Nothing to change: the link exactly as it was tapped.
    return (
      url: to == l.uri.toString() ? url : to,
      notice: local == l.port
          ? null
          : temp
              ? embedNow.leaseSharedTemp('${l.port}', '$local')
              : embedNow.leaseShared('${l.port}', '$local'),
    );
  } on ServiceException catch (e) {
    return (url: null, notice: leaseWords(e.message, deviceName));
  } on HubException catch (e) {
    return (url: null, notice: leaseWords(e.message, deviceName));
  }
}
