import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/app_opens.dart';
import 'package:rapp/ui/device_apps.dart';
import 'package:rapp/ui/terms_entry.dart';

void main() {
  const desktop = HubApp('desktop:', '桌面');
  const terminal = HubApp('com.apple.Terminal', 'Terminal');
  const safari = HubApp('com.apple.Safari', 'Safari');
  const notes = HubApp('com.apple.Notes', 'Notes');
  const terms = TermList('m1');

  List<String> titles(List<DeviceAppGroup> g) => [for (final x in g) x.title];
  List<String> ids(DeviceAppGroup g) => [for (final a in g.apps) a.app];
  OpenedApp opened(String app, String name, int count, int last) => OpenedApp(app, name, count, last);

  test('the terminal entry with terminal apps, then 桌面, then the running apps under it', () {
    final g = deviceAppGroups(const AppList('m1', 'lan', [safari, terminal, desktop, notes]), terms);
    expect(titles(g), ['终端', groupDesk, '正在运行']);
    expect(g[1].ranked, isFalse);
    expect(g[2].ranked, isTrue);
    expect(ids(g[0]), [termsEntry, 'com.apple.Terminal']);
    expect(ids(g[1]), ['desktop:']);
    expect(ids(g[2]), ['com.apple.Safari', 'com.apple.Notes']);
  });

  test('without terminal sessions, terminal apps stay with the rest', () {
    final g = deviceAppGroups(const AppList('m1', 'lan', [terminal, safari]), const TermList('m1', off: true));
    // No desktop: 桌面's title still heads the apps under it.
    expect(titles(g), [groupDesk, '正在运行']);
    expect(g[0].apps, isEmpty);
    expect(ids(g[1]), ['com.apple.Terminal', 'com.apple.Safari']);
  });

  test('a text-only device has only the terminal entry', () {
    final g = deviceAppGroups(const AppList('m1', 'lan', [], capabilities: {'graphical': false}), terms);
    expect(titles(g), ['终端']);
    expect(ids(g[0]), [termsEntry]);
  });

  test('applications off: no terminal apps under the entry', () {
    final g = deviceAppGroups(
        const AppList('m1', 'lan', [desktop, terminal], capabilities: {'applications': false}), terms);
    expect(ids(g[0]), [termsEntry]);
  });

  test('no apps yet: only what the terminal list gives', () {
    expect(titles(deviceAppGroups(null, terms)), ['终端']);
    expect(deviceAppGroups(null, null), isEmpty);
    // Nothing ranked shows before the device has answered.
    expect(deviceAppGroups(null, null, favorites: [safari], opened: [opened('com.x.Mail', 'Mail', 3, 1)], launch: true),
        isEmpty);
  });

  test('ranked: 常用, then 经常打开 by count then recency, then 正在运行, then 最近打开过', () {
    final g = deviceAppGroups(
      const AppList('m1', 'lan', [desktop, safari, notes, HubApp('com.x.Run', 'Run')]),
      null,
      favorites: [const HubApp('com.x.Fav', 'Fav'), notes],
      opened: [
        for (var i = 0; i < 9; i++) opened('com.x.O$i', 'O$i', 1, i),
        opened('com.apple.Safari', 'Safari', 5, 1),
        opened('com.apple.Notes', 'Notes', 9, 1),
        opened('com.x.Big', 'Big', 5, 2),
      ],
      launch: true,
    );
    expect(titles(g), [groupDesk, '常用', '经常打开', '正在运行', '最近打开过']);
    expect(ids(g[1]), ['com.x.Fav', 'com.apple.Notes']);
    // Notes is already under 常用; the most opened first, a tie goes to the latest; at most frequentMax.
    expect(ids(g[2]), ['com.x.Big', 'com.apple.Safari', 'com.x.O8', 'com.x.O7', 'com.x.O6', 'com.x.O5', 'com.x.O4', 'com.x.O3']);
    expect(ids(g[2]).length, frequentMax);
    expect(ids(g[3]), ['com.x.Run']);
    expect(ids(g[4]), ['com.x.O2', 'com.x.O1', 'com.x.O0']);
    // Which rows are not running: a tap starts them.
    expect(g[1].running(const HubApp('com.x.Fav', 'Fav')), isFalse);
    expect(g[1].running(notes), isTrue);
    expect(g[2].running(safari), isTrue);
    expect(g[4].running(const HubApp('com.x.O2', 'O2')), isFalse);
  });

  test('a running app goes by the name it runs under; a stored id-name never shows', () {
    final g = deviceAppGroups(const AppList('m1', 'lan', [safari]), null,
        favorites: [const HubApp('com.apple.Safari', 'com.apple.Safari')], launch: true);
    expect(titles(g), [groupDesk, groupFavorites]);
    expect(g.last.apps.single.name, 'Safari');
  });

  test('a device that cannot start apps by id lists only what runs, still ranked', () {
    final g = deviceAppGroups(
      const AppList('m1', 'lan', [safari, notes]),
      null,
      favorites: [const HubApp('com.x.Fav', 'Fav')],
      opened: [opened('com.x.Mail', 'Mail', 4, 1), opened('com.apple.Notes', 'Notes', 2, 1)],
    );
    expect(titles(g), [groupDesk, '经常打开', '正在运行']);
    expect(ids(g[1]), ['com.apple.Notes']);
    expect(ids(g[2]), ['com.apple.Safari']);
  });

  test('the 终端 entry, terminals, terminal apps under 终端 and screens never join the ranked groups', () {
    final g = deviceAppGroups(
      const AppList('m1', 'lan', [desktop, terminal]),
      terms,
      favorites: [const HubApp(termsEntry, termsEntryName), const HubApp('term:pty:a', 'a'), desktop],
      opened: [opened('com.apple.Terminal', 'Terminal', 3, 1), opened('desktop:2', '桌面 2', 3, 1)],
      launch: true,
    );
    expect(titles(g), ['终端', groupDesk]);
  });

  test('applications off: nothing that is not running is offered', () {
    final g = deviceAppGroups(const AppList('m1', 'lan', [desktop], capabilities: {'applications': false}), null,
        opened: [opened('com.x.Mail', 'Mail', 4, 1)], launch: true);
    expect(titles(g), [groupDesk]);
  });

  test('filter: name contains, any case; empty groups go; titles and not-running marks stay', () {
    final g = deviceAppGroups(const AppList('m1', 'lan', [desktop, safari, notes]), null,
        opened: [opened('com.x.Safe', 'Safe', 1, 1)], launch: true);
    final f = filterAppGroups(g, '  SAF ');
    // 桌面 stays as the title over them, the desktop row filtered out.
    expect(titles(f), [groupDesk, '经常打开', '正在运行']);
    expect(f[0].apps, isEmpty);
    expect(ids(f[2]), ['com.apple.Safari']);
    expect(f[1].running(const HubApp('com.x.Safe', 'Safe')), isFalse);
    expect(filterAppGroups(g, ''), same(g));
    expect(filterAppGroups(g, 'zzz'), isEmpty);
    // A labelled row is found by the title it shows, too.
    final byLabel = filterAppGroups(g, '查文档', shownAs: (a) => a.app == 'com.apple.Notes' ? '查文档' : a.name);
    expect(titles(byLabel), [groupDesk, '正在运行']);
    expect(ids(byLabel.last), ['com.apple.Notes']);
    // Only the desktop found: 桌面 with its row, nothing under it.
    final desk = filterAppGroups(g, '桌面');
    expect(titles(desk), [groupDesk]);
    expect(ids(desk.single), ['desktop:']);
  });

  // ---- 6b: installed apps (plan 2026-12-04-rapp-installed-apps) ----

  test('installed apps not running come last as 其他应用, most recently used first, nothing listed twice', () {
    final g = deviceAppGroups(
      const AppList('m1', 'lan', [desktop, safari]),
      null,
      favorites: [const HubApp('com.x.Fav', 'Fav')],
      opened: [opened('com.x.Mail', 'Mail', 2, 5)],
      installed: const [
        InstalledApp('com.x.Old', 'Old', uses: 50, last: 10),
        InstalledApp('com.apple.Safari', 'Safari', uses: 9, last: 300),
        InstalledApp('com.x.Fav', 'Fav app', uses: 1, last: 1),
        InstalledApp('com.x.Mail', '邮件', uses: 4, last: 200),
        InstalledApp('com.x.Never', 'Never'),
        InstalledApp('com.x.New', 'New', uses: 1, last: 400),
        InstalledApp('com.x.Abc', 'Abc'),
      ],
      launch: true,
    );
    expect(titles(g), [groupDesk, '常用', '经常打开', '正在运行', groupOthers]);
    expect(ids(g[4]), ['com.x.New', 'com.x.Old', 'com.x.Abc', 'com.x.Never']);
    expect(g[4].ranked, isTrue);
    expect(g[4].running(const HubApp('com.x.New', 'New')), isFalse);
    // An app known from the device's own list goes by that name.
    expect(g[2].apps.single.name, '邮件');
    expect(g[1].apps.single.name, 'Fav app');
  });

  test('经常打开: rApp\'s own count first, the system\'s use count breaks a tie', () {
    final g = deviceAppGroups(
      const AppList('m1', 'lan', []),
      null,
      opened: [opened('com.x.A', 'A', 2, 9), opened('com.x.B', 'B', 2, 1), opened('com.x.C', 'C', 3, 1)],
      installed: const [InstalledApp('com.x.B', 'B', uses: 40, last: 1), InstalledApp('com.x.A', 'A', uses: 2, last: 1)],
      launch: true,
    );
    expect(ids(g.firstWhere((x) => x.title == groupFrequent)), ['com.x.C', 'com.x.B', 'com.x.A']);
  });

  test('a device that cannot start apps by id, or has applications off, offers no installed apps', () {
    const installed = [InstalledApp('com.x.New', 'New', uses: 1, last: 400)];
    expect(titles(deviceAppGroups(const AppList('m1', 'lan', [safari]), null, installed: installed)), [groupDesk, '正在运行']);
    expect(
        titles(deviceAppGroups(const AppList('m1', 'lan', [desktop], capabilities: {'applications': false}), null,
            installed: installed, launch: true)),
        [groupDesk]);
    // Not before the device has answered.
    expect(deviceAppGroups(null, null, installed: installed, launch: true), isEmpty);
  });

  test('the filter finds installed apps too', () {
    final g = deviceAppGroups(const AppList('m1', 'lan', [safari]), null,
        installed: const [InstalledApp('com.x.Num', 'Numbers'), InstalledApp('com.x.Key', 'Keynote')], launch: true);
    final f = filterAppGroups(g, 'num');
    expect(titles(f), [groupDesk, groupOthers]);
    expect(ids(f.last), ['com.x.Num']);
    expect(f.last.running(const HubApp('com.x.Num', 'Numbers')), isFalse);
  });
}
