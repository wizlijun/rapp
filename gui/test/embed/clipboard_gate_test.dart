import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/clipboard_gate.dart';

const cmd = 1 << 20;

void main() {
  late DateTime t;
  late ClipboardGate gate;
  void wait(int ms) => t = t.add(Duration(milliseconds: ms));
  setUp(() {
    t = DateTime(2026, 12, 12);
    gate = ClipboardGate(now: () => t);
  });
  void front() {
    gate.activate();
    wait(2000);
  }

  test('a copy made while the window is active is written', () {
    front();
    expect(gate.clip('A'), ClipAction.write);
  });

  test('a change while the window is not active is not written, and not later either', () {
    expect(gate.clip('A'), ClipAction.none);
    front();
    gate.deactivate();
    wait(2000);
    expect(gate.clip('B'), ClipAction.none);
    gate.activate();
    expect(gate.active, isTrue);
  });

  test('what arrives right after activation was not the person here, unless they pressed copy', () {
    gate.activate();
    wait(100);
    expect(gate.clip('queued'), ClipAction.none);
    gate.key(8, cmd);
    wait(100);
    expect(gate.clip('mine'), ClipAction.write);
  });

  test('copy, then leave before the answer arrives: still written', () {
    front();
    gate.key(8, cmd);
    wait(200);
    gate.deactivate();
    wait(300);
    expect(gate.clip('A'), ClipAction.write);
    // Only the one answer to that copy.
    expect(gate.clip('B'), ClipAction.none);
  });

  test('leaving without a copy key writes nothing, however soon', () {
    front();
    gate.deactivate();
    wait(100);
    expect(gate.clip('A'), ClipAction.none);
  });

  test('too long a text is not written; files and images neither', () {
    front();
    expect(gate.clip('x', truncated: true), ClipAction.tooLong);
    expect(gate.clip(null), ClipAction.none);
  });

  test('paste pushes this device\'s text', () {
    front();
    expect(gate.readsLocal(), isTrue);
    expect(gate.paste('local'), PasteStep.push);
  });

  test('copy and paste inside the remote stays the remote\'s own', () {
    front();
    gate.clip('A');
    expect(gate.paste('A'), PasteStep.key);
    // Something else copied on this device since (inside rApp): that is the last copy.
    expect(gate.paste('mine'), PasteStep.push);
  });

  test('paste right after copy, before the answer, is the remote\'s own', () {
    front();
    gate.key(8, cmd);
    wait(100);
    expect(gate.readsLocal(), isFalse);
    wait(2000);
    expect(gate.readsLocal(), isTrue);
    gate.key(7, cmd);
    expect(gate.readsLocal(), isFalse);
  });

  /// The remote copies, and this clipboard's change mark is [mark] once the copy has been dealt with.
  ClipAction copied(String? text, Object mark) {
    final action = gate.clip(text);
    gate.mark(mark);
    return action;
  }

  void leaveAndReturn() {
    gate.deactivate();
    wait(2000);
    front();
  }

  test('an image copied in the remote is pasted by the remote, without reading this device', () {
    front();
    copied(null, 1);
    expect(gate.readsLocal(1), isFalse);
    expect(gate.paste('old', mark: 1), PasteStep.key);
  });

  test('image or password copied there, away, back: still the remote\'s own', () {
    front();
    copied(null, 1);
    leaveAndReturn();
    expect(gate.readsLocal(1), isFalse);
    expect(gate.paste('old', mark: 1), PasteStep.key);
    // Even this device's secret is not looked at: it is the older one.
    expect(gate.paste(null, concealed: true, mark: 1), PasteStep.key);
  });

  test('image copied there, then text copied here: this device\'s goes', () {
    front();
    copied(null, 1);
    gate.deactivate();
    front();
    expect(gate.readsLocal(2), isTrue);
    expect(gate.paste('newer', mark: 2), PasteStep.push);
  });

  test('a program\'s change does not erase that the person copied an image there', () {
    front();
    copied(null, 1);
    gate.deactivate();
    wait(2000);
    gate.clip('program'); // nobody watching
    front();
    expect(gate.paste('old', mark: 1), PasteStep.key);
  });

  test('without a change mark this device\'s text goes', () {
    front();
    gate.clip(null);
    expect(gate.readsLocal(null), isTrue);
    expect(gate.paste('local'), PasteStep.push);
  });

  test('a copy key counts only while this clipboard has not changed', () {
    front();
    gate.key(8, cmd);
    gate.keyMark(1);
    wait(100);
    expect(gate.readsLocal(1), isFalse);
    expect(gate.readsLocal(2), isTrue);
    expect(gate.paste('newer', mark: 2), PasteStep.push);
  });

  test('a right click gives the remote this device\'s text once per copy made here', () {
    front();
    expect(gate.wantsSync(1), isTrue);
    expect(gate.paste('local', mark: 1), PasteStep.push);
    gate.synced(1);
    expect(gate.wantsSync(1), isFalse);
    expect(gate.wantsSync(2), isTrue);
    // After a copy there, this device's clipboard is the older one.
    copied(null, 2);
    expect(gate.wantsSync(2), isFalse);
    expect(gate.wantsSync(3), isTrue);
  });

  test('after being away, paste puts back what the person copied', () {
    front();
    copied('A', 1);
    gate.deactivate();
    wait(2000);
    gate.clip('B'); // a program, nobody watching
    gate.activate();
    wait(2000);
    expect(gate.readsLocal(1), isTrue);
    expect(gate.paste('A', mark: 1), PasteStep.push);
  });

  test('nothing to push: the key alone; secrets and over-long text: nothing at all', () {
    front();
    expect(gate.paste(null), PasteStep.key);
    expect(gate.paste(''), PasteStep.key);
    expect(gate.paste('pw', concealed: true), PasteStep.secret);
    expect(gate.paste('x' * (1 << 20)), PasteStep.push);
    expect(gate.paste('é' * (1 << 19) + 'x'), PasteStep.tooLong);
  });

  test('a detached window without focus reports: input on it shows someone is there', () {
    gate.touched();
    wait(500);
    expect(gate.clip('A'), ClipAction.write);
    wait(5000);
    expect(gate.clip('B'), ClipAction.none);
  });

  test('which keys are paste', () {
    expect(isPasteKey(9, cmd), isTrue);
    expect(isPasteKey(9, cmd | 1 << 17), isFalse);
    expect(isPasteKey(9, 0), isFalse);
    expect(isPasteKey(8, cmd), isFalse);
  });
}
