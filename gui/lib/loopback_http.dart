// HTTP proxy helper: loopback destinations always connect directly so a user's
// HTTP_PROXY / HTTPS_PROXY (without NO_PROXY) never intercepts local rApp
// shares, port maps (rapp-center, local AI gateways), or local helpers.
import 'dart:io';

/// True when [host] names this very device: `localhost` and its subdomains, `127.0.0.0/8`, `::1`, the
/// unspecified addresses `0.0.0.0` and `::` (which reach this device too), and `127.x` mapped into IPv6
/// (`::ffff:127.0.0.1`), with or without IPv6 brackets or a trailing dot.
bool isLoopbackHost(String host) {
  var h = host.trim().toLowerCase();
  if (h.startsWith('[') && h.endsWith(']')) {
    h = h.substring(1, h.length - 1);
  }
  while (h.endsWith('.')) {
    h = h.substring(0, h.length - 1);
  }
  if (h == 'localhost' || h.endsWith('.localhost')) return true;
  final addr = InternetAddress.tryParse(h);
  if (addr == null) return false;
  if (addr.isLoopback) return true;
  final raw = addr.rawAddress;
  if (raw.every((b) => b == 0)) return true; // 0.0.0.0, ::
  return addr.type == InternetAddressType.IPv6 &&
      raw.sublist(0, 10).every((b) => b == 0) &&
      raw[10] == 0xff &&
      raw[11] == 0xff &&
      raw[12] == 127;
}

/// Resolves the proxy for [uri]: returns `DIRECT` for loopback hosts, and
/// delegates all other hosts to [HttpClient.findProxyFromEnvironment].
String findProxyBypassLoopback(Uri uri, {Map<String, String>? environment}) {
  if (isLoopbackHost(uri.host)) return 'DIRECT';
  return HttpClient.findProxyFromEnvironment(uri, environment: environment);
}

/// Global [HttpOverrides] ensuring every [HttpClient] bypasses environment
/// proxies for loopback destinations while preserving proxy settings for
/// remote hosts.
class LoopbackDirectHttpOverrides extends HttpOverrides {
  LoopbackDirectHttpOverrides({this.environment});

  final Map<String, String>? environment;

  @override
  HttpClient createHttpClient(SecurityContext? context) {
    final client = super.createHttpClient(context);
    client.findProxy = (uri) => findProxyBypassLoopback(uri, environment: environment);
    return client;
  }
}
