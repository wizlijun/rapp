// The push gateway (push spec §6): the phone asks it for a ticket with its APNs device token. Only the token, the
// environment and the platform go; nothing else about the phone or its devices.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

/// Why there is no ticket: `push_not_set_up` (the gateway has no Apple key yet), `rate_limited`, `failed`.
class PushGatewayError implements Exception {
  const PushGatewayError(this.code);
  final String code;

  @override
  String toString() => 'push gateway: $code';
}

abstract class PushGatewayApi {
  /// A ticket for [token] in [env] (`prod` or `dev`), or a [PushGatewayError].
  Future<String> ticket({required String token, required String env});
}

class PushGateway implements PushGatewayApi {
  PushGateway({this.base = defaultBase, this.timeout = const Duration(seconds: 15)});

  static const defaultBase = 'https://rapphub.com/api/push';
  final String base;
  final Duration timeout;

  @override
  Future<String> ticket({required String token, required String env}) async {
    final client = HttpClient()..connectionTimeout = timeout;
    try {
      final req = await client.postUrl(Uri.parse('$base/v1/ticket')).timeout(timeout);
      req.headers.contentType = ContentType.json;
      req.write(jsonEncode({'token': token, 'env': env, 'platform': 'ios'}));
      final res = await req.close().timeout(timeout);
      final body = await utf8.decoder.bind(res).join().timeout(timeout);
      Object? j;
      try {
        j = jsonDecode(body);
      } catch (_) {}
      if (res.statusCode == 503 && j is Map && j['error'] == 'push_not_set_up') throw const PushGatewayError('push_not_set_up');
      if (res.statusCode == 429) throw const PushGatewayError('rate_limited');
      if (res.statusCode == 200 && j is Map && j['ticket'] is String && (j['ticket'] as String).isNotEmpty) {
        return j['ticket'] as String;
      }
      throw const PushGatewayError('failed');
    } on PushGatewayError {
      rethrow;
    } catch (_) {
      throw const PushGatewayError('failed');
    } finally {
      client.close(force: true);
    }
  }
}
