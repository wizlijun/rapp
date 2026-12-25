// The words of live documents step 3 (spec §13.1), whole sentences in each language: one line of the table each, and the few
// that the app adds to them. Japanese is not read by a native speaker yet.
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/phone/phone_l10n.dart';
import 'package:rapp/view/doc_versions.dart';

void main() {
  List<String> said(PhoneL10n w) => [
        // ⋯ menu, too long, somebody is writing, merged, put back, undo.
        w.docEditSection, w.docEditWhole, w.docWholeTooLong, w.docHeld('iPad', '2. 上线步骤'),
        w.docSavedMerged('Mac mini'), w.docPutBack, w.docUndoPutBack,
        // Versions: compare, folded, signed, each line, nobody known, rApp.
        w.docCompareNow, w.docCompareThis, w.docUnchanged('3'), w.docVersionOf(43, 'Claude Code'),
        w.docVersionLine(DocVersion.spacedName(w, 'iPad'), '2. 上线步骤', 2), w.docOnComputer, w.docByRApp,
        // One sentence of both sides.
        w.docSentenceBoth, w.docKeepBothSentences,
        // Another computer to keep it.
        w.docUseOther, w.docLooking, w.docFoundOn('MacBook Air', '10:02', 3), w.docFoundNone, w.docNoHome,
        w.docUnsentGoes(2, 'MacBook Air'), w.docMakeMain('MacBook Air'), w.docSwitchAsk('Mac mini'),
        w.docSwitched('MacBook Air', '12-24'), w.docMovedTo('MacBook Air'), w.docBehind('Mac mini', 2), w.docBringOver,
        w.docSwitchBack('Mac mini'),
        // What the app adds.
        w.docNoSection, w.docHeldWhole('iPad'), w.docKeepPutBack, w.docVersionLineOne(DocVersion.spacedName(w, 'iPad'), '3. 收尾'),
        w.docVersionOnComputer('3. 收尾', 1), w.docVersionOnComputerOne('3. 收尾'), w.docVersionPutBack('3. 收尾'),
        w.docByTool('Claude Code', 'rapp-3 · MacBook Air'), w.docTopPart, w.docCompareNowTitle(43), w.docCompareTwoTitle(41, 43),
        w.docSumChanged(2), w.docSumAdded(1), w.docSumRemoved(1), w.docSumSame,
        w.docFoundOn('MacBook Air', '10:02', 1), w.docUnsentGoes(1, 'MacBook Air'), w.docBehind('Mac mini', 1),
        // Switching: yes, one whose text did not come, and what did not go through.
        w.docSwitchYes, w.docFoundOnPlain('MacBook Air', '10:02'), w.docSwitchFailed, w.docWhereFailed,
        // A section that is too long, and all of it when the page cannot give it.
        w.docSectionTooLong, w.docCannotEditNow,
      ];

  const want = {
    'en': [
      'Edit section', 'Edit whole document', 'Too long to edit as a whole. Edit a section instead.', 'iPad is editing "2. 上线步骤"',
      'Saved to Mac mini, together with the other changes', 'Your edit was overwritten. It has been put back.', 'Undo',
      'Compare with now', 'Compare with this one', '3 paragraphs unchanged', 'Version 43 · Claude Code',
      'iPad changed "2. 上线步骤" and 2 more', 'Changed on the computer', 'Put back by rApp',
      'This sentence was changed on both sides', 'Keep both',
      'Use another computer', 'Looking for this document on your other computers…',
      'MacBook Air: version of 10:02, 3 differences from this phone', 'None of your other computers has this document',
      "This document is not in a vault or a Git repository, so other computers can't have it",
      '2 changes not sent yet will go to MacBook Air', 'Make MacBook Air the main one',
      "Changes made on Mac mini after this won't come over by themselves. Switch?",
      'Now kept on MacBook Air (since 12-24)', 'This document is now kept on MacBook Air', 'Mac mini has 2 changes made after the switch',
      'Bring over', 'Switch back to Mac mini',
      "This document has no headings, so it can't be edited by section", 'iPad is editing the whole document', 'Keep it',
      'iPad changed "3. 收尾"', 'Changed "3. 收尾" and 1 more on the computer', 'Changed "3. 收尾" on the computer',
      'Put back by rApp: "3. 收尾"', 'Claude Code (rapp-3 · MacBook Air)', 'the beginning', 'Version 43 and now',
      'Version 41 and version 43', '2 changed', '1 added', '1 removed', 'No differences',
      'MacBook Air: version of 10:02, 1 difference from this phone', '1 change not sent yet will go to MacBook Air',
      'Mac mini has 1 change made after the switch',
      'Switch', 'MacBook Air: version of 10:02', "Couldn't switch. Try again later.", "Couldn't look on your other computers. Try again later.",
      'This section is too long to edit here', "Can't edit it right now. Try again later.",
    ],
    'zh': [
      '改这一节', '改整篇', '太长了，不能整篇改，改一节吧', 'iPad 正在改「2. 上线步骤」',
      '已写进 Mac mini，和别人的改动合在一起了', '你改的那句被盖掉了，已经补回去了', '不用了',
      '和现在比', '和这一版比', '没变的 3 段', '第 43 版 · Claude Code',
      'iPad 改了「2. 上线步骤」等 2 处', '在电脑上改的', '自动补回',
      '这一句两边都改了', '两句都留',
      '换一台为主', '正在你别的电脑上找这一篇…', 'MacBook Air：10:02 的版本，和手机上的差 3 处', '你别的电脑上都没有这一篇',
      '这篇不在 Vault 或 Git 仓库里，别的电脑上找不到同一篇',
      '手机上还有 2 处没送出去，换了以后送到 MacBook Air', '以 MacBook Air 为主', 'Mac mini 上线后，它那里新改的不会自动过来，要等它同步。换吗？',
      '现在以 MacBook Air 为主（12-24 换的）', '这篇现在以 MacBook Air 为主', 'Mac mini 上还有 2 处是换走以后改的', '拿过来', '换回 Mac mini',
      '这篇没有标题，没法按节改', 'iPad 正在改整篇', '留着',
      'iPad 改了「3. 收尾」', '在电脑上改了「3. 收尾」等 1 处', '在电脑上改了「3. 收尾」', '自动补回了「3. 收尾」',
      'Claude Code（rapp-3 · MacBook Air）', '开头', '第 43 版和现在', '第 41 版和第 43 版',
      '改了 2 处', '加了 1 处', '删了 1 处', '两版一样',
      'MacBook Air：10:02 的版本，和手机上的差 1 处', '手机上还有 1 处没送出去，换了以后送到 MacBook Air', 'Mac mini 上还有 1 处是换走以后改的',
      '换', 'MacBook Air：10:02 的版本', '没换成，过一会再试', '没能去别的电脑上找，过一会再试',
      '这一节太长，不能在这里改', '现在改不了，过一会再试',
    ],
    'ja': [
      'このセクションを編集', 'ドキュメント全体を編集', '長すぎて全体は編集できません。セクションごとに編集してください', 'iPad が「2. 上线步骤」を編集中です',
      'Mac mini に保存し、ほかの変更とまとめました', 'あなたの変更が上書きされたので、元に戻しました', '取り消す',
      '今と比べる', 'この版と比べる', '変更なしの段落 3 個', '第 43 版 · Claude Code',
      'iPad が「2. 上线步骤」ほか 2 か所を変更', 'コンピューターで変更', 'rApp が元に戻しました',
      'この文は両方で変更されました', '両方残す',
      '別のコンピューターを使う', 'ほかのコンピューターでこのドキュメントを探しています…',
      'MacBook Air：10:02 の版。このスマートフォンとの違いは 3 か所', 'ほかのコンピューターにはこのドキュメントがありません',
      'このドキュメントは Vault にも Git リポジトリにもないため、ほかのコンピューターでは見つかりません',
      '未送信の 2 件は、切り替えると MacBook Air に送られます', 'MacBook Air をメインにする',
      'この後 Mac mini で変更した内容は、自動では移りません。切り替えますか？',
      '現在は MacBook Air がメインです（12-24 に切り替え）', 'このドキュメントは現在 MacBook Air がメインです',
      'Mac mini には、切り替え後の変更が 2 か所あります', '取り込む', 'Mac mini に戻す',
      'このドキュメントには見出しがないため、セクションごとには編集できません', 'iPad がドキュメント全体を編集中です', 'このままにする',
      'iPad が「3. 收尾」を変更', 'コンピューターで「3. 收尾」ほか 1 か所を変更', 'コンピューターで「3. 收尾」を変更',
      'rApp が「3. 收尾」を元に戻しました', 'Claude Code（rapp-3 · MacBook Air）', '冒頭', '第 43 版と現在', '第 41 版と第 43 版',
      '変更 2 か所', '追加 1 か所', '削除 1 か所', '違いはありません',
      'MacBook Air：10:02 の版。このスマートフォンとの違いは 1 か所', '未送信の 1 件は、切り替えると MacBook Air に送られます',
      'Mac mini には、切り替え後の変更が 1 か所あります',
      '切り替える', 'MacBook Air：10:02 の版', '切り替えられませんでした。しばらくしてからもう一度お試しください',
      'ほかのコンピューターを探せませんでした。しばらくしてからもう一度お試しください',
      'このセクションは長すぎるため、ここでは編集できません', '今は編集できません。しばらくしてからもう一度お試しください',
    ],
  };

  for (final MapEntry(key: lang, value: words) in want.entries) {
    test('each line of 13.1 ($lang)', () {
      final got = said(lookupPhoneL10n(Locale(lang)));
      expect(got.length, words.length);
      for (final (i, s) in words.indexed) {
        expect(got[i], s, reason: '#$i');
      }
    });
  }
}
