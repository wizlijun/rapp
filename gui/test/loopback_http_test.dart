import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/loopback_http.dart';
import 'package:rapp/state/state_link.dart';

void main() {
  test('isLoopbackHost matches loopback literals and rejects remote hosts', () {
    expect(isLoopbackHost('127.0.0.1'), isTrue);
    expect(isLoopbackHost('127.0.1.5'), isTrue);
    expect(isLoopbackHost('localhost'), isTrue);
    expect(isLoopbackHost('LOCALHOST.'), isTrue);
    expect(isLoopbackHost('::1'), isTrue);
    expect(isLoopbackHost('[::1]'), isTrue);
    expect(isLoopbackHost('0:0:0:0:0:0:0:1'), isTrue);
    for (final h in ['LOCALHOST', 'foo.localhost', 'foo.localhost.', '127.5.0.1', '0.0.0.0', '::', '[::]', '::ffff:127.0.0.1',
        '[::ffff:127.0.0.1]']) {
      expect(isLoopbackHost(h), isTrue, reason: h);
    }
    for (final h in ['10.0.0.1', 'localhost.example.com', '128.0.0.1', '::ffff:10.0.0.1', '::2', 'mylocalhost']) {
      expect(isLoopbackHost(h), isFalse, reason: h);
    }

    expect(isLoopbackHost('example.com'), isFalse);
    expect(isLoopbackHost('127.0.0.1.example.com'), isFalse);
    expect(isLoopbackHost('192.168.1.10'), isFalse);
    expect(isLoopbackHost(''), isFalse);
  });

  test('findProxyBypassLoopback returns DIRECT for loopback and keeps proxy for remote', () {
    const env = {
      'HTTP_PROXY': 'http://127.0.0.1:1080',
      'HTTPS_PROXY': 'http://127.0.0.1:1080',
    };

    expect(findProxyBypassLoopback(Uri.parse('http://127.0.0.1:28002/v1/health'), environment: env), 'DIRECT');
    expect(findProxyBypassLoopback(Uri.parse('http://localhost:8102/v1/state'), environment: env), 'DIRECT');
    expect(findProxyBypassLoopback(Uri.parse('http://[::1]:28003/v1/health'), environment: env), 'DIRECT');

    expect(
      findProxyBypassLoopback(Uri.parse('https://github.com/wizlijun/rapp'), environment: env),
      'PROXY 127.0.0.1:1080',
    );
  });

  test('LoopbackDirectHttpOverrides lets StateLink reach 127.0.0.1 even with bogus HTTP_PROXY', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    server.listen((req) async {
      if (req.uri.path == '/v1/health') {
        req.response.headers.contentType = ContentType.json;
        req.response.write(jsonEncode({'name': 'rapp-state', 'service': 'rapp-center', 'v': 2, 'routes': false}));
      } else {
        req.response.statusCode = 404;
      }
      await req.response.close();
    });

    final ok = await HttpOverrides.runWithHttpOverrides(
      () async {
        // Test raw HttpClient via LoopbackDirectHttpOverrides as well as StateLink.
        final client = HttpClient()..connectionTimeout = const Duration(seconds: 3);
        try {
          final req = await client.getUrl(Uri.parse('http://127.0.0.1:${server.port}/v1/health'));
          final resp = await req.close();
          await resp.drain<void>();
          expect(resp.statusCode, 200);
        } finally {
          client.close(force: true);
        }

        final link = StateLink(Uri.parse('http://127.0.0.1:${server.port}'));
        try {
          return await link.health();
        } finally {
          link.close();
        }
      },
      LoopbackDirectHttpOverrides(environment: const {'HTTP_PROXY': 'http://127.0.0.1:1'}),
    );
    expect(ok, isTrue);
  });
}
