// The settings of 实时文档 (live documents step 2 spec §4.1): one switch, sent with the rev it was seen at.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/docs_settings.dart';
import 'package:rapp/ui/tokens.dart';

class _Source extends ChangeNotifier implements ComponentsSource {
  @override
  String deviceName = 'mini';
  @override
  String? deviceId = 'd1';
  @override
  List<ComponentItem>? items = [_item(false, 3)];
  @override
  bool old = false;
  @override
  bool offline = false;
  final sets = <(String, bool?, Map<String, dynamic>?, int?)>[];

  /// What the device has by the time it is asked; and whether that is news.
  ComponentItem Function(bool on)? answer;
  Object? error;

  @override
  Future<void> refresh() async {}

  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add((component, on, config, rev));
    if (error case final e?) throw e;
    final now = answer?.call(config!['write'] == true) ?? _item(config!['write'] == true, rev! + 1);
    items = [now];
    notifyListeners();
    return ComponentSet(now, stale: answer != null);
  }
}

ComponentItem _item(bool write, int rev) =>
    ComponentItem(id: 'docs', name: '实时文档', on: true, status: 'running', configVersion: 1, rev: rev, config: {'write': write});

void main() {
  late _Source source;
  setUp(() => source = _Source());
  Future<void> open(WidgetTester t) => t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix), home: Builder(builder: (c) => componentSettingsPages['docs']!(c, source, source.items!.first))));
  final toggle = find.byKey(const Key('docs-write'));
  bool on(WidgetTester t) => t.widget<Switch>(toggle).value;

  testWidgets('off at first, and what it does is said', (t) async {
    await open(t);
    expect(find.byType(DocsSettingsPage), findsOneWidget);
    expect(find.text('mini 的实时文档'), findsOneWidget);
    expect(find.text('允许在我的设备上批注和修改'), findsOneWidget);
    expect(find.text('批注和修改会写进这台电脑上的文件，写之前总会先留一版。'), findsOneWidget);
    expect(on(t), isFalse);
  });

  testWidgets('switched on: only the setting goes, with its rev', (t) async {
    await open(t);
    await t.tap(toggle);
    await t.pumpAndSettle();
    final (id, onOff, config, rev) = source.sets.single;
    expect((id, onOff, rev), ('docs', null, 3));
    expect(config, {'write': true});
    expect(on(t), isTrue);
  });

  testWidgets('changed elsewhere meanwhile: it shows what holds, and says so', (t) async {
    source.answer = (_) => _item(false, 8);
    await open(t);
    await t.tap(toggle);
    await t.pumpAndSettle();
    expect(on(t), isFalse);
    expect(find.byKey(const Key('docs-settings-note')), findsOneWidget);
    source.answer = null;
    await t.tap(toggle);
    await t.pumpAndSettle();
    expect(source.sets.last.$4, 8);
    expect(find.byKey(const Key('docs-settings-note')), findsNothing);
  });

  testWidgets('a refusal is said, and nothing has changed', (t) async {
    source.error = 'x';
    await open(t);
    await t.tap(toggle);
    await t.pumpAndSettle();
    expect(on(t), isFalse);
    expect(find.byKey(const Key('docs-settings-note')), findsOneWidget);
  });

  testWidgets('offline it is grey', (t) async {
    source.offline = true;
    await open(t);
    expect(t.widget<Switch>(toggle).onChanged, isNull);
  });
}
