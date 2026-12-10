import 'dart:async';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/term_files.dart';
import 'package:rapp/term/term_model.dart';

import 'term_model_test.dart' show scr;

TermFile tf(String writing, {String? addr}) =>
    TermFile(addr: addr ?? 'rapp://111/t/$writing', path: '/w/$writing', size: 3, seen: [writing]);

void main() {
  late TermModel model;
  late TermFiles files;
  late int asks;

  /// What each ask answers, and whether the screen was looked at for it.
  late Future<List<TermFile>?> Function() answer;
  late bool looked;
  var opens = false;
  Future<FileList?> ask() {
    asks++;
    return answer().then((l) => l == null ? null : FileList(l, looked: looked, opens: opens));
  }

  void show(List<String> rows, {Set<int> wrapped = const {}}) => model.apply(scr(rows, wrapped: wrapped));

  /// Runs [body] over a terminal that shows [rows] and was just come to, with [asks] counting from there.
  void on(List<String> rows, void Function(FakeAsync a) body, {bool active = true}) => fakeAsync((a) {
        show(rows);
        files = TermFiles(model: model, ask: ask);
        files.active = active;
        a.flushMicrotasks();
        body(a);
        files.dispose();
        expect(a.pendingTimers, isEmpty);
      });

  setUp(() {
    model = TermModel()..expect('%1');
    asks = 0;
    looked = true;
    opens = false;
    answer = () async => const [];
  });

  test('asks_when_it_comes_into_view', () {
    answer = () async => [tf('docs/a.md'), const TermFile(addr: 'x', path: '/w/off-screen.md')];
    on(['see docs/a.md'], (a) {
      expect(asks, 1);
      expect(files.files, [tf('docs/a.md')]);
      files.active = false;
      files.active = true;
      a.flushMicrotasks();
      expect(asks, 2);
    });
  });

  test('keeps whether the device opens files, as the last answer said', () {
    opens = true;
    on(['see docs/a.md'], (a) {
      expect(files.opens, isTrue);
      answer = () async => throw StateError('offline');
      files.askNow();
      a.flushMicrotasks();
      expect(files.opens, isTrue);
      // Told without a look at the screen too.
      answer = () async => const [];
      (opens, looked) = (false, false);
      files.askNow();
      a.flushMicrotasks();
      expect(files.opens, isFalse);
    });
    on(['see docs/a.md'], (a) => expect(files.opens, isNull), active: false);
  });

  test('a_terminal_with_no_screen_yet_waits_for_it', () => fakeAsync((a) {
        files = TermFiles(model: model, ask: ask)..active = true;
        a.elapse(const Duration(seconds: 20));
        expect(asks, 0);
        show(['see docs/a.md']);
        a.flushMicrotasks();
        expect(asks, 1);
        files.dispose();
      }));

  test('a_new_path_is_asked_for_after_400_ms', () {
    on(['hello'], (a) {
      expect(asks, 1);
      answer = () async => [tf('docs/a.md')];
      var told = 0;
      files.addListener(() => told++);
      show(['hello', 'wrote docs/a.md:12.']);
      a.elapse(const Duration(milliseconds: 399));
      expect(asks, 1);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, 2);
      expect(files.files.single.path, '/w/docs/a.md');
      expect(told, 1);
    });
  });

  test('a_path_over_two_rows_is_one', () {
    on(['hello'], (a) {
      answer = () async => [tf('docs/long.md')];
      show(['see docs/lo', 'ng.md'], wrapped: {0});
      a.elapse(const Duration(seconds: 1));
      expect(asks, 2);
      // All of it is known: nothing to look for later.
      show(['see docs/lo', 'ng.md x'], wrapped: {0});
      a.elapse(const Duration(seconds: 30));
      expect(asks, 2);
    });
  });

  test('a_spinner_does_not_ask_again', () {
    // Neither the file that is there, nor the one that is not, nor the numbers that count up.
    answer = () async => [tf('docs/a.md')];
    on(['docs/a.md docs/none.md'], (a) {
      for (var i = 0; i < 50; i++) {
        show(['docs/a.md docs/none.md', '${r'|/-\'[i % 4]} ${i / 10}k/200k $i/50 ${i}MB/s']);
        a.elapse(const Duration(milliseconds: 100));
      }
      expect(asks, 1);
    });
  });

  test('asks_while_the_screen_keeps_changing', () {
    on(['hello'], (a) {
      for (var i = 0; i < 4; i++) {
        show(['src/a$i.rs']);
        a.elapse(const Duration(milliseconds: 100));
      }
      expect(asks, 2);
    });
  });

  test('a_busy_log_is_asked_for_after_gaps_that_grow', () {
    on(['hello'], (a) {
      final at = <int>[];
      answer = () async {
        at.add(a.elapsed.inMilliseconds);
        return const [];
      };
      for (var i = 0; i < 600; i++) {
        show(['log/$i.txt']);
        a.elapse(const Duration(milliseconds: 100));
      }
      expect(at, [400, 2400, 7400, 17400, 27400, 37400, 47400, 57400]);
    });
  });

  test('a_path_that_came_during_the_gap_is_found_after_it', () {
    on(['hello'], (a) {
      show(['docs/a.md']);
      a.elapse(const Duration(milliseconds: 400));
      expect(asks, 2);
      a.elapse(const Duration(milliseconds: 100));
      answer = () async => [tf('docs/b.md')];
      show(['docs/a.md docs/b.md']);
      // The screen stands still from here.
      a.elapse(const Duration(milliseconds: 1899));
      expect(asks, 2);
      a.elapse(const Duration(milliseconds: 1));
      expect((asks, files.files.single.path), (3, '/w/docs/b.md'));
      a.elapse(const Duration(minutes: 1));
      expect(asks, 3);
    });
  });

  /// Paths that keep coming until the next ask is 10 seconds away, with one that waits for it.
  void busy(FakeAsync a) {
    for (final (i, ms) in [400, 2000, 5000, 100].indexed) {
      show(['log/$i.txt']);
      a.elapse(Duration(milliseconds: ms));
    }
    expect(asks, 4);
  }

  test('ten_quiet_seconds_start_the_gaps_over', () {
    on(['hello'], (a) {
      busy(a);
      a.elapse(const Duration(milliseconds: 9899));
      expect(asks, 4);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, 5);
      // One that comes a little sooner still waits.
      a.elapse(const Duration(milliseconds: 9500));
      show(['docs/a.md']);
      a.elapse(const Duration(milliseconds: 499));
      expect(asks, 5);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, 6);
      a.elapse(const Duration(seconds: 10));
      show(['docs/b.md']);
      a.elapse(const Duration(milliseconds: 400));
      expect(asks, 7);
      show(['docs/c.md']);
      a.elapse(const Duration(milliseconds: 1999));
      expect(asks, 7);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, 8);
    });
  });

  test('a_tap_or_coming_into_view_starts_the_gaps_over', () {
    on(['hello'], (a) {
      busy(a);
      files.active = false;
      files.active = true;
      a.flushMicrotasks();
      expect(asks, 5);
      show(['docs/a.md']);
      a.elapse(const Duration(milliseconds: 400));
      expect(asks, 6);
    });
    for (final fresh in [false, true]) {
      asks = 0;
      model = TermModel()..expect('%1');
      on(['hello'], (a) {
        busy(a);
        if (!fresh) a.elapse(const Duration(seconds: 3));
        files.meant('x');
        a.flushMicrotasks();
        // A tap after a fresh answer asks for nothing itself; what waits for the gap no longer does.
        expect(asks, fresh ? 4 : 5);
        a.elapse(const Duration(milliseconds: 300));
        expect(asks, 5);
        show(['docs/a.md']);
        a.elapse(Duration(milliseconds: fresh ? 2000 : 400));
        expect(asks, 6);
      });
    }
  });

  test('after_an_ask_for_the_same_paths_a_new_one_waits_2_seconds', () {
    on(['will write docs/a.md'], (a) {
      a.elapse(const Duration(seconds: 10));
      show(['will write docs/a.md', 'x']);
      a.flushMicrotasks();
      expect(asks, 2);
      show(['will write docs/a.md', 'docs/b.md']);
      a.elapse(const Duration(milliseconds: 1999));
      expect(asks, 2);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, 3);
    });
  });

  test('a_file_made_later_is_found', () {
    on(['will write docs/a.md'], (a) {
      expect(files.files, isEmpty);
      answer = () async => [tf('docs/a.md')];
      a.elapse(const Duration(seconds: 30));
      expect(asks, 1, reason: 'the screen stood still');
      show(['will write docs/a.md', 'done']);
      a.flushMicrotasks();
      expect(asks, 2);
      expect(files.files, hasLength(1));
    });
  });

  test('what_is_not_found_is_asked_for_every_10_seconds_at_most', () {
    on(['will write docs/a.md'], (a) {
      a.elapse(const Duration(seconds: 2));
      show(['will write docs/a.md', 'x']);
      a.elapse(const Duration(milliseconds: 7999));
      expect(asks, 1);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, 2);
      a.elapse(const Duration(seconds: 30));
      expect(asks, 2);
    });
  });

  test('not_active_never_asks', () {
    on(['docs/a.md'], active: false, (a) {
      show(['docs/b.md']);
      a.elapse(const Duration(seconds: 30));
      expect(asks, 0);
      files.active = true;
      a.flushMicrotasks();
      show(['docs/c.md']);
      files.active = false;
      a.elapse(const Duration(seconds: 30));
      expect(asks, 1);
    });
  });

  test('an_old_device_is_asked_once', () {
    answer = () async => null;
    on(['docs/a.md'], (a) {
      for (var i = 0; i < 5; i++) {
        show(['docs/b$i.md']);
        a.elapse(const Duration(seconds: 11));
      }
      files.active = false;
      files.active = true;
      a.flushMicrotasks();
      expect(asks, 1);
      expect(files.files, isEmpty);
    });
  });

  test('a_failure_keeps_the_files', () {
    answer = () async => [tf('docs/a.md')];
    on(['docs/a.md'], (a) {
      answer = () => Future.error('offline');
      show(['docs/a.md docs/b.md']);
      a.elapse(const Duration(milliseconds: 400));
      expect(asks, 2);
      expect(files.files, [tf('docs/a.md')]);
      // Not before 10 seconds are over, whatever comes up; then what was not answered is asked for again.
      answer = () async => [tf('docs/a.md'), tf('docs/b.md')];
      show(['docs/a.md docs/b.md docs/c.md']);
      files.active = false;
      files.active = true;
      a.elapse(const Duration(milliseconds: 9999));
      expect(asks, 2);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, 3);
      expect(files.files, hasLength(2));
    });
  });

  test('one_ask_at_a_time', () {
    late Completer<List<TermFile>?> first;
    answer = () => (first = Completer()).future;
    on(['docs/a.md'], (a) {
      show(['docs/b.md']);
      a.elapse(const Duration(seconds: 20));
      expect(asks, 1);
      answer = () async => [tf('docs/b.md')];
      first.complete([tf('docs/a.md')]);
      a.elapse(const Duration(milliseconds: 400));
      expect(asks, 2);
      expect(files.files, unorderedEquals([tf('docs/a.md'), tf('docs/b.md')]));
    });
  });

  test('ask_now_waits_for_the_one_on_its_way_and_tells_all_files', () {
    late Completer<List<TermFile>?> first;
    answer = () => (first = Completer()).future;
    on(['docs/a.md'], (a) {
      List<TermFile>? got;
      files.askNow().then((l) => got = l?.items);
      a.flushMicrotasks();
      expect(asks, 1);
      const off = TermFile(addr: 'x', path: '/w/off-screen.md');
      answer = () async => [tf('docs/a.md'), off];
      first.complete(const []);
      a.flushMicrotasks();
      expect(asks, 2);
      expect(got, [tf('docs/a.md'), off]);
      expect(files.files, [tf('docs/a.md')]);
    });
  });

  test('a_writing_that_scrolled_off_keeps_its_file', () {
    answer = () async => [tf('docs/a.md')];
    on(['docs/a.md'], (a) {
      answer = () async => [const TermFile(addr: 'rapp://111/t/docs/a.md', path: '/w/docs/a.md', size: 9), tf('docs/b.md')];
      show(['docs/b.md']);
      a.elapse(const Duration(milliseconds: 400));
      expect(asks, 2);
      // What is newly known of it counts.
      expect(files.files.firstWhere((f) => f.path == '/w/docs/a.md').size, 9);
      expect(files.files, hasLength(2));
      // The same writing, another file: the newest answer wins.
      answer = () async => [tf('docs/a.md', addr: 'other'), tf('docs/c.md')];
      show(['docs/a.md docs/c.md']);
      a.elapse(const Duration(seconds: 2));
      expect(asks, 3);
      expect([for (final f in files.files) if (f.seen.contains('docs/a.md')) f.addr], ['other']);
    });
  });

  test('a_writing_that_is_still_there_and_no_file_any_more_loses_its_link', () {
    answer = () async => [tf('docs/a.md'), tf('docs/b.md')];
    on(['docs/a.md docs/b.md'], (a) {
      answer = () async => [tf('docs/b.md'), tf('docs/c.md')];
      show(['docs/a.md docs/b.md docs/c.md']);
      a.elapse(const Duration(milliseconds: 400));
      expect(files.files, unorderedEquals([tf('docs/b.md'), tf('docs/c.md')]));
    });
  });

  test('at_most_500_writings_the_oldest_go_first', () {
    on(['hello'], (a) {
      for (var i = 0; i < 11; i++) {
        final now = [for (var k = 0; k < 50; k++) 'd$i/f$k.md'];
        answer = () async => [for (final w in now) tf(w)];
        show(now);
        a.elapse(const Duration(seconds: 10));
      }
      final seen = {for (final f in files.files) ...f.seen};
      expect(seen, hasLength(500));
      expect((seen.contains('d0/f0.md'), seen.contains('d1/f0.md'), seen.contains('d10/f49.md')), (false, true, true));
    });
  });

  test('after_failures_the_waits_grow', () {
    answer = () => Future.error('offline');
    on(['docs/a.md'], (a) {
      for (final s in [10, 20, 40, 80, 160, 300, 300]) {
        final was = asks;
        a.elapse(Duration(seconds: s - 1));
        expect(asks, was, reason: '$s');
        a.elapse(const Duration(seconds: 1));
        expect(asks, was + 1, reason: '$s');
      }
      // Something else that changes is no reason to hurry.
      var was = asks;
      show(['docs/a.md', 'x']);
      a.elapse(const Duration(seconds: 100));
      expect(asks, was);
      // A new path is, and the waits start over.
      show(['docs/a.md', 'docs/b.md']);
      a.flushMicrotasks();
      expect(asks, ++was);
      a.elapse(const Duration(seconds: 10));
      expect(asks, ++was);
      // One that comes right after a try waits for its 10 seconds.
      show(['docs/c.md']);
      a.elapse(const Duration(milliseconds: 9999));
      expect(asks, was);
      a.elapse(const Duration(milliseconds: 1));
      expect(asks, ++was);
      // So do they after an answer.
      answer = () async => const [];
      a.elapse(const Duration(seconds: 10));
      expect(asks, ++was);
      answer = () => Future.error('offline');
      show(['docs/d.md']);
      a.elapse(const Duration(seconds: 2));
      expect(asks, ++was);
      a.elapse(const Duration(seconds: 10));
      expect(asks, ++was);
    });
  });

  test('coming_into_view_again_starts_the_waits_over', () {
    answer = () => Future.error('offline');
    on(['docs/a.md'], (a) {
      // 10, 20, 40, 80 s: the next one would be 160 s away.
      a.elapse(const Duration(seconds: 150));
      expect(asks, 5);
      a.elapse(const Duration(seconds: 5));
      files.active = false;
      a.elapse(const Duration(seconds: 60));
      expect(asks, 5);
      files.active = true;
      a.flushMicrotasks();
      expect(asks, 6, reason: 'at once, the last try is long ago');
      a.elapse(const Duration(seconds: 10));
      expect(asks, 7, reason: 'and the waits are short again');
      // Right after a try it still waits for its 10 seconds.
      a.elapse(const Duration(seconds: 1));
      files.active = false;
      files.active = true;
      answer = () async => [tf('docs/a.md')];
      a.elapse(const Duration(milliseconds: 8999));
      expect((asks, files.files.length), (7, 0));
      a.elapse(const Duration(milliseconds: 1));
      expect((asks, files.files.length), (8, 1));
    });
  });

  test('coming_into_view_again_starts_them_over_for_known_paths_too', () {
    on(['docs/a.md'], (a) {
      answer = () => Future.error('offline');
      show(['docs/a.md', 'x']);
      a.elapse(const Duration(seconds: 10 + 10 + 20 + 40));
      expect(asks, 5);
      files.active = false;
      files.active = true;
      a.elapse(const Duration(seconds: 10));
      expect(asks, 6);
      a.elapse(const Duration(seconds: 10));
      expect(asks, 7);
    });
  });

  test('a_screen_that_was_not_looked_at_keeps_its_links_and_is_asked_for_again', () {
    answer = () async => [tf('docs/a.md')];
    on(['docs/a.md docs/b.md'], (a) {
      expect(files.files, [tf('docs/a.md')]);
      looked = false;
      answer = () async => const [];
      show(['docs/a.md docs/b.md docs/c.md']);
      a.elapse(const Duration(milliseconds: 400));
      expect((asks, files.files.length), (2, 1));
      // The screen stands still, and the waits are those after failures.
      for (final s in [10, 20, 40]) {
        final was = asks;
        a.elapse(Duration(milliseconds: s * 1000 - 1));
        expect(asks, was, reason: '$s');
        a.elapse(const Duration(milliseconds: 1));
        expect((asks, files.files.length), (was + 1, 1), reason: '$s');
      }
      looked = true;
      answer = () async => [tf('docs/a.md'), tf('docs/c.md')];
      a.elapse(const Duration(seconds: 80));
      expect((asks, files.files.length), (6, 2));
      a.elapse(const Duration(minutes: 10));
      expect(asks, 6);
    });
  });

  test('nor does one that was not looked at when it came into view lose them', () {
    answer = () async => [tf('docs/a.md')];
    on(['docs/a.md'], (a) {
      looked = false;
      answer = () async => const [];
      files.active = false;
      files.active = true;
      a.flushMicrotasks();
      expect((asks, files.files.length), (2, 1));
      looked = true;
      a.elapse(const Duration(seconds: 10));
      expect((asks, files.files.length), (3, 0), reason: 'now it is known that it is gone');
    });
  });

  test('a_screen_without_paths_is_not_asked_again_after_a_failure', () {
    answer = () => Future.error('offline');
    on(['hello'], (a) {
      a.elapse(const Duration(hours: 1));
      expect(asks, 1);
    });
  });

  group('a tap', () {
    /// What [written] means, once that is known, and when.
    (TermFile?, int)? meant;
    void tap(FakeAsync a, String written) {
      meant = null;
      final from = a.elapsed;
      files.meant(written).then((f) => meant = (f, (a.elapsed - from).inMilliseconds));
      a.flushMicrotasks();
    }

    Future<List<TermFile>?> after(int ms, List<TermFile>? l) => Future.delayed(Duration(milliseconds: ms), () => l);

    test('a_tap_takes_the_file_the_writing_means_now', () {
      answer = () async => [tf('docs/a.md')];
      on(['docs/a.md'], (a) {
        a.elapse(const Duration(seconds: 2));
        tap(a, 'docs/a.md');
        expect((asks, meant!.$1!.addr), (1, 'rapp://111/t/docs/a.md'), reason: 'the answer is fresh');
        a.elapse(const Duration(milliseconds: 1));
        answer = () => after(1000, [tf('docs/a.md', addr: 'other')]);
        tap(a, 'docs/a.md');
        expect((asks, meant), (2, null));
        a.elapse(const Duration(seconds: 1));
        expect((meant!.$1!.addr, meant!.$2), ('other', 1000));
      });
    });

    test('without an answer in time nothing new is known', () {
      answer = () async => [tf('docs/a.md')];
      on(['docs/a.md'], (a) {
        a.elapse(const Duration(seconds: 5));
        answer = () => Future.error('offline');
        tap(a, 'docs/a.md');
        expect(meant, (null, 0));
        answer = () => after(1600, [tf('docs/a.md', addr: 'other')]);
        tap(a, 'docs/a.md');
        a.elapse(const Duration(milliseconds: 1499));
        expect(meant, isNull);
        a.elapse(const Duration(milliseconds: 1));
        expect(meant, (null, 1500));
        a.elapse(const Duration(seconds: 1));
      });
    });

    test('nor when the screen was not looked at', () {
      answer = () async => [tf('docs/a.md')];
      on(['docs/a.md'], (a) {
        a.elapse(const Duration(seconds: 5));
        looked = false;
        tap(a, 'docs/a.md');
        expect((asks, meant), (2, (null, 0)));
      });
    });

    test('one on its way counts when it began in the last 2 seconds', () {
      answer = () => after(3000, [tf('docs/a.md')]);
      on(['docs/a.md'], (a) {
        a.elapse(const Duration(seconds: 2));
        tap(a, 'docs/a.md');
        a.elapse(const Duration(seconds: 1));
        expect((asks, meant!.$2), (1, 1000));
      });
    });

    test('an older one is followed by another, in the same time', () {
      answer = () => after(3000, [tf('docs/a.md')]);
      on(['docs/a.md'], (a) {
        a.elapse(const Duration(milliseconds: 2500));
        answer = () => after(900, [tf('docs/a.md', addr: 'other')]);
        tap(a, 'docs/a.md');
        a.elapse(const Duration(milliseconds: 500));
        expect((asks, meant), (2, null));
        a.elapse(const Duration(milliseconds: 900));
        expect((meant!.$1!.addr, meant!.$2), ('other', 1400));
      });
    });

    test('once the time is over no other follows', () {
      answer = () => after(6000, [tf('docs/a.md')]);
      on(['docs/a.md'], (a) {
        a.elapse(const Duration(seconds: 3));
        tap(a, 'docs/a.md');
        a.elapse(const Duration(seconds: 10));
        expect((asks, meant), (1, (null, 1500)));
      });
    });
  });

  test('a_folder_on_the_list_stays_a_folder', () {
    answer = () async => [const TermFile(addr: 'rapp://111/t/docs', path: '/w/docs', seen: ['docs/'], dir: true)];
    on(['see docs/'], (a) {
      expect(files.files, const [TermFile(addr: 'rapp://111/t/docs', path: '/w/docs', seen: ['docs/'], dir: true)]);
    });
  });

  test('an_answer_after_dispose_is_dropped', () => fakeAsync((a) {
        final late = Completer<FileList?>();
        show(['docs/a.md']);
        files = TermFiles(model: model, ask: () => late.future)..active = true;
        files.dispose();
        late.complete(FileList([tf('docs/a.md')]));
        a.flushMicrotasks();
        show(['docs/b.md']);
        expect(a.pendingTimers, isEmpty);
      }));
}
