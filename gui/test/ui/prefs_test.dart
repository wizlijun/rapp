import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_look.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/embed/voice_key_gate.dart';
import 'package:rapp/embed/tidy_mode.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('rapp_prefs'));
  tearDown(() {
    try {
      if (!Platform.isWindows) Process.runSync('chmod', ['-R', '700', tmp.path]);
      tmp.deleteSync(recursive: true);
    } catch (_) {}
  });

  test('chat_queue_busy: off by default and not written; on survives a save', () {
    expect(UiPrefs().chatQueueBusy, isFalse);
    UiPrefs().save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), isNot(contains('chat_queue_busy')));
    UiPrefs(chatQueueBusy: true).save(tmp.path);
    expect(UiPrefs.load(tmp.path).chatQueueBusy, isTrue);
    File('${tmp.path}/gui.json').writeAsStringSync('{"chat_queue_busy":"yes"}');
    expect(UiPrefs.load(tmp.path).chatQueueBusy, isFalse, reason: 'bad means 说');
  });

  test('rt_honor_right: the left hand by default and not written; the right survives a save', () {
    expect(UiPrefs().rtHonorRight, isFalse);
    UiPrefs().save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), isNot(contains('rt_honor_right')));
    UiPrefs(rtHonorRight: true).save(tmp.path);
    expect(UiPrefs.load(tmp.path).rtHonorRight, isTrue);
    File('${tmp.path}/gui.json').writeAsStringSync('{"rt_honor_right":1}');
    expect(UiPrefs.load(tmp.path).rtHonorRight, isFalse, reason: 'bad means the left');
  });

  test('quick area prefs: defaults', () {
    final p = UiPrefs();
    expect(p.quickHiddenTerm, false);
    expect(p.quickHiddenApp, true);
    expect(p.quickAutoHide, isNull);
    expect(p.termComposerAt, isNull);
    p.save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), isNot(contains('quick_auto_hide')));
  });
  test('old key_bar_slim true reads as quick_hidden_term; never written back', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"key_bar_slim":true}');
    final loaded = UiPrefs.load(tmp.path);
    expect(loaded.quickHiddenTerm, true);
    loaded.save(tmp.path);
    expect(jsonDecode(File('${tmp.path}/gui.json').readAsStringSync()).containsKey('key_bar_slim'), false);
  });
  test('quick_hidden_term false wins over an old key_bar_slim true', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"key_bar_slim":true,"quick_hidden_term":false}');
    expect(UiPrefs.load(tmp.path).quickHiddenTerm, false);
  });
  test('round trip: quick_hidden_*, quick_auto_hide, term_composer_at', () {
    UiPrefs(quickHiddenTerm: true, quickHiddenApp: false, quickAutoHide: false, termComposerAt: const InputPoint(0.3, 120, fromBottom: true))
        .save(tmp.path);
    final p = UiPrefs.load(tmp.path);
    expect([p.quickHiddenTerm, p.quickHiddenApp, p.quickAutoHide], [true, false, false]);
    final at = p.termComposerAt!;
    expect([at.x, at.dy, at.fromBottom], [0.3, 120, true]);
    File('${tmp.path}/gui.json').writeAsStringSync('{"term_composer_at":{"x":5}}');
    expect(UiPrefs.load(tmp.path).termComposerAt, isNull);
  });
  test('defaults when file missing', () {
    final p = UiPrefs.load(tmp.path);
    expect(p.theme, RappTheme.matrix);
    expect(p.startFullscreen, isFalse);
  });
  test('启动时全屏 is off at first, also in a bare UiPrefs', () {
    expect(UiPrefs().startFullscreen, isFalse);
    File('${tmp.path}/gui.json').writeAsStringSync('{"theme":"matrix"}');
    expect(UiPrefs.load(tmp.path).startFullscreen, isFalse);
    File('${tmp.path}/gui.json').writeAsStringSync('{"start_fullscreen":true}');
    expect(UiPrefs.load(tmp.path).startFullscreen, isTrue);
  });
  test('round-trips theme and start_fullscreen', () {
    UiPrefs(theme: RappTheme.westworld, startFullscreen: false).save(tmp.path);
    final p = UiPrefs.load(tmp.path);
    expect(p.theme, RappTheme.westworld);
    expect(p.startFullscreen, isFalse);
    expect(
      File('${tmp.path}/gui.json').readAsStringSync(),
      contains('"start_fullscreen"'),
    );
  });
  // SF-261213-10: a prefs file from before Paper with "westworld" (Ink) is the same theme, now called Carbon.
  test('a saved westworld (Ink) is Carbon', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"theme":"westworld"}');
    final p = UiPrefs.load(tmp.path);
    expect(p.theme, RappTheme.westworld);
    expect(themeLabel(p.theme), 'Carbon');
  });
  test('Paper is saved as paper and read back after a restart', () {
    UiPrefs(theme: RappTheme.paper).save(tmp.path);
    expect(jsonDecode(File('${tmp.path}/gui.json').readAsStringSync())['theme'], 'paper');
    final p = UiPrefs.load(tmp.path);
    expect(p.theme, RappTheme.paper);
    expect(themeLabel(p.theme), 'Paper');
  });
  // U22: 画布的外观 is kept across a restart; missing or bad is rApp.
  test('canvas look is saved and read back; missing or bad is rApp', () {
    expect(UiPrefs().canvasLook, CanvasLook.rapp);
    UiPrefs(canvasLook: CanvasLook.light).save(tmp.path);
    expect(jsonDecode(File('${tmp.path}/gui.json').readAsStringSync())['canvas_look'], 'light');
    expect(UiPrefs.load(tmp.path).canvasLook, CanvasLook.light);
    for (final bad in ['{}', '{"canvas_look":"sepia"}', '{"canvas_look":3}']) {
      File('${tmp.path}/gui.json').writeAsStringSync(bad);
      expect(UiPrefs.load(tmp.path).canvasLook, CanvasLook.rapp, reason: bad);
    }
  });
  test('rime fields: on and bundled when missing or bad, an explicit off stays off', () {
    final d = UiPrefs();
    expect([d.rimeEnabled, d.rimeDictionary], [true, 'bundled']);
    File('${tmp.path}/gui.json').writeAsStringSync('{"theme":"dark"}');
    expect(UiPrefs.load(tmp.path).rimeEnabled, isTrue);
    File('${tmp.path}/gui.json').writeAsStringSync('{"rime_enabled":"x","rime_dictionary":"x"}');
    final bad = UiPrefs.load(tmp.path);
    expect([bad.rimeEnabled, bad.rimeDictionary], [true, 'bundled']);
    UiPrefs(rimeEnabled: false, rimeDictionary: 'user').save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), isNot(contains('rime_builtin')));
    final back = UiPrefs.load(tmp.path);
    expect([back.rimeEnabled, back.rimeDictionary], [false, 'user']);
  });

  test('ime_intent and chinese_ime: on and none when missing or bad, saved and read back', () {
    expect([UiPrefs().imeIntent, UiPrefs().chineseIme], [true, null]);
    File('${tmp.path}/gui.json').writeAsStringSync('{"ime_intent":"x","chinese_ime":3}');
    final bad = UiPrefs.load(tmp.path);
    expect([bad.imeIntent, bad.chineseIme], [true, null]);
    UiPrefs(imeIntent: false, chineseIme: 'im.rime.inputmethod.Squirrel.Hans').save(tmp.path);
    final back = UiPrefs.load(tmp.path);
    expect([back.imeIntent, back.chineseIme], [false, 'im.rime.inputmethod.Squirrel.Hans']);
    UiPrefs().save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), isNot(contains('chinese_ime')));
    expect(UiPrefs.load(tmp.path).imeIntent, isTrue);
  });

  test('keep_awake: on when missing or bad, saved when off', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"keep_awake":"x"}');
    expect(UiPrefs.load(tmp.path).keepAwake, isTrue);
    expect(UiPrefs().keepAwake, isTrue);
    UiPrefs(keepAwake: false).save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"keep_awake":false'));
    expect(UiPrefs.load(tmp.path).keepAwake, isFalse);
  });
  test('ask_over_mb: one of four sizes, 5 when missing or anything else', () {
    expect(UiPrefs().askOverMb, 5);
    for (final mb in askOverSizes) {
      UiPrefs(askOverMb: mb).save(tmp.path);
      expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"ask_over_mb":$mb'));
      expect(UiPrefs.load(tmp.path).askOverMb, mb);
    }
    expect(askOverSizes, [1, 5, 20, 100]);
    for (final bad in ['7', '0', '-1', '"20"', 'null', '20.5']) {
      File('${tmp.path}/gui.json').writeAsStringSync('{"ask_over_mb":$bad}');
      expect(UiPrefs.load(tmp.path).askOverMb, 5, reason: bad);
    }
  });
  test('auto_save_traffic: on when missing, saved when off', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"theme":"matrix","start_fullscreen":true}');
    expect(UiPrefs.load(tmp.path).autoSaveTraffic, isTrue);
    expect(UiPrefs().autoSaveTraffic, isTrue);
    UiPrefs(autoSaveTraffic: false).save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"auto_save_traffic":false'));
    expect(UiPrefs.load(tmp.path).autoSaveTraffic, isFalse);
  });
  test('settings_folded: open by default and when bad, saved when folded', () {
    expect(UiPrefs().settingsFolded, isFalse);
    File('${tmp.path}/gui.json').writeAsStringSync('{"settings_folded":"x"}');
    expect(UiPrefs.load(tmp.path).settingsFolded, isFalse);
    UiPrefs(settingsFolded: true).save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"settings_folded":true'));
    expect(UiPrefs.load(tmp.path).settingsFolded, isTrue);
  });

  test('input_history: on by default and when bad, saved when off', () {
    expect(UiPrefs().inputHistory, isTrue);
    File('${tmp.path}/gui.json').writeAsStringSync('{"input_history":"x"}');
    expect(UiPrefs.load(tmp.path).inputHistory, isTrue);
    UiPrefs(inputHistory: false).save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"input_history":false'));
    expect(UiPrefs.load(tmp.path).inputHistory, isFalse);
  });
  test('term_fit: on by default and when missing or bad, saved when off', () {
    expect(UiPrefs().termFit, isTrue);
    expect(UiPrefs.load(tmp.path).termFit, isTrue);
    File('${tmp.path}/gui.json').writeAsStringSync('{"term_fit":"x"}');
    expect(UiPrefs.load(tmp.path).termFit, isTrue);
    UiPrefs(termFit: false).save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"term_fit":false'));
    expect(UiPrefs.load(tmp.path).termFit, isFalse);
  });

  test('voice_tidy_mode round-trips and drops bad values', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"voice_tidy_mode":{"a":"chat","b":"loud"}}');
    final p = UiPrefs.load(tmp.path);
    expect(p.voiceTidyMode, {'a': TidyMode.chat});
    p.save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"voice_tidy_mode":{"a":"chat"}'));
    File('${tmp.path}/gui.json').writeAsStringSync('{"voice_tidy_mode":"nope"}');
    expect(UiPrefs.load(tmp.path).voiceTidyMode, isEmpty);
  });
  test('term_open round-trips and defaults to text', () {
    final p = UiPrefs()..termOpen['d1'] = 'pixels';
    p.save(tmp.path);
    final q = UiPrefs.load(tmp.path);
    expect((q.termOpenFor('d1'), q.termOpenFor('d2')), ('pixels', 'text'));
  });
  test('a bad term_open value is dropped', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"term_open":{"d1":"x","d2":"pixels","d3":4}}');
    expect(UiPrefs.load(tmp.path).termOpen, {'d2': 'pixels'});
    File('${tmp.path}/gui.json').writeAsStringSync('{"term_open":"nope"}');
    expect(UiPrefs.load(tmp.path).termOpen, isEmpty);
  });
  test('corrupt json gives defaults', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{nope');
    final p = UiPrefs.load(tmp.path);
    expect(p.theme, RappTheme.matrix);
    expect(p.startFullscreen, isFalse);
  });
  test('unknown theme name gives matrix', () {
    File(
      '${tmp.path}/gui.json',
    ).writeAsStringSync('{"theme":"graphite","start_fullscreen":false}');
    final p = UiPrefs.load(tmp.path);
    expect(p.theme, RappTheme.matrix);
    expect(p.startFullscreen, isFalse);
  });
  test('a saved IRON MAN (removed theme) gives matrix', () {
    File(
      '${tmp.path}/gui.json',
    ).writeAsStringSync('{"theme":"ironMan","start_fullscreen":false}');
    final p = UiPrefs.load(tmp.path);
    expect(p.theme, RappTheme.matrix);
    expect(p.startFullscreen, isFalse);
  });
  test('save into a missing dir creates it', () {
    final d = '${tmp.path}/a/b';
    UiPrefs(theme: RappTheme.avatar).save(d);
    expect(UiPrefs.load(d).theme, RappTheme.avatar);
  });
  test('save into a read-only dir throws FileSystemException', () {
    if (Platform.isWindows) {
      Directory('${tmp.path}/gui.json').createSync();
    } else {
      Process.runSync('chmod', ['500', tmp.path]);
    }
    expect(() => UiPrefs().save(tmp.path), throwsA(isA<FileSystemException>()));
  });
  test('first round-trips, defaults to device, and keeps the old fields', () {
    final p = UiPrefs(first: FirstLayer.project)..save(tmp.path);
    final back = UiPrefs.load(tmp.path);
    expect(back.first, FirstLayer.project);
    expect(back.theme, p.theme);
    expect(UiPrefs().first, FirstLayer.device);
    expect(UiPrefs.load('${tmp.path}/none').first, FirstLayer.device);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"first":"project"'));
  });
  test('an unknown first is device', () {
    File('${tmp.path}/gui.json').writeAsStringSync('{"first":"sideways"}');
    expect(UiPrefs.load(tmp.path).first, FirstLayer.device);
  });
  test('term_app round-trips and a missing launcher falls back to the first', () {
    UiPrefs(termApp: {'d': 'iTerm', 'e': 'Terminal'}).save(tmp.path);
    final p = UiPrefs.load(tmp.path);
    expect(p.termApp, {'d': 'iTerm', 'e': 'Terminal'});
    expect(p.termAppFor('d', ['Terminal', 'iTerm']), 'iTerm');
    expect(p.termAppFor('d', ['Terminal']), 'Terminal');
    expect(p.termAppFor('zzz', ['iTerm', 'Terminal']), 'iTerm');
    // A device that can keep an order but has none yet: what was picked here still leads; once it has one, its own.
    expect(p.termAppOrder('d', ['Terminal', 'Ghostty', 'iTerm'], ordered: false), ['iTerm', 'Terminal', 'Ghostty']);
    expect(p.termAppOrder('d', ['Terminal', 'Ghostty', 'iTerm'], ordered: true), ['Terminal', 'Ghostty', 'iTerm']);
    expect(p.termAppFor('d', ['Terminal', 'iTerm'], ordered: false), 'iTerm');
    expect(p.termAppFor('d', ['Terminal', 'iTerm'], ordered: true), 'Terminal');
    expect(p.termAppOrder('d', const [], ordered: false), isEmpty);
    File('${tmp.path}/gui.json').writeAsStringSync('{"term_app":{"a":"iTerm","b":3}}');
    expect(UiPrefs.load(tmp.path).termApp, {'a': 'iTerm'});
  });
  test('stage_buttons_side round-trips; missing or bad is right', () {
    UiPrefs(stageButtonsSide: StageSide.left).save(tmp.path);
    expect(UiPrefs.load(tmp.path).stageButtonsSide, StageSide.left);
    File('${tmp.path}/gui.json').writeAsStringSync('{}');
    expect(UiPrefs.load(tmp.path).stageButtonsSide, StageSide.right);
    File('${tmp.path}/gui.json').writeAsStringSync('{"stage_buttons_side":"up"}');
    expect(UiPrefs.load(tmp.path).stageButtonsSide, StageSide.right);
  });

  test('builtin_voice: null until chosen, then kept', () {
    UiPrefs().save(tmp.path);
    expect(UiPrefs.load(tmp.path).builtinVoice, isNull);
    for (final v in [true, false]) {
      UiPrefs(builtinVoice: v).save(tmp.path);
      expect(UiPrefs.load(tmp.path).builtinVoice, v);
    }
  });

  test('dictation_direct round-trips; missing or bad is on', () {
    UiPrefs(dictationDirect: false).save(tmp.path);
    expect(UiPrefs.load(tmp.path).dictationDirect, isFalse);
    File('${tmp.path}/gui.json').writeAsStringSync('{"dictation_direct":7}');
    expect(UiPrefs.load(tmp.path).dictationDirect, isTrue);
  });

  test('voice_hotkey and voice_language_hint_shown round-trip, with fallbacks', () {
    UiPrefs(voiceHotkey: const VoiceHotkey.holdCombo(49, 786432), voiceLanguageHintShown: true).save(tmp.path);
    final p = UiPrefs.load(tmp.path);
    expect(p.voiceHotkey, const VoiceHotkey.holdCombo(49, 786432));
    expect(p.voiceLanguageHintShown, isTrue);
    File('${tmp.path}/gui.json').writeAsStringSync('{"voice_hotkey":7}');
    expect(UiPrefs.load(tmp.path).voiceHotkey, VoiceHotkey.standard);
    File('${tmp.path}/gui.json').writeAsStringSync('{}');
    final d = UiPrefs.load(tmp.path);
    expect(d.voiceHotkey, VoiceHotkey.standard);
    expect(d.voiceLanguageHintShown, isFalse);
  });
  test('folded_devices round-trips and drops non-strings', () {
    final p = UiPrefs()..foldedDevices.addAll({'m2', 'm1'});
    p.save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"folded_devices":["m1","m2"]'));
    expect(UiPrefs.load(tmp.path).foldedDevices, {'m1', 'm2'});
    File('${tmp.path}/gui.json').writeAsStringSync('{"folded_devices":["a",3,null]}');
    expect(UiPrefs.load(tmp.path).foldedDevices, {'a'});
    expect(UiPrefs().foldedDevices, isEmpty);
  });

  test('device_order round-trips, drops non-strings and repeats, and is left out while empty', () {
    expect(UiPrefs().deviceOrder, isEmpty);
    UiPrefs().save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), isNot(contains('device_order')));
    final p = UiPrefs()..deviceOrder.addAll(['m2', 'local', 'm1']);
    p.save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"device_order":["m2","local","m1"]'));
    expect(UiPrefs.load(tmp.path).deviceOrder, ['m2', 'local', 'm1']);
    File('${tmp.path}/gui.json').writeAsStringSync('{"device_order":["a",3,"b","a"]}');
    expect(UiPrefs.load(tmp.path).deviceOrder, ['a', 'b']);
  });

  test('needs_log: on by default, round-trips, and an old load_snooze is dropped', () {
    expect(UiPrefs().needsLog, isTrue);
    final p = UiPrefs()..needsLog = false;
    p.save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), contains('"needs_log":false'));
    expect(UiPrefs.load(tmp.path).needsLog, isFalse);
    File('${tmp.path}/gui.json').writeAsStringSync('{"needs_log":"x","load_snooze":{"c":"1764103600000 danger"}}');
    final q = UiPrefs.load(tmp.path);
    expect(q.needsLog, isTrue);
    q.save(tmp.path);
    expect(File('${tmp.path}/gui.json').readAsStringSync(), isNot(contains('load_snooze')));
  });

  test('first_term: pending and done come back; none is not written; junk reads as none', () {
    final dir = tmp.path;
    for (final v in [FirstTerm.pending, FirstTerm.done]) {
      UiPrefs(firstTerm: v).save(dir);
      expect(UiPrefs.load(dir).firstTerm, v);
    }
    UiPrefs().save(dir);
    expect(jsonDecode(File('$dir/gui.json').readAsStringSync()), isNot(contains('first_term')));
    File('$dir/gui.json').writeAsStringSync('{"first_term": 3}');
    expect(UiPrefs.load(dir).firstTerm, FirstTerm.none);
  });

  test('first_run_done and first_run_peer_seen come back; missing reads false', () {
    final dir = tmp.path;
    UiPrefs(firstRunDone: true, firstRunPeerSeen: true).save(dir);
    final back = UiPrefs.load(dir);
    expect(back.firstRunDone, isTrue);
    expect(back.firstRunPeerSeen, isTrue);
    File('$dir/gui.json').writeAsStringSync('{"first_run_done": 1}');
    expect(UiPrefs.load(dir).firstRunDone, isFalse);
    expect(UiPrefs.load(dir).firstRunPeerSeen, isFalse);
    expect(UiPrefs().firstRunDone, isFalse);
    expect(UiPrefs().firstRunPeerSeen, isFalse);
  });
}
