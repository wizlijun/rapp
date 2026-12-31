// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'chat_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class ChatL10nJa extends ChatL10n {
  ChatL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get metricNotLinked => '未接続';

  @override
  String get metricJustNow => 'たった今';

  @override
  String metricMinutesAgo(int n) {
    return '$n 分前';
  }

  @override
  String metricHoursAgo(int n) {
    return '$n 時間前';
  }

  @override
  String metricDaysAgo(int n) {
    return '$n 日前';
  }

  @override
  String metricLeft(String abbr, int value) {
    return '$abbr 残り $value';
  }

  @override
  String get chatTitle => 'チャット';

  @override
  String get chatStatusNeedsYou => 'あなた待ち';

  @override
  String get chatStatusNews => '話があります';

  @override
  String get chatStatusWorking => '作業中';

  @override
  String get chatStatusIdle => '空き';

  @override
  String get chatStatusOffline => 'オフライン';

  @override
  String get chatNoHosts => '勤務中の Host はまだいません';

  @override
  String chatListFailed(String why) {
    return '一覧を取得できません：$why';
  }

  @override
  String chatEarlierNotes(int n) {
    return 'この端末のメモ（$n）›';
  }

  @override
  String get chatGoTerminal => 'ターミナル ›';

  @override
  String chatTermNotFound(String name) {
    return '$name のターミナルが見つかりません。';
  }

  @override
  String get chatTryAgain => 'もう一度';

  @override
  String get chatOfflineSeen => 'オフライン · 最後に見た内容';

  @override
  String get chatOldDevice => 'そのデバイスの rApp は古い版です：最新のやり取りではないかもしれません';

  @override
  String chatLogFailed(String why) {
    return 'チャットを取得できません：$why';
  }

  @override
  String get chatNoHistory => 'まだ会話がありません';

  @override
  String get chatNewConvo => '新しい会話';

  @override
  String get chatShowAll => '全文を見る';

  @override
  String get chatShowLess => 'たたむ';

  @override
  String get chatProcess => '経過 ›';

  @override
  String chatFrom(String who) {
    return '（$who から）';
  }

  @override
  String get chatFromAuto => '（巡回）';

  @override
  String get chatFromOwn => '（自分で）';

  @override
  String get chatTypedInTerm => '（ターミナルで入力）';

  @override
  String get chatHold => '押して話す';

  @override
  String get chatInputHint => '入力…';

  @override
  String get chatSay => '送る';

  @override
  String get chatSayNow => '今すぐ送る';

  @override
  String get chatQueue => '後に回す';

  @override
  String get chatStop => '止める';

  @override
  String chatStopNot(String why) {
    return '止めていません：$why';
  }

  @override
  String get chatWhyNotWorking => '今は作業していません';

  @override
  String get chatWhyNoStop => 'そのプログラムには rApp が知っている止め方がありません';

  @override
  String chatAnswering(String ask) {
    return '回答中：$ask';
  }

  @override
  String get chatSentNow => '送りました';

  @override
  String get chatSentStep => '送りました · この作業が終わると読みます';

  @override
  String get chatSentRound => '送りました · このターンが終わってから読みます';

  @override
  String get chatSentTyping => '送りました · ターミナルで誰も入力していないときに届きます';

  @override
  String get chatRead => '読みました';

  @override
  String chatNotSent(String why) {
    return '届いていません · $why';
  }

  @override
  String get chatUnsure => '不明 · 送りましたが、まだ返事がありません';

  @override
  String get chatWaitFree => '空いたら送る';

  @override
  String get chatWaitingFree => '空くのを待っています…';

  @override
  String get chatCancel => '取り消す';

  @override
  String get chatWhyWorking => '作業中で、今は受け取れません';

  @override
  String get chatWhyBlocked => 'あなたの返事を待っています';

  @override
  String get chatWhyTyped => 'ターミナルで誰かが入力中です';

  @override
  String get chatWhyBusy => '状態が変わったところです。もう一度送ってください';

  @override
  String get chatWhyNoHost => 'そちらには勤務中の Host がいません';

  @override
  String get chatWhyStarting => 'Host が起動したところです。少し待ってから送ってください';

  @override
  String get chatWhyDown => 'Host のプログラムが動いていません';

  @override
  String get chatWhyTooLong => '長すぎます';

  @override
  String get chatWhyEmpty => '送る内容がありません';

  @override
  String get chatWhyQueueFull => '待っている言葉が多すぎます';

  @override
  String chatWhyOffline(String device) {
    return '$device に接続できません';
  }

  @override
  String get chatWhyOld => 'そのデバイスの rApp は古く、まだこれができません';

  @override
  String chatWhyOther(String code) {
    return '問題が起きました（$code）';
  }

  @override
  String get chatRoleGardener => 'ガーデナー';

  @override
  String chatUnseen(int n) {
    return '未読 $n 件';
  }

  @override
  String get rtTitle => '円卓キャンバス';

  @override
  String rtSummaryNeeds(int n) {
    return '$n 件があなた待ち';
  }

  @override
  String rtSummaryNews(int n) {
    return '$n 人から話があります';
  }

  @override
  String rtSummaryJoin(String a, String b) {
    return '$a · $b';
  }

  @override
  String get rtAllQuiet => '特になし';

  @override
  String get rtYou => 'あなた';

  @override
  String get rtHonor => '上座';

  @override
  String get rtLead => '取り次ぎ';

  @override
  String rtOfflineSince(String ago) {
    return 'オフライン · $ago';
  }

  @override
  String get rtSeeAll => '全文を見る';

  @override
  String get rtOpenChat => 'チャットを開く';

  @override
  String rtTalkTo(String name) {
    return '$name に話しています：';
  }

  @override
  String get rtHoldHint => '離すと送信 · ずらすと取り消し';

  @override
  String get rtNoVoice => 'この端末では長押しで話す機能がオフです';

  @override
  String get rtVoiceFailed => '聞き取りを始められませんでした';

  @override
  String get rtTalkInterrupted => '押さえが途中で切れたので送っていません。話した内容は下の入力欄にあります';

  @override
  String get rtTalkSlidOff => 'アバターの外で離したので送っていません';

  @override
  String get rtHeardNothing => '何も聞き取れなかったので送っていません';

  @override
  String get rtTalkDropped => '押さえたまま円卓を離れたので、話した内容は送っていません';

  @override
  String get rtTalkUnsure => '届いたか分かりません。内容は下の入力欄にあります。返事がなければもう一度送ってください';

  @override
  String get rtAnswerFirst => '返事を待っています。先に質問に答えてください';

  @override
  String get rtChatNotReady => 'チャット画面はまだつながっていません';

  @override
  String get rtDraftLabel => '話した内容';

  @override
  String get rtNoSource => 'この端末から Host につながりません';

  @override
  String rtLoadFailed(String why) {
    return '円卓を取得できません：$why';
  }

  @override
  String get rtLoading => 'Host を探しています…';

  @override
  String get rtNoHosts => 'まだ席についた Host はいません';

  @override
  String get rtClose => '閉じる';

  @override
  String get chatAnswerHint => 'ひとこと、または直してほしい点を…';

  @override
  String get chatAnswerNot => '届いていません · もうこの質問を待っていないかもしれません。ターミナルを見てください';

  @override
  String chatWaitsFor(String name) {
    return '$name があなたを待っています';
  }

  @override
  String get everyoneTitle => '全員';

  @override
  String everyoneOnDuty(int n) {
    return '$n 人が在席 · 1 件ずつ 1 人に送ります';
  }

  @override
  String everyoneTakesIt(String name) {
    return '名指しなし · $name が受けます';
  }

  @override
  String get everyoneInCharge => '担当';

  @override
  String everyoneSaidTo(String from, String to) {
    return '$from → $to';
  }

  @override
  String get everyoneNote => '提案';

  @override
  String everyoneWaits(String name) {
    return '$name があなたを待っています';
  }

  @override
  String everyoneAnswering(String name, String ask) {
    return '$name に回答中：$ask';
  }

  @override
  String everyoneOffline(String name, String device) {
    return '$name は表示できません：$device に接続できません';
  }

  @override
  String get everyoneNoNotes => 'センターサービスがないため、提案は表示されません';

  @override
  String everyoneUnknownName(String name) {
    return '$name という Host はいません';
  }

  @override
  String get everyoneNoLead => 'まだ受け手がいません。@ で Host を指名してください';

  @override
  String everyonePair(String a, String b) {
    return '$a と $b のやりとりだけ';
  }

  @override
  String get chatBusyTitle => '作業中の Host に送る言葉';

  @override
  String chatBusyIs(String choice) {
    return '作業中の Host に送る言葉：$choice';
  }

  @override
  String get chatBusyNote => '「送る」を長押しすると、もう一方を選べます。';

  @override
  String get chatYou => 'あなた';

  @override
  String get chatCloseToTable => 'チャットを閉じて円卓に戻る';

  @override
  String get chatAskNo => 'いいえ';

  @override
  String get chatAskYes => 'はい';

  @override
  String chatListFrom(String who) {
    return '$who から';
  }

  @override
  String get chatHeld => '順番待ち · このターンが終わったら送ります';

  @override
  String get chatUnsay => '取り消す';

  @override
  String get chatHeldRestarted => '送っていません · デバイスが再起動したので、順番待ちの一言は取り消されました';

  @override
  String get chatHeldMoved => '送っていません · Host が別のターミナルに移ったので、順番待ちの一言は取り消されました';

  @override
  String get chatHeldExpired => '送っていません · 4 時間待ってもこのターンが終わりませんでした';

  @override
  String get chatHeldCancelled => '取り消しました · 送っていません';

  @override
  String get chatUnsayFailed => '取り消せませんでした · もう送られたかもしれません';

  @override
  String rtHere(int n) {
    return '$n 人在席';
  }

  @override
  String rtAway(int n) {
    return '$n 人オフライン';
  }

  @override
  String get chatSetHonor => '上座にする';

  @override
  String chatHonorNot(String why) {
    return '上座にできませんでした：$why';
  }

  @override
  String rtHonorSide(String side) {
    return '上座：$side';
  }

  @override
  String get rtLeftHand => '左手側';

  @override
  String get rtRightHand => '右手側';

  @override
  String get rtSettings => '円卓の設定';

  @override
  String get rtTidy => '整列';

  @override
  String get rtTidyTip => '今の近さと左右のまま、みんなを輪に戻します。席順もそれに合わせて変わります';

  @override
  String get rtUndo => '元に戻す';

  @override
  String rtTidyNot(String why) {
    return '整列できませんでした：$why';
  }

  @override
  String get chatRolePmShort => 'PM';

  @override
  String rtSwapNot(String why) {
    return '席を入れ替えられませんでした：$why';
  }

  @override
  String chatWhyNotLinked(String device) {
    return 'このデバイスは $device につないだことがありません。つなぐと話せます';
  }

  @override
  String get chatNotReached => 'この端末はつながっていません';

  @override
  String get chatNotReachedHere => 'この端末はつながっていないので、ここでは話せません';

  @override
  String rtFirstIs(int n) {
    return '最初の輪：$n 席';
  }

  @override
  String rtFirstSeats(int n) {
    return '$n 席';
  }

  @override
  String rtFirstNot(String why) {
    return '最初の輪を変えられませんでした：$why';
  }

  @override
  String get rtLineLoading => 'やりとりを見ています…';

  @override
  String get rtLineNone => 'まだやりとりはありません';

  @override
  String get rtLineNowhere => 'ここからは確認できません';

  @override
  String get rtLineAll => 'すべて見る';

  @override
  String rtLineFailed(String why) {
    return '取得できませんでした：$why';
  }

  @override
  String get rtLineColon => '：';

  @override
  String get charTableAnswerElsewhere => 'ここでは答えられません。チャットで答えてください。';

  @override
  String get charTableSignInThere => 'もう一度ログインが必要です。そのターミナルでログインしてください。';

  @override
  String get charTableRefuseOnly => 'コマンドを読み切れなかったので、ここでは断ることしかできません。';

  @override
  String get charTable => '円卓の騎士';

  @override
  String charTableFrom(String device) {
    return 'キャラクターの取得元：$device';
  }

  @override
  String get charTableFailed => 'このページで問題が起きました。タップしてもう一度開きます。';

  @override
  String get charTableLaying => 'テーブルを用意しています…';

  @override
  String get charTableMissing => 'この rApp には円卓の騎士が入っていません。最新の rApp を入れると使えます';

  @override
  String charTableOpenFailed(String why) {
    return '円卓の騎士を開けませんでした：$why';
  }

  @override
  String get charTableOtherTitle => '別の円卓の騎士が開いています';

  @override
  String charTableOldBody(String old, String now) {
    return '開いているのは $old、rApp に入っているのは $now です。切り替えると開いている方は閉じ、送っていない文字は消えます。';
  }

  @override
  String get charTableOtherBody => '開いているのは rApp に入っているものではないので、rApp と一緒に更新されません。切り替えると開いている方は閉じ、送っていない文字は消えます。';

  @override
  String get charTableKeepOpen => 'このまま使う';

  @override
  String get charTableSwitch => '閉じて切り替える';

  @override
  String get charTableOtherLine => '開いている円卓の騎士は rApp に入っているものではありません';

  @override
  String get charTableSwitchShort => '切り替える';

  @override
  String get charTableNotClosed => '開いている円卓の騎士が閉じませんでした。そのウィンドウを閉じてから、もう一度円卓の騎士を開いてください';

  @override
  String get rtTvNoCenter => 'センターサービスがないので、テレビは使えません';

  @override
  String get rtTvUnreachable => 'センターサービスにつながりません。少ししてからもう一度';

  @override
  String rtTvNoChannel(String name) {
    return '$name というチャンネルはありません';
  }

  @override
  String get rtTvKeepsChanging => 'ほかの人が続けてテレビを切り替えました。もう一度';

  @override
  String get rtSpeakNoGateway => 'LLM ゲートウェイが未設定です。rApp の設定でアドレスとキーを入れてください';

  @override
  String get rtSpeakHttps => 'LLM ゲートウェイのアドレスが https です。Host の声は今は http だけです。rApp で共有したゲートウェイは http です';

  @override
  String rtSpeakUnreachable(String addr) {
    return 'LLM ゲートウェイ（$addr）につながりません';
  }

  @override
  String get rtSpeakAuth => 'LLM ゲートウェイがこのキーを受け付けません';

  @override
  String get rtSpeakNoTts => 'LLM ゲートウェイに tts-lite がありません';

  @override
  String rtSpeakNoSound(int seconds) {
    return '$seconds 秒たっても声が来ないので、やめました';
  }

  @override
  String rtSpeakStalled(int seconds) {
    return '$seconds 秒新しい声が来ないので、やめました';
  }

  @override
  String rtSpeakTooLong(int seconds) {
    return '$seconds 秒たっても終わらないので、やめました';
  }

  @override
  String get rtSpeakBadAudio => 'LLM ゲートウェイから WAV の音声が来ませんでした';

  @override
  String get rtSpeakEmpty => 'LLM ゲートウェイの音声が空でした';

  @override
  String get rtSpeakCut => 'LLM ゲートウェイの応答が途中で切れました';

  @override
  String rtSpeakStatus(int status) {
    return 'LLM ゲートウェイが HTTP $status を返しました';
  }

  @override
  String rtSpeakGatewaySays(String message) {
    return 'LLM ゲートウェイ：$message';
  }

  @override
  String rtSpeakServiceFailed(String code) {
    return '音声合成サービスが話せませんでした（$code）';
  }

  @override
  String get rtSpeakStopped => '止めました';

  @override
  String get rtOnboardNoCenter => '未実施 · そのコンピューターはセンターサービスにつながっていません。入社の記録はそこに置かれます';

  @override
  String get rtOnboardCenterDown => 'センターサービスにつながりません。何も書かず、何も送っていません。少ししてからもう一度どうぞ';

  @override
  String get rtOnboardNoTask => 'このホストにはまだ入社のタスクを送っていません';

  @override
  String get rtOnboardNotWanted => '今回の入社ではこれを頼んでいません';

  @override
  String get rtOnboardFacePicked => '顔はもう決まっているので、あと三つは頼めません';

  @override
  String get rtOnboardVoicePicked => '声はもう決まっています。先に声をあと三つ頼んでください';

  @override
  String get rtOnboardNoCard => 'このホストにはまだ身分カードがありません';

  @override
  String get rtOnboardNoComputer => 'これをできるコンピューターがオンラインにありません';

  @override
  String rtOnboardFailed(String code) {
    return 'できませんでした：$code';
  }
}
