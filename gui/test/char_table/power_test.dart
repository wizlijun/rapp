// How fast the character table may draw and how many of its Hosts may move (iOS spec §12), one test per row.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/power.dart';

void main() {
  CharPower p({bool pad = true, bool low = false, String thermal = 'nominal', bool shown = true}) =>
      charTablePower(pad: pad, lowPower: low, thermal: thermal, shown: shown);

  test('a pad, as usual, on top', () => expect(p(), (fps: 30, liveMax: 6, still: false)));

  test('a phone, as usual, on top', () => expect(p(pad: false), (fps: 30, liveMax: 3, still: false)));

  test('low power halves how many move and the frame rate', () {
    expect(p(low: true), (fps: 15, liveMax: 3, still: false));
    expect(p(pad: false, low: true), (fps: 15, liveMax: 1, still: false));
  });

  test('serious heat: none move, breathing stops', () {
    expect(p(thermal: 'serious'), (fps: 30, liveMax: 0, still: true));
    expect(p(pad: false, low: true, thermal: 'serious'), (fps: 15, liveMax: 0, still: true));
  });

  test('critical heat: the same', () => expect(p(thermal: 'critical'), (fps: 30, liveMax: 0, still: true)));

  test('fair heat is as usual', () => expect(p(thermal: 'fair'), (fps: 30, liveMax: 6, still: false)));

  test('not shown: the loop stops, the live ones are kept', () {
    expect(p(shown: false), (fps: 0, liveMax: 6, still: false));
    expect(p(pad: false, shown: false), (fps: 0, liveMax: 3, still: false));
  });
}
