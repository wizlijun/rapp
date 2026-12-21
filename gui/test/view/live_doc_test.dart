// What a reader says of the document it follows, and when it offers 「刷新」 (live documents spec §6.3): every line of that
// table, in all three languages.
import 'dart:async';
import 'dart:ui' show Locale;

import 'package:clock/clock.dart';
import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/phone/phone_l10n.dart';
import 'package:rapp/l10n/service/comp_words.dart' show compWord;
import 'package:rapp/l10n/service/service_l10n.dart';
import 'package:rapp/view/live_doc.dart';

class FakeSource implements LiveSource {
  final bus = StreamController<Map<String, dynamic>>(sync: true);
  var refreshes = 0;
  @override
  var on = true;
  bool get left => !bus.hasListener;
  @override
  Stream<Map<String, dynamic>> open() => bus.stream;
  @override
  void refresh() => refreshes++;
}

void main() {
  final en = lookupPhoneL10n(const Locale('en')), zh = lookupPhoneL10n(const Locale('zh')), ja = lookupPhoneL10n(const Locale('ja'));
  final now = DateTime(2026, 12, 21, 12, 30);
  int ms(int h, int m, {int day = 21}) => DateTime(2026, 12, day, h, m).millisecondsSinceEpoch;

  late FakeSource source;
  late List<String> fresh;
  late LiveDoc doc;

  /// What reading the copy anew runs into.
  Object? unread;

  setUp(() {
    source = FakeSource();
    fresh = [];
    unread = null;
    doc = LiveDoc(source, device: 'Mac mini', from: () => DateTime(2026, 12, 21, 9, 5), onFresh: (p) {
      if (unread case final e?) throw e;
      fresh.add(p);
    });
  });
  tearDown(() => doc.dispose());

  void say(Map<String, dynamic> m) => source.bus.add({'event': 'doc', 'tag': 'x', ...m});
  void live({int? at, bool fresh = false, bool git = false}) =>
      say({'state': 'live', 'rev': 'r', 'n': 1, 'at': at ?? ms(11, 58), 'path': '/c/a.md', 'fresh': fresh, 'git': git});
  void still(String why, {String? path, bool? fresh}) => say({'state': 'still', 'why': why, 'path': ?path, 'fresh': ?fresh});
  (String?, String?, String?) lines() => withClock(Clock.fixed(now), () => (doc.line(en), doc.line(zh), doc.line(ja)));
  void says(String? en, String? zh, String? ja, {required bool refresh}) {
    expect(lines(), (en, zh, ja));
    expect(doc.canRefresh, refresh);
  }

  test('nothing is said until the hub does', () => says(null, null, null, refresh: false));

  test('live', () {
    live(at: ms(12, 3));
    says('Updated 12:03 · on Mac mini', '12:03 刚改过 · 在 Mac mini 上', '12:03 に更新 · Mac mini', refresh: false);
  });

  test('a version of another day has its day', () {
    live(at: ms(18, 40, day: 18));
    expect(lines().$1, 'Updated 12-18 18:40 · on Mac mini');
  });

  test('the phone has no network', () {
    live();
    say({'state': 'away', 'why': 'no_net'});
    says('This phone is offline. Showing the 11:58 version.', '手机没网，这是 11:58 的内容', 'スマートフォンがオフラインです。11:58 時点の内容です', refresh: false);
  });

  test('the computer is offline', () {
    live();
    say({'state': 'away', 'why': 'offline'});
    says('Mac mini is offline. Showing the 11:58 version.', 'Mac mini 不在线，这是 11:58 的内容', 'Mac mini はオフラインです。11:58 時点の内容です', refresh: false);
  });

  test('away from the start: the version is the copy\'s', () {
    say({'state': 'away', 'why': 'offline'});
    expect(lines().$1, 'Mac mini is offline. Showing the 09:05 version.');
  });

  test('catching up', () {
    say({'state': 'catching'});
    says('Updating…', '正在更新…', '更新中…', refresh: false);
  });

  test('late offers a refresh and live takes it away', () {
    say({'state': 'late'});
    says('Still updating', '还没更新好', 'まだ更新中です', refresh: true);
    live();
    expect(doc.canRefresh, isFalse);
  });

  test('off after live says so', () {
    live();
    still('off');
    says('Automatic updates are off', '不再自动更新', '自動更新はオフです', refresh: true);
  });

  for (final why in ['off', 'old', 'denied']) {
    test('$why from the start says nothing and offers a refresh', () {
      still(why);
      says(null, null, null, refresh: true);
      expect(doc.current, isFalse);
    });
  }

  test('the file is gone, and may come back', () {
    live();
    still('gone');
    says('The file is gone. This is the last version.', '文件不见了，这是最后看到的内容', 'ファイルがなくなりました。これは最後に見た内容です', refresh: true);
    live(at: ms(12, 10), fresh: true);
    says('Updated 12:10 · on Mac mini', '12:10 刚改过 · 在 Mac mini 上', '12:10 に更新 · Mac mini', refresh: false);
    expect(fresh, ['/c/a.md']);
  });

  test('its terminal has ended', () {
    live();
    still('ended');
    says('That terminal has ended, so updates have stopped', '那个终端结束了，不再更新', 'そのターミナルは終了したため、更新も止まりました', refresh: false);
  });

  test('it is too big now', () {
    live();
    still('too_big');
    says('The file is now too big to update here', '文件太大，不再自动更新', 'ファイルが大きくなりすぎたため、ここでは更新できません', refresh: false);
  });

  test('nobody logged in there', () {
    still('login');
    says('Log in to Mac mini to get automatic updates', '先登录 Mac mini，才能自动更新', '自動更新するには、まず Mac mini にログインしてください', refresh: true);
  });

  test('nobody logged in where the component is off, or not known to be on: nothing is said', () {
    source.on = false;
    still('login');
    says(null, null, null, refresh: true);
  });

  test('a password that was changed is said whatever is known of the component', () {
    live();
    source.on = false;
    still('login');
    expect(lines().$1, 'Log in to Mac mini to get automatic updates');
  });

  test('a refresh that brought nothing is known, until one does', () {
    still('off');
    expect(doc.failed, isFalse, reason: 'nobody asked');
    doc.refresh();
    say({'state': 'catching'});
    still('off');
    expect((doc.failed, doc.current), (true, false));
    doc.refresh();
    still('off', path: '/c/a.md', fresh: false);
    expect((doc.failed, doc.current), (false, true));
  });

  test('a refresh that nobody answers can be asked for again', () => fakeAsync((a) {
        still('off');
        doc.refresh();
        a.elapse(const Duration(seconds: 6));
        expect((doc.refreshing, doc.failed), (false, true));
        doc.refresh();
        expect(source.refreshes, 2);
        doc.stop();
      }));

  test('where it was never followed, the hub going or coming says nothing', () {
    still('off');
    say({'state': 'catching'});
    says(null, null, null, refresh: true);
    say({'state': 'late'});
    says(null, null, null, refresh: true);
  });

  test('git marks are said while it goes on updating', () {
    live(fresh: true, git: true);
    says('This file has Git conflicts. Fix them on the computer.', '这篇有 Git 冲突，要到电脑上处理',
        'このファイルには Git の競合があります。コンピューターで解消してください', refresh: false);
    expect(fresh, ['/c/a.md']);
  });

  test('only a fresh copy is read again', () {
    live();
    expect(fresh, isEmpty);
    live(fresh: true);
    expect(fresh, ['/c/a.md']);
  });

  test('refresh asks for it once', () {
    still('off');
    doc.refresh();
    doc.refresh();
    expect((source.refreshes, doc.refreshing, doc.canRefresh), (1, true, true));
    still('off', path: '/c/a.md', fresh: true);
    expect(fresh, ['/c/a.md']);
    expect((doc.refreshing, doc.current), (false, true));
    says(null, null, null, refresh: true);
    doc.refresh();
    expect(source.refreshes, 2);
  });

  test('there is no refresh where none is offered', () {
    live();
    doc.refresh();
    expect(source.refreshes, 0);
  });

  test('a copy that cannot be read is not called up to date, and is read once more when the hub says anything of it', () {
    unread = StateError('no');
    live(fresh: true);
    says('Still updating', '还没更新好', 'まだ更新中です', refresh: true);
    say({'state': 'away', 'why': 'offline'});
    expect(lines().$1, 'Mac mini is offline. Showing the 09:05 version.', reason: 'not the one that could not be read');
    unread = null;
    live();
    expect(fresh, ['/c/a.md']);
    expect(lines().$1, 'Updated 11:58 · on Mac mini');
  });

  test('a state of a newer hub changes nothing', () {
    live();
    say({'state': 'something'});
    expect(lines().$1, 'Updated 11:58 · on Mac mini');
  });

  test('stopped, it leaves the document and hears nothing more', () {
    live();
    var told = 0;
    doc.addListener(() => told++);
    doc.stop();
    expect(source.left, isTrue);
    live(fresh: true);
    doc.refresh();
    expect(fresh, isEmpty);
    expect((told, source.refreshes), (0, 0));
  });

  test('the component is called by its name, and says why old versions are not kept', () {
    List<String?> words(String code) => [for (final l in ['en', 'zh', 'ja']) compWord(lookupServiceL10n(Locale(l)), code, const {})];
    expect(words('comp_name_docs'), ['Live documents', '实时文档', 'ライブドキュメント']);
    expect(words('comp_desc_docs'), [
      'Documents open on your phone update as soon as they change on this computer',
      '手机上开着的文档，电脑上一改就自己更新',
      'スマートフォンで開いている文書を、このコンピューターで変更するとすぐに更新します',
    ]);
    expect(words('comp_docs_full'), [
      'The disk is full. Updates still arrive, but old versions are not kept.',
      '磁盘满了，更新照推，但不留旧版本',
      'ディスクがいっぱいです。更新は届きますが、以前の版は残りません',
    ]);
    expect(words('comp_docs_unwritable'), [
      'Old versions cannot be saved. Updates still arrive.',
      '旧版本存不下来，更新照推',
      '以前の版を保存できません。更新は届きます',
    ]);
  });

  test('what changed out of sight, for the page', () {
    expect(updateWords(en), {
      'below': {'one': '1 change below', 'many': '{n} changes below'},
      'above': {'one': '1 change above', 'many': '{n} changes above'},
    });
    expect(updateWords(zh)['below'], {'one': '下面改了 1 处', 'many': '下面改了 {n} 处'});
    expect(updateWords(zh)['above'], {'one': '上面改了 1 处', 'many': '上面改了 {n} 处'});
    expect(updateWords(ja)['below'], {'one': '下で 1 か所変わりました', 'many': '下で {n} か所変わりました'});
    expect(updateWords(ja)['above'], {'one': '上で 1 か所変わりました', 'many': '上で {n} か所変わりました'});
  });
}
