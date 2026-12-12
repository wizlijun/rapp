import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/clip_sync.dart';

const cmd = clipCommand, ctrl = clipControl, shift = clipShift, opt = clipOption;

void main() {
  late int now;
  late ClipSync sync;
  setUp(() {
    now = 0;
    sync = ClipSync(nowMs: () => now);
  });

  /// Active for a while, so a change is the person's.
  void inUse() {
    sync.setActive(true);
    now += 1000;
  }

  /// A copy made there, written (or not) here, leaving this device's clipboard at [stamp].
  RemoteCopyStep copyThere(String? text, Object? stamp, {bool truncated = false}) {
    final r = sync.remoteCopy(text: text, truncated: truncated);
    sync.settled(r.ticket, stamp);
    return r.step;
  }

  group('keys', () {
    test('copy: ⌘C ⌘X everywhere, ⌃ only on Windows, never with ⌥', () {
      for (final k in ClipKeys.values) {
        expect(isCopyChord(8, cmd, k), isTrue);
        expect(isCopyChord(7, cmd, k), isTrue);
        expect(isCopyChord(8, cmd | shift, k), isTrue);
        expect(isCopyChord(8, cmd | opt, k), isFalse);
        expect(isCopyChord(8, 0, k), isFalse);
        expect(isCopyChord(9, cmd, k), isFalse);
      }
      expect(isCopyChord(8, ctrl, ClipKeys.windows), isTrue);
      expect(isCopyChord(8, ctrl, ClipKeys.mac), isFalse);
      expect(isCopyChord(8, ctrl, ClipKeys.linux), isFalse);
    });

    test('paste: ⌘V and its ⇧ / ⌥ forms on a Mac; ⌃V and ⇧Insert on Windows; ⇧Insert on Linux', () {
      expect(isPasteChord(9, cmd, ClipKeys.mac), isTrue);
      expect(isPasteChord(9, cmd | shift | opt, ClipKeys.mac), isTrue);
      expect(isPasteChord(9, ctrl, ClipKeys.mac), isFalse);
      expect(isPasteChord(9, cmd | ctrl, ClipKeys.mac), isFalse);
      expect(isPasteChord(114, shift, ClipKeys.mac), isFalse);
      expect(isPasteChord(9, ctrl, ClipKeys.windows), isTrue);
      expect(isPasteChord(9, cmd | shift, ClipKeys.windows), isTrue);
      expect(isPasteChord(9, ctrl | opt, ClipKeys.windows), isFalse, reason: 'AltGr+V types a character');
      expect(isPasteChord(114, shift, ClipKeys.windows), isTrue);
      expect(isPasteChord(114, shift, ClipKeys.linux), isTrue);
      expect(isPasteChord(9, ctrl, ClipKeys.linux), isFalse, reason: '⌃ is Super there');
      expect(isPasteChord(9, cmd | shift, ClipKeys.linux), isTrue);
      expect(isPasteChord(9, 0, ClipKeys.mac), isFalse);
    });

    test('an older host pastes only plain ⌘V itself (⌃V on Windows)', () {
      expect(isPlainPaste(9, cmd, ClipKeys.mac), isTrue);
      expect(isPlainPaste(9, cmd | shift, ClipKeys.mac), isFalse);
      expect(isPlainPaste(9, ctrl, ClipKeys.windows), isTrue);
      expect(isPlainPaste(9, ctrl, ClipKeys.linux), isFalse);
      expect(isPlainPaste(114, shift, ClipKeys.windows), isFalse);
    });
  });

  group('copies made there', () {
    test('#2 in use: the text is written here', () {
      inUse();
      expect(copyThere('A', 1), RemoteCopyStep.write);
    });

    test('#5 #7 not in use: nothing here, and nothing later when it comes back (R4)', () {
      expect(sync.remoteCopy(text: 'B').step, RemoteCopyStep.ignore);
      inUse();
      sync.setActive(false);
      now += 5000;
      expect(sync.remoteCopy(text: 'B').step, RemoteCopyStep.ignore);
      sync.setActive(true);
      expect(sync.plan(9), const PasteRead(), reason: 'B is nowhere in what a paste knows');
    });

    test('#6 in use and untouched, a program\'s change counts (decided A)', () {
      inUse();
      now += 60000;
      expect(sync.remoteCopy(text: 'P').step, RemoteCopyStep.write);
    });

    test('#4 a change arriving just after switching to it happened before: not written', () {
      sync.setActive(true);
      now += 300;
      expect(sync.remoteCopy(text: 'old').step, RemoteCopyStep.ignore);
      now += 300;
      expect(sync.remoteCopy(text: 'new').step, RemoteCopyStep.write);
    });

    test('a copy key right after switching to it makes the next change the person\'s', () {
      sync.setActive(true);
      now += 100;
      sync.copyKey();
      now += 100;
      expect(sync.remoteCopy(text: 'A').step, RemoteCopyStep.write);
    });

    test('copy, then leave at once: the late change is still the person\'s; not later, not without the key', () {
      inUse();
      sync.copyKey();
      now += 200;
      sync.setActive(false);
      now += 500;
      expect(sync.remoteCopy(text: 'A').step, RemoteCopyStep.write);
      inUse();
      sync.copyKey();
      now += 200;
      sync.setActive(false);
      now += 1500;
      expect(sync.remoteCopy(text: 'B').step, RemoteCopyStep.ignore);
      inUse();
      sync.setActive(false);
      now += 100;
      expect(sync.remoteCopy(text: 'C').step, RemoteCopyStep.ignore);
    });

    test('#16 an image, files or a password not sent: kept there, nothing written here', () {
      inUse();
      expect(copyThere(null, 1), RemoteCopyStep.keep);
    });

    test('#17 text cut by the host or over 1 MB: not written, said', () {
      inUse();
      expect(copyThere('x', 1, truncated: true), RemoteCopyStep.tooLong);
      expect(copyThere('x' * (clipTextLimit + 1), 1), RemoteCopyStep.tooLong);
      expect(copyThere('x' * clipTextLimit, 1), RemoteCopyStep.write);
    });
  });

  group('pastes there', () {
    test('#1 nothing copied there: this device\'s clipboard is read and its text goes', () {
      inUse();
      expect(sync.plan(1), const PasteRead());
      expect(sync.withLocal(text: 'L'), const PastePush('L'));
    });

    test('#3 #12 copied there, pasted there: the key alone', () {
      inUse();
      copyThere('A', 2);
      expect(sync.plan(2), const PasteKey());
    });

    test('copied there a moment ago, its change not here yet: the key alone, without reading here', () {
      inUse();
      sync.copyKey();
      now += 300;
      expect(sync.plan(5), const PasteKey());
      now += 1300;
      expect(sync.plan(5), const PasteRead());
    });

    test('#13 a program replaced a copied text while away: the person\'s text is put back', () {
      inUse();
      copyThere('A', 2);
      sync.setActive(false);
      now += 5000;
      expect(sync.remoteCopy(text: 'B').step, RemoteCopyStep.ignore);
      inUse();
      expect(sync.plan(2), const PastePush('A'));
      sync.pushed('A', 2);
      expect(sync.plan(2), const PasteKey());
    });

    test('#13 for an image there it cannot be put back: the key alone', () {
      inUse();
      copyThere(null, 2);
      sync.setActive(false);
      now += 5000;
      sync.remoteCopy(text: 'B');
      inUse();
      expect(sync.plan(2), const PasteKey());
    });

    test('new 1 / new 2: an image or a password copied there, away and back: still the key alone', () {
      inUse();
      copyThere(null, 7);
      sync.setActive(false);
      now += 60000;
      inUse();
      expect(sync.plan(7), const PasteKey());
    });

    test('new 3: an image there, then text copied here: the text goes', () {
      inUse();
      copyThere(null, 7);
      sync.setActive(false);
      now += 2000;
      inUse();
      expect(sync.plan(8), const PasteRead());
      expect(sync.withLocal(text: 'here', other: false), const PastePush('here'));
    });

    test('the same text there and here: the key alone', () {
      inUse();
      copyThere('A', 2);
      expect(sync.plan(3), const PasteRead());
      expect(sync.withLocal(text: 'A'), const PasteKey());
    });

    test('a pushed text stays there: the next paste is the key alone until something is copied here', () {
      inUse();
      expect(sync.plan(4), const PasteRead());
      expect(sync.withLocal(text: 'L'), const PastePush('L'));
      sync.pushed('L', 4);
      expect(sync.plan(4), const PasteKey());
      expect(sync.plan(5), const PasteRead());
    });

    test('#15 a password here is refused', () {
      inUse();
      expect(sync.withLocal(text: 'pw', concealed: true), const PasteRefuse(pasteSecretWhy));
    });

    test('#16 an image or files here: refused, the remote\'s own is not pasted in their place', () {
      inUse();
      expect(sync.withLocal(other: true), const PasteRefuse(pasteNotTextWhy));
      expect(sync.withLocal(text: 'caption', other: true), const PastePush('caption'), reason: 'rich text goes as text');
    });

    test('an empty clipboard here: the key alone', () {
      inUse();
      expect(sync.withLocal(), const PasteKey());
    });

    test('#17 over 1 MB here: refused', () {
      inUse();
      expect(sync.withLocal(text: 'x' * (clipTextLimit + 1)), const PasteRefuse(pasteTooLongWhy));
    });

    test('an unknown stamp counts as changed', () {
      inUse();
      copyThere('A', null);
      expect(sync.plan(null), const PasteRead());
    });

    test('a paste while the copy is still being written here reads this device', () {
      inUse();
      sync.remoteCopy(text: 'A');
      expect(sync.plan(1), const PasteRead());
    });

    test('a settle of an older copy does not mark the newer one', () {
      inUse();
      final a = sync.remoteCopy(text: 'A');
      final b = sync.remoteCopy(text: 'B');
      sync.settled(a.ticket, 1);
      expect(sync.plan(1), const PasteRead());
      sync.settled(b.ticket, 2);
      expect(sync.plan(2), const PasteKey());
    });
  });
}
