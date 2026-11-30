// HTTP proxy helper: loopback destinations always connect directly so a user's
// HTTP_PROXY / HTTPS_PROXY (without NO_PROXY) never intercepts local rApp
// shares, port maps (rapp-center, local AI gateways), or local helpers.
import 'dart:io';

/// True when [host] refers to the local loopback interface (`localhost`,
/// `127.0.0.0/8`, or `::1`, with or without IPv6 brackets or trailing dot).
bool isLoopbackHost(String host) {
  var h = host.trim().toLowerCase();
  if (h.startsWith('[') && h.endsWith(']')) {
    h = h.substring(1, h.length - 1);
  }
  while (h.endsWith('.')) {
    h = h.substring(0, h.length - 1);
  }
  if (h == 'localhost' || h == '::1' || h == '0:0:0:0:0:0:0:1') return true;
  final addr = InternetAddress.tryParse(h);
  return addr != null && addr.isLoopback;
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
