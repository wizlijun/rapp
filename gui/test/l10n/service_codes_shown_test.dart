// The service's coded words where people see them (i18n spec §2.3, §7.2): in the app's language when they come with a
// code this app knows, as the service said them otherwise.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/diag_model.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/service/comp_words.dart';
import 'package:rapp/l10n/service/service_l10n.dart';
import 'package:rapp/load_model.dart';
import 'package:rapp/update.dart';

void main() {
  late ServiceL10n en;
  setUp(() {
    currentLanguageForTest = AppLanguage.en;
    en = lookupServiceL10n(AppLanguage.en.locale);
  });

  test('a card of rapp: who, why, the button, the always-asked label and the headline', () {
    final c = TermCard.parse({
      'by': '不是 rApp 的终端', 'note': '重开以后再问', 'allow': '允许使用', 'never_label': '删除', 'plain': true,
      'by_code': 'gate_by_no_term', 'note_code': 'gate_note_restart', 'allow_code': 'gate_allow_use',
      'never_label_code': 'gate_never_delete', 'head': {'code': 'gate_head_adopt', 'args': {'name': 'build'}},
    })!;
    expect(c.byWord, en.svcGateByNoTerm);
    expect(c.noteWord, en.svcGateNoteRestart);
    expect(c.allowWord, en.svcGateAllowUse);
    expect(c.allow, '允许使用', reason: 'what goes back stays the service\'s word');
    expect(c.neverLabelWord, en.svcGateNeverDelete);
    expect(c.headline('中文标题'), en.svcGateHeadAdopt('build'));
    final old = TermCard.parse({'by': 'term-1', 'note': '看看', 'allow': '允许发送'})!;
    expect([old.byWord, old.noteWord, old.allowWord, old.headline('标题')], ['term-1', '看看', '允许发送', '标题']);
  });

  test('a hub refusal with a code is shown in the app\'s language; its message stays as the hub said it', () {
    final e = HubException('这台还没有设备 ID', code: 'lock_no_id');
    expect(e.shown, en.svcLockNoId);
    expect(e.message, '这台还没有设备 ID');
    expect(HubException('busy').shown, 'busy');
  });

  test('the app lock\'s reminder', () {
    expect(LockStatus.fromJson({'state': 'on', 'warn': '太短', 'warn_code': 'lock_short_pin', 'warn_args': {}}).warn,
        en.svcLockShortPin);
    expect(LockDone.fromJson({'ok': true, 'warn': '太短', 'warn_code': 'lock_short_pin'}).warn, en.svcLockShortPin);
    expect(LockStatus.fromJson({'state': 'on', 'warn': '太短'}).warn, '太短');
  });

  test('a failed update says its codes', () {
    final u = UpdateInfo.fromJson({'current': '1.0', 'state': 'failed', 'error': '上次没装完', 'error_codes': [
      {'code': 'upd_leftover', 'args': {}},
    ]})!;
    expect(updateView(u).line, contains(en.svcUpdLeftover));
    expect(updateView(UpdateInfo.fromJson({'current': '1.0', 'state': 'failed', 'error': '上次没装完'})!).line, contains('上次没装完'));
  });

  test('a Host turn at work too long says how long and the line it began with', () {
    final row = {'level': 'ask', 'text': '森 这一轮已经 12 分钟了：巡检：看一下', 'text_code': 'host_stuck_turn',
      'text_args': {'name': '森', 'mins': 12, 'cause': '巡检：看一下'}};
    expect(compNoticeOf(en, row), en.svcHostStuckTurn('森', 12, '巡检：看一下'));
    expect(compNoticeOf(en, {...row, 'text_args': {'name': '森', 'mins': 12, 'cause': null}}), en.svcHostStuckTurnBare('森', 12));
  });

  test('a Host device that could not upgrade says so with its reason', () {
    final row = {
      'level': 'ask', 'text': '这台没能升级到 0.5.0：rApp 还开着', 'text_code': 'upd_host_failed', 'text_args': {'version': '0.5.0'},
      'text_why_codes': [{'code': 'still_open', 'args': {}}],
    };
    expect(compNoticeOf(en, row), en.svcUpdHostFailed('0.5.0', en.svcStillOpen));
    final late = {...row, 'text_why_codes': [{'code': 'upd_host_not_yet', 'args': {}}]};
    expect(compNoticeOf(en, late), en.svcUpdHostFailed('0.5.0', en.svcUpdHostNotYet));
    final signed = {...row, 'text_why_codes': [{'code': 'upd_host_new_signature', 'args': {}}]};
    expect(compNoticeOf(en, signed), en.svcUpdHostFailed('0.5.0', en.svcUpdHostNewSignature));
    final off = {'level': 'info', 'text': '有新版本 0.5.0，自动升级关着，要升就运行 rapp update', 'text_code': 'upd_host_auto_off',
      'text_args': {'version': '0.5.0'}};
    expect(compNoticeOf(en, off), en.svcUpdHostAutoOff('0.5.0'));
    // sf-clock: this computer's clock is wrong, with how far when known, in its own system's settings.
    final slow = {...row, 'text_why_codes': [{'code': 'upd_clock_wrong', 'args': {'dir': 'slow', 'n': '7', 'unit': 'h', 'os': 'mac'}}]};
    expect(compNoticeOf(en, slow), en.svcUpdHostFailed('0.5.0', en.svcUpdClockWrong('slow', en.svcUpdClockHours(7), 'mac')));
    expect(en.svcUpdClockWrong('slow', en.svcUpdClockHours(7), 'mac'),
        "This computer's clock is about 7 hours behind, so the new version's signature looks like it is from the future, and it was not installed. Set the time to be set automatically (System Settings › General › Date & Time). Once the time is right, rApp installs it by itself.");
    expect(en.svcUpdClockWrong('fast', en.svcUpdClockMinutes(1), 'win'), allOf(contains('about 1 minute ahead'), contains('Settings › Time & language › Date & time')));
    // The Chinese is the service's own words, word for word.
    final zh = lookupServiceL10n(AppLanguage.zh.locale);
    expect(zh.svcUpdClockWrong('slow', zh.svcUpdClockHours(7), 'mac'),
        '这台电脑的时间慢了约 7 小时，新版本的签名看起来在未来，所以没装。把系统时间改成自动设置（系统设置 › 通用 › 日期与时间），改好后 rApp 会自己装。');
    expect(zh.svcUpdClockWrong('fast', zh.svcUpdClockMinutes(25), 'mac'),
        '这台电脑的时间快了约 25 分钟，新版本的签名时间对不上，所以没装。把系统时间改成自动设置（系统设置 › 通用 › 日期与时间），改好后 rApp 会自己装。');
    expect(zh.svcUpdClockWrong('wrong', '', 'mac'),
        '这台电脑的时间不对，新版本的签名看起来在未来，所以没装。把系统时间改成自动设置（系统设置 › 通用 › 日期与时间），改好后 rApp 会自己装。');
    final ja = lookupServiceL10n(AppLanguage.ja.locale);
    expect(ja.svcUpdClockWrong('slow', ja.svcUpdClockHours(7), 'mac'), startsWith('このコンピュータの時計が約 7 時間遅れているため'));
    // A reason this app does not know: the service's words.
    expect(compNoticeOf(en, {...row, 'text_why_codes': [{'code': 'zz_new', 'args': {}}]}), isNull);
  });

  test('a diagnosis record, a load warning and a host_act refusal', () {
    final r = DiagRecord.fromJson({'ok': false, 'error': '没有这一轮', 'error_code': 'diag_no_run', 'error_args': {'run': '7'}});
    expect(r.why, en.svcDiagNoRun('7'));
    final l = LoadWarning.fromJson({'item': 'cpu', 'level': 'warn', 'text': 'CPU 很忙', 'text_code': 'load_cpu_busy'})!;
    expect(l.text, en.svcLoadCpuBusy);
    expect(LoadWarning.fromJson({'item': 'cpu', 'level': 'warn', 'text': 'CPU 很忙'})!.text, 'CPU 很忙');
    final a = HostActResult.from({'ok': false, 'error': '读 Host 目录太慢', 'code': 'hset_slow', 'args': {}});
    expect(a.error, en.svcHsetSlow);
  });

  test('Linux: the Host is not started without bubblewrap and socat, and the fix says what to run', () {
    final zh = lookupServiceL10n(AppLanguage.zh.locale);
    expect(compWord(en, 'comp_claude_no_sandbox_tools', {'tools': 'bubblewrap socat'}), en.svcCompClaudeNoSandboxTools('bubblewrap socat'));
    expect(compWord(zh, 'comp_claude_no_sandbox_tools', {'tools': 'bubblewrap'}),
        '这台 Linux 没装 bubblewrap，Host 用的 Claude Code 进不了沙箱，它能自己批准自己的任务。装上再上岗', reason: 'the service\'s own words');
    expect(compWord(en, 'comp_fix_install_sandbox_tools', {'cmd': 'sudo apt-get install -y socat'}), 'On this machine, run sudo apt-get install -y socat');
  });

  test('a Linux machine\'s clock fix is the command, as the service says it', () {
    final zh = lookupServiceL10n(AppLanguage.zh.locale);
    expect(zh.svcUpdClockWrong('wrong', '', 'linux'),
        '这台电脑的时间不对，新版本的签名看起来在未来，所以没装。把系统时间改成自动设置（在这台上运行 sudo timedatectl set-ntp true），改好后 rApp 会自己装。');
    expect(en.svcUpdClockWrong('slow', en.svcUpdClockHours(7), 'linux'), contains('run sudo timedatectl set-ntp true'));
    expect(en.svcUpdClockWrong('slow', en.svcUpdClockHours(7), 'mac'), contains('System Settings'));
  });
}
