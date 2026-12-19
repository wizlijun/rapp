// The service's coded words in the app's language (i18n spec §2.3, S8): a reply's `code` + `args` said in the language
// the app shows, the service's own Chinese for a code the app does not know.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/service/gate_words.dart';
import 'package:rapp/l10n/service/service_l10n.dart';
import 'package:rapp/l10n/service/service_words.dart';
import 'package:rapp/service_client.dart' show ServiceException;

void main() {
  final full = {'ok': false, 'error': '标注已满 20 条，先还原一些', 'code': 'label_full', 'args': {'max': 20}};

  group('ServiceException', () {
    test('a known code in the language the app shows; the Chinese stays the service\'s', () {
      final e = ServiceException.of(full);
      expect(e.message, '标注已满 20 条，先还原一些');
      currentLanguageForTest = AppLanguage.en;
      expect(e.message, 'There are already 20 labels. Revert some first.');
      expect('$e', e.message);
      expect(e.said, '标注已满 20 条，先还原一些');
    });

    test('an unknown code, or none, shows the service\'s words', () {
      currentLanguageForTest = AppLanguage.en;
      expect(ServiceException.of({'error': '新的说法', 'code': 'from_a_newer_service'}).message, '新的说法');
      expect(ServiceException.of({'error': '旧的服务'}).message, '旧的服务');
    });

    test('error_code goes before a code that says something else', () {
      final e = ServiceException.of({'error': '上次没装完', 'code': 'failed', 'error_code': 'upd_leftover'});
      expect(e.code, 'upd_leftover');
    });

    test('a count in English is singular or plural', () {
      currentLanguageForTest = AppLanguage.en;
      final w = lookupServiceL10n(currentLanguage.locale);
      expect(serviceWord(w, 'load_mem_eta', {'min': 1}), contains('1 minute'));
      expect(serviceWord(w, 'load_mem_eta', {'min': 5}), contains('5 minutes'));
      expect(serviceWord(lookupServiceL10n(AppLanguage.zh.locale), 'load_mem_eta', {'min': 5}), '内存约 5 分钟后用完');
    });

    testWidgets('serviceFailure with the delegates says it in the app\'s language', (tester) async {
      late String got;
      await tester.pumpWidget(MaterialApp(
        locale: AppLanguage.en.locale,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        home: Builder(builder: (context) {
          got = serviceFailure(context, ServiceException.of(full));
          return const SizedBox();
        }),
      ));
      expect(got, 'There are already 20 labels. Revert some first.');
    });
  });

  group('a component', () {
    Map<String, Object?> item({Object? codes}) => {
          'id': 'load', 'name': '系统资源', 'desc': '一句话', 'name_code': 'comp_name_load', 'status': 'degraded',
          'reason': '设置有错，先按默认的跑；新的话', //
          'reason_codes': ?codes,
        };

    test('its name by name_code, its reason by reason_codes, joined the way the language joins', () {
      currentLanguageForTest = AppLanguage.en;
      final c = ComponentItem.fromJson(item(codes: [
        {'code': 'comp_bad_config', 'args': {}},
        {'code': 'comp_bad_config', 'args': {}},
      ]))!;
      final w = lookupServiceL10n(AppLanguage.en.locale);
      expect(c.name, w.svcCompNameLoad);
      expect(c.reason, '${w.svcCompBadConfig}; ${w.svcCompBadConfig}');
      // No desc_code: the service's own sentence.
      expect(c.desc, '一句话');
    });

    test('a reason with a part the app does not know, or without codes, is the service\'s', () {
      currentLanguageForTest = AppLanguage.en;
      expect(ComponentItem.fromJson(item(codes: [{'code': 'comp_bad_config'}, {'code': 'newer'}]))!.reason, '设置有错，先按默认的跑；新的话');
      expect(ComponentItem.fromJson(item())!.reason, '设置有错，先按默认的跑；新的话');
    });

    test('the status words follow the language', () {
      const c = ComponentItem(id: 'x', name: 'x', status: 'running');
      expect(componentStatusWord(c), '运行中');
      currentLanguageForTest = AppLanguage.en;
      expect(componentStatusWord(c), isNot('运行中'));
    });
  });

  test('a card headline is put together in the language, and an unknown part leaves the Chinese', () {
    final head = {
      'code': 'gate_head', 'who': 'boss', //
      'act': {'code': 'gate_act_delete', 'args': {'a': 'notes.txt', 'n': 1}},
      'bare': {'code': 'gate_act_delete_files', 'args': {}},
      'halves': [{'code': 'gate_half_gone'}],
    };
    final en = gateHeadline(lookupServiceL10n(AppLanguage.en.locale), head)!;
    expect(en, allOf(contains('boss'), contains('notes.txt')));
    final zh = gateHeadline(lookupServiceL10n(AppLanguage.zh.locale), head)!;
    expect(zh, allOf(contains('boss'), contains('notes.txt'), isNot(en)));
    expect(gateHeadline(lookupServiceL10n(AppLanguage.en.locale), {...head, 'halves': [{'code': 'newer'}]}), isNull);
  });
}
