import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/push/push_gateway.dart';

void main() {
  late HttpServer server;
  final got = <Map<String, Object?>>[];
  late void Function(HttpResponse r) answer;

  setUp(() async {
    got.clear();
    answer = (r) {
      r.statusCode = 200;
      r.write(jsonEncode({'ticket': 'T1'}));
    };
    server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((req) async {
      final body = await utf8.decoder.bind(req).join();
      got.add({'method': req.method, 'path': req.uri.path, 'type': req.headers.contentType?.mimeType, 'body': jsonDecode(body)});
      answer(req.response);
      await req.response.close();
    });
  });
  tearDown(() => server.close(force: true));

  PushGateway gw() => PushGateway(base: 'http://127.0.0.1:${server.port}/api/push');

  test('asks for a ticket with the token, the environment and the platform only', () async {
    expect(await gw().ticket(token: 'abcd', env: 'dev'), 'T1');
    expect(got, [
      {'method': 'POST', 'path': '/api/push/v1/ticket', 'type': 'application/json', 'body': {'token': 'abcd', 'env': 'dev', 'platform': 'ios'}},
    ]);
  });

  test('not set up yet: push_not_set_up', () async {
    answer = (r) {
      r.statusCode = 503;
      r.write(jsonEncode({'error': 'push_not_set_up'}));
    };
    await expectLater(gw().ticket(token: 'abcd', env: 'prod'),
        throwsA(isA<PushGatewayError>().having((e) => e.code, 'code', 'push_not_set_up')));
  });

  test('too many: rate_limited; anything else: failed', () async {
    answer = (r) {
      r.statusCode = 429;
    };
    await expectLater(gw().ticket(token: 'a', env: 'prod'), throwsA(isA<PushGatewayError>().having((e) => e.code, 'code', 'rate_limited')));
    answer = (r) {
      r.statusCode = 200;
      r.write('{"nope":1}');
    };
    await expectLater(gw().ticket(token: 'a', env: 'prod'), throwsA(isA<PushGatewayError>().having((e) => e.code, 'code', 'failed')));
  });

  test('unreachable: failed', () async {
    final port = server.port;
    await server.close(force: true);
    await expectLater(PushGateway(base: 'http://127.0.0.1:$port/api/push').ticket(token: 'a', env: 'prod'),
        throwsA(isA<PushGatewayError>().having((e) => e.code, 'code', 'failed')));
  });
}
