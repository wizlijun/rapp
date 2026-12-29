// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'root_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class RootL10nJa extends RootL10n {
  RootL10nJa([String locale = 'ja']) : super(locale);

  @override
  String hostSettingsFrequencyStop(int n) {
    return '$n 分ごとに 1 回';
  }

  @override
  String hostSettingsPromptStop(int n) {
    return '$n 回待つ';
  }

  @override
  String get hostSettingsPromptNow => 'すぐ知らせる';

  @override
  String get hostSettingsProgramRule => 'プログラム名に使えるのは英字、数字、.、_、- だけです（例：gemini）';

  @override
  String get hostSettingsAgentsMd => 'スキルは AGENTS.md に書き込みます。このツールが読める必要があります';

  @override
  String hostSettingsCronRunsIn(String dir) {
    return '$dir で実行';
  }

  @override
  String hostSettingsCronEnv(String name, String value) {
    return '環境変数 $name=$value';
  }

  @override
  String hostSettingsCronRun(String command) {
    return '$command を実行';
  }

  @override
  String hostSettingsCronSend(String message) {
    return 'メッセージ：$message';
  }

  @override
  String get hostSettingsCronByHost => 'ホストが追加';

  @override
  String get hostSettingsCronByYou => 'あなたが追加';

  @override
  String get hostSettingsCronLastOk => '前回は実行済み';

  @override
  String get hostSettingsCronLastError => '前回はエラー';

  @override
  String get hostSettingsCronLastSkipped => '前回は見送り';

  @override
  String get hostSettingsCronNeverRan => 'まだ実行していません';

  @override
  String get hostSettingsCronWriteFirst => '変更があります。先に書き込んでから承認してください';

  @override
  String get hostSettingsCronScriptNote => '承認したあとも、このコマンドが使うスクリプトはホストが変更でき、変更しても承認し直す必要はありません';

  @override
  String get hostSettingsWeek0 => '日曜';

  @override
  String get hostSettingsWeek1 => '月曜';

  @override
  String get hostSettingsWeek2 => '火曜';

  @override
  String get hostSettingsWeek3 => '水曜';

  @override
  String get hostSettingsWeek4 => '木曜';

  @override
  String get hostSettingsWeek5 => '金曜';

  @override
  String get hostSettingsWeek6 => '土曜';

  @override
  String get hostSettingsMonth1 => '1';

  @override
  String get hostSettingsMonth2 => '2';

  @override
  String get hostSettingsMonth3 => '3';

  @override
  String get hostSettingsMonth4 => '4';

  @override
  String get hostSettingsMonth5 => '5';

  @override
  String get hostSettingsMonth6 => '6';

  @override
  String get hostSettingsMonth7 => '7';

  @override
  String get hostSettingsMonth8 => '8';

  @override
  String get hostSettingsMonth9 => '9';

  @override
  String get hostSettingsMonth10 => '10';

  @override
  String get hostSettingsMonth11 => '11';

  @override
  String get hostSettingsMonth12 => '12';

  @override
  String get hostSettingsListComma => '、';

  @override
  String get hostSettingsListSemicolon => '；';

  @override
  String hostSettingsCronEveryRaw(String every) {
    return '$every ごと';
  }

  @override
  String get hostSettingsCronOnceADay => '1 日 1 回';

  @override
  String hostSettingsCronEveryDays(int n) {
    return '$n 日ごと';
  }

  @override
  String hostSettingsCronEveryHours(int n) {
    return '$n 時間ごと';
  }

  @override
  String hostSettingsCronEveryMinutes(int n) {
    return '$n 分ごと';
  }

  @override
  String hostSettingsCronOnceAtRaw(String at) {
    return '$at に 1 回';
  }

  @override
  String hostSettingsCronOnceAt(String month, int day, String time) {
    return '$month 月 $day 日 $time に 1 回';
  }

  @override
  String hostSettingsCronDaily(String times) {
    return '毎日 $times';
  }

  @override
  String hostSettingsCronWeekdays(String times) {
    return '平日 $times';
  }

  @override
  String hostSettingsCronWeekends(String times) {
    return '週末 $times';
  }

  @override
  String hostSettingsCronWeekly(String days, String times) {
    return '毎週$days $times';
  }

  @override
  String hostSettingsCronZone(String when, String zone) {
    return '$when（$zone）';
  }

  @override
  String hostSettingsSoulOld(String who) {
    return 'ソウル・マトリクスを書き込めませんでした：$whoの rApp が古すぎます。アップデートしてから書き込んでください';
  }

  @override
  String hostSettingsScopeOld(String who) {
    return '担当範囲を書き込めませんでした：$whoの rApp が古すぎます。アップデートしてから書き込んでください';
  }

  @override
  String get hostSettingsWhoThisComputer => 'このコンピューター';

  @override
  String hostSettingsWhoThisOr(String name) {
    return 'このコンピューターか「$name」';
  }

  @override
  String hostSettingsWhoNamed(String name) {
    return '「$name」';
  }

  @override
  String get hostSettingsWhoThisDevice => 'このデバイス';

  @override
  String get hostSettingsStale => '別の場所で変更されていました。最新の内容に入れ替え、あなたの変更も残しています。もう一度書き込んでください';

  @override
  String hostSettingsPartSlow(String part) {
    return '$partの書き込みに時間がかかりすぎました。書き込まれているかもしれないので、少ししてから更新してください';
  }

  @override
  String hostSettingsPartSlowNotSeen(String part) {
    return '$partの書き込みに時間がかかり、まだ反映されていません。書き込み中かもしれないので、少ししてから更新してください';
  }

  @override
  String hostSettingsPartFailed(String part, String why) {
    return '$partを書き込めませんでした：$why';
  }

  @override
  String get hostSettingsPartSoul => 'ソウル・マトリクス';

  @override
  String get hostSettingsPartScope => '担当範囲';

  @override
  String get hostSettingsPartConfig => 'rapp-host.json ';

  @override
  String get hostSettingsPartComponent => 'コンポーネントの設定';

  @override
  String get hostSettingsPartCron => '定期タスク';

  @override
  String get hostSettingsPartModels => 'モデル';

  @override
  String get hostSettingsUnknownError => '不明なエラー';

  @override
  String get hostSettingsModelsUnconfirmed => 'ホストが付けたこの版はまだ確認されていません。確認すると反映されます';

  @override
  String get hostSettingsModelsConfirmed => '確認済みです。カードと子分の割り当てはこの版に従います';

  @override
  String get hostSettingsModelsErrors => '表に読めない行があります。直してから確認してください';

  @override
  String get hostSettingsModelsEmpty => '表にまだモデルがありません。追加してから確認してください';

  @override
  String get hostSettingsModelsStale => 'ホストが変更したばかりなので、更新しました';

  @override
  String get hostSettingsModelsNoUses => 'まだ書かれていません';

  @override
  String hostSettingsModelsOld(String who) {
    return 'モデルを書き込めませんでした：$whoの rApp が古すぎます。アップデートしてから変更してください';
  }

  @override
  String hostSettingsModelProvider(String name, String provider) {
    return '$name（$provider）';
  }

  @override
  String get hostSettingsNotApplied => '反映されませんでした';

  @override
  String get hostSettingsApplyOld => 'このデバイスの rApp は古いため、次のパトロールで反映されます';

  @override
  String get hostSettingsApplyOff => 'ホストは勤務中ではありません。次に勤務を始めるときに反映されます';

  @override
  String get hostSettingsActOld => 'このデバイスの rApp が古すぎます。アップデートすると使えます';

  @override
  String get hostSettingsActNoAnswer => '長く待ちましたが返事がありません';

  @override
  String get hostSettingsBack => '前の設定に戻し、反映しました';

  @override
  String get hostSettingsActNoReply => 'そのデバイスから時間内に返事がありません。もう済んでいるかもしれないので、少ししてからホストのカードを見てください';

  @override
  String get hostSettingsActOffline => 'このデバイスはオフラインです';

  @override
  String get hostSettingsActNoService => 'このコンピューターの rApp サービスが動いていません';

  @override
  String get hostSettingsActNotTrusted => 'このデバイスはホストの変更を許可していません';

  @override
  String get hostSettingsActOffDuty => 'ホストはもう勤務を終えています';

  @override
  String get hostSettingsActUnknownDevice => 'このデバイスが見つかりません';

  @override
  String get hostSettingsActBadRequest => 'このデバイスはこのリクエストを理解できません。rApp のアップデートが必要かもしれません';

  @override
  String get hostSettingsActNotSupported => 'このデバイスはホストに対応していません';

  @override
  String hostSettingsActFailedCode(String code) {
    return 'このデバイスでは実行できませんでした（$code）';
  }

  @override
  String hostSettingsWroteInstead(String instead) {
    return '書き込みました。$instead';
  }

  @override
  String get hostSettingsApplied => '反映しました';

  @override
  String get hostSettingsAppliedTold => 'ホストに読み直すよう伝えました';

  @override
  String get hostSettingsAppliedLater => '新しい起動コマンドは再起動後に使われます';

  @override
  String hostSettingsAppliedNotes(String head, String notes) {
    return '$head。注意：$notes';
  }

  @override
  String get hostSettingsBusyWorking => '作業中';

  @override
  String get hostSettingsBusyBlocked => 'あなたの確認待ち';

  @override
  String hostSettingsRestartQuestion(String name) {
    return '$nameを再起動しますか？ターミナルを閉じて開き直し、さっきの会話の続きから、今の設定で動きます。';
  }

  @override
  String hostSettingsRestartQuestionBusy(String name, String busy) {
    return '$nameを再起動しますか？ターミナルを閉じて開き直し、さっきの会話の続きから、今の設定で動きます。いまは$busyなので、中断されます。';
  }

  @override
  String hostSettingsRestartedNew(String name, String note) {
    return '$nameを再起動しました。$note';
  }

  @override
  String get hostSettingsRestartNoResume => '前の会話に戻れなかったので、新しい会話を始めました';

  @override
  String hostSettingsRestartedResumed(String name) {
    return '$nameを再起動し、さっきの会話の続きから始めました';
  }

  @override
  String hostSettingsOnboarded(String name) {
    return '$nameが勤務を始めました';
  }

  @override
  String hostSettingsNotAppliedWhy(String why) {
    return '反映されませんでした：$why';
  }

  @override
  String hostSettingsNotSaved(String why) {
    return '書き込めませんでした：$why';
  }

  @override
  String hostSettingsBackFailed(String why) {
    return '元に戻せませんでした：$why';
  }

  @override
  String hostProfileOnDutyPct(String pct) {
    return '勤務 $pct';
  }

  @override
  String hostProfileDaysPct(num days, String pct) {
    return '$days 日 $pct';
  }

  @override
  String hostProfileNoDaysPct(String pct) {
    return '— 日 $pct';
  }

  @override
  String hostProfileDrops(num n, num back) {
    return '$n（自力で復帰 $back）';
  }

  @override
  String hostProfileTimes(String x) {
    return '$x 倍';
  }

  @override
  String get hostProfileOff => 'このデバイスのホストはオンになっていません';

  @override
  String get hostProfileOld => 'そのデバイスの rApp が古すぎます。アップデートするとプロフィールを見られます';

  @override
  String get hostProfileOffline => 'そのデバイスはオフラインです';

  @override
  String get hostProfileNoData => 'ホストは始まったばかりで、まだプロフィールがありません。少ししてから見てください';

  @override
  String hostProfileFailed(String why) {
    return 'プロフィールを取得できませんでした：$why';
  }

  @override
  String get modelTierTop => 'トップ';

  @override
  String get modelTierStrong => '強';

  @override
  String get modelTierMid => '中';

  @override
  String get modelTierLight => '軽';

  @override
  String get modelTierEffortNone => 'なし';

  @override
  String get modelTierEffortLow => '低';

  @override
  String get modelTierEffortMedium => '中';

  @override
  String get modelTierEffortHigh => '高';

  @override
  String get modelTierEffortXhigh => '超高';

  @override
  String get modelTierEffortMax => '最高';

  @override
  String get modelTierUnread => 'モデルを読み取れません';

  @override
  String modelTierNotInTable(String model) {
    return '$model、対応表にないモデルです';
  }

  @override
  String modelTierSpokenTier(String tier) {
    return '$tierランク';
  }

  @override
  String get modelTierPricey => '高コスト';

  @override
  String get modelTierSpokenSep => '、';

  @override
  String get projectPmNoCenter => 'このデバイスはセンターサービスを使っていないため、プロジェクトマネージャーを設定できません。\nプロジェクトマネージャーはセンターサービスに記録されます。同じキーで同じセンターサービスを使うデバイスだけが、設定することも担当になることもできます。';

  @override
  String get projectPmUnreachable => 'いまセンターサービスにつながらないため、プロジェクトマネージャーを見ることも設定することもできません。\nつながったらもう一度試してください。';

  @override
  String get projectPmNoHub => 'rApp の準備がまだできていません。少ししてから試してください。';

  @override
  String get projectPmNotSameKey => 'このデバイスはこのキーに入っていないため、設定しませんでした。\nプロジェクトマネージャーになれるのは同じキーのデバイスだけです。';

  @override
  String projectPmNotSameKeyNamed(String name) {
    return '$name はこのキーに入っていないため、設定しませんでした。\nプロジェクトマネージャーになれるのは同じキーのデバイスだけです。';
  }

  @override
  String get projectPmBadId => 'デバイス ID が正しくないため、設定しませんでした。';

  @override
  String get projectPmNotSet => '設定できませんでした。';

  @override
  String get projectPmKeepsChanging => 'センターサービスの設定が変わり続けたため、書き込めませんでした。\nもう一度試してください。';

  @override
  String get trustReadOnly => '読むだけのコマンド';

  @override
  String get trustReadFile => 'ファイルの読み取り';

  @override
  String get trustWriteInDir => 'タスクのフォルダー内への書き込み';

  @override
  String get trustTrustDir => 'タスクのフォルダーを信頼';

  @override
  String get trustBadFormat => '自動許可の記録の形式が正しくないため、何も許可していないものとして扱います';

  @override
  String get trustUnreadable => '自動許可の記録を読めないため、何も許可していないものとして扱います';

  @override
  String get trustNotSeen => 'この種類はまだ記録に出てきていないため、許可できません';

  @override
  String get hostSettingsOtherTool => 'その他…';

  @override
  String get hostSoulGroupResponsibility => '権責';

  @override
  String get hostSoulGroupResources => '資源';

  @override
  String get hostSoulGroupMethod => '方法';

  @override
  String get hostSoulGroupExpression => '表現';

  @override
  String get hostSoulAutonomy => '自主性';

  @override
  String get hostSoulAutonomy1 => 'すべて先に聞く';

  @override
  String get hostSoulAutonomy2 => 'よく聞く';

  @override
  String get hostSoulAutonomy3 => '小さなことは自分で';

  @override
  String get hostSoulAutonomy4 => 'ほとんど自分で';

  @override
  String get hostSoulAutonomy5 => 'すべて自分で';

  @override
  String get hostSoulJudgment => '判断';

  @override
  String get hostSoulJudgment1 => '頼まれたことだけ';

  @override
  String get hostSoulJudgment2 => '聞いてから直す';

  @override
  String get hostSoulJudgment3 => '小さなミスは直す';

  @override
  String get hostSoulJudgment4 => '必要なことはやる';

  @override
  String get hostSoulJudgment5 => '自分のことのように';

  @override
  String get hostSoulOwnership => '責任感';

  @override
  String get hostSoulOwnership1 => 'できなければ返す';

  @override
  String get hostSoulOwnership2 => 'もう 1 回試す';

  @override
  String get hostSoulOwnership3 => '2 通り試す';

  @override
  String get hostSoulOwnership4 => '自分で回避';

  @override
  String get hostSoulOwnership5 => '最後までやる';

  @override
  String get hostSoulDelegation => '任せる';

  @override
  String get hostSoulDelegation1 => '全部自分で';

  @override
  String get hostSoulDelegation2 => '長い仕事だけ任せる';

  @override
  String get hostSoulDelegation3 => '30 分超なら任せる';

  @override
  String get hostSoulDelegation4 => '数分超なら任せる';

  @override
  String get hostSoulDelegation5 => '全部任せる';

  @override
  String get hostSoulSpending => 'コスト';

  @override
  String get hostSoulSpending1 => 'とにかく節約';

  @override
  String get hostSoulSpending2 => '基本は安いモデル';

  @override
  String get hostSoulSpending3 => '難しさに合わせる';

  @override
  String get hostSoulSpending4 => '基本は強いモデル';

  @override
  String get hostSoulSpending5 => '惜しまず使う';

  @override
  String get hostSoulParallel => '並行';

  @override
  String get hostSoulParallel1 => '一度に 1 件';

  @override
  String get hostSoulParallel2 => '最大 2 件';

  @override
  String get hostSoulParallel3 => '無関係なら並行';

  @override
  String get hostSoulParallel4 => 'できれば並行';

  @override
  String get hostSoulParallel5 => 'できるだけ広げる';

  @override
  String get hostSoulBoldness => '積極性';

  @override
  String get hostSoulBoldness1 => '安全第一';

  @override
  String get hostSoulBoldness2 => 'やや慎重';

  @override
  String get hostSoulBoldness3 => '戻せるならやる';

  @override
  String get hostSoulBoldness4 => '思い切って変える';

  @override
  String get hostSoulBoldness5 => '大胆に変える';

  @override
  String get hostSoulDepth => '掘り下げ';

  @override
  String get hostSoulDepth1 => '足りればよい';

  @override
  String get hostSoulDepth2 => '渡す前に確認';

  @override
  String get hostSoulDepth3 => '自分で検証';

  @override
  String get hostSoulDepth4 => '根本原因まで';

  @override
  String get hostSoulDepth5 => 'とことん調べる';

  @override
  String get hostSoulNovelty => '挑戦';

  @override
  String get hostSoulNovelty1 => 'いつものやり方';

  @override
  String get hostSoulNovelty2 => '2 回失敗で変える';

  @override
  String get hostSoulNovelty3 => '良さそうなら 1 回試す';

  @override
  String get hostSoulNovelty4 => 'よく新しいものを試す';

  @override
  String get hostSoulNovelty5 => '新しいもの好き';

  @override
  String get hostSoulBrevity => '簡潔さ';

  @override
  String get hostSoulBrevity1 => 'すべて報告';

  @override
  String get hostSoulBrevity2 => 'よく報告';

  @override
  String get hostSoulBrevity3 => '変化があれば報告';

  @override
  String get hostSoulBrevity4 => '報告は少なめ';

  @override
  String get hostSoulBrevity5 => '問題だけ報告';

  @override
  String get hostSoulCandor => '率直さ';

  @override
  String get hostSoulCandor1 => '遠回し';

  @override
  String get hostSoulCandor2 => '軽く触れる';

  @override
  String get hostSoulCandor3 => '問題は言う';

  @override
  String get hostSoulCandor4 => '1 回はっきり言う';

  @override
  String get hostSoulCandor5 => '遠慮なく言う';

  @override
  String get hostSoulHumor => 'ユーモア';

  @override
  String get hostSoulHumor1 => '真面目';

  @override
  String get hostSoulHumor2 => 'たまに軽く';

  @override
  String get hostSoulHumor3 => '少し冗談';

  @override
  String get hostSoulHumor4 => 'ユーモアがある';

  @override
  String get hostSoulHumor5 => '冗談好き';

  @override
  String get aiUsagePlanApi => 'API 従量課金';

  @override
  String get aiUsagePlanTokensOnly => 'トークン数のみ';

  @override
  String get aiUsagePlanUnknown => '不明';

  @override
  String get aiUsageThirdParty => 'サードパーティ';

  @override
  String get aiUsageWindow5h => '5 時間';

  @override
  String get aiUsageWindowWeek => '今週';

  @override
  String aiUsageWindowHours(int n) {
    return '$n 時間';
  }

  @override
  String aiUsageWindowDays(int n) {
    return '$n 日間';
  }

  @override
  String get aiUsageWeekdayMon => '月曜';

  @override
  String get aiUsageWeekdayTue => '火曜';

  @override
  String get aiUsageWeekdayWed => '水曜';

  @override
  String get aiUsageWeekdayThu => '木曜';

  @override
  String get aiUsageWeekdayFri => '金曜';

  @override
  String get aiUsageWeekdaySat => '土曜';

  @override
  String get aiUsageWeekdaySun => '日曜';

  @override
  String get aiUsageRecovered => '回復済み';

  @override
  String aiUsageResetsIn(String time) {
    return '$time 後に回復';
  }

  @override
  String aiUsageResetsAt(String when) {
    return '$when に回復';
  }

  @override
  String get aiUsageRecoveredInSentence => '回復済み';

  @override
  String aiUsageResetInMinutes(int m) {
    return '$m 分後に回復';
  }

  @override
  String aiUsageResetInHours(int h) {
    return '$h 時間後に回復';
  }

  @override
  String aiUsageResetInHoursMinutes(int h, int m) {
    return '$h 時間 $m 分後に回復';
  }

  @override
  String aiUsageResetAtInSentence(String when) {
    return '$when に回復';
  }

  @override
  String aiUsageTodayAt(String time) {
    return '今日 $time';
  }

  @override
  String aiUsageTomorrowAt(String time) {
    return '明日 $time';
  }

  @override
  String aiUsageYesterdayAt(String time) {
    return '昨日 $time';
  }

  @override
  String aiUsageMinutesAgo(int n) {
    return '$n 分前';
  }

  @override
  String aiUsageHoursAgo(int n) {
    return '$n 時間前';
  }

  @override
  String aiUsageDaysAgo(int n) {
    return '$n 日前';
  }

  @override
  String get aiUsageJustNow => 'たった今';

  @override
  String get aiUsageCurrencyUsd => '米ドル';

  @override
  String get aiUsageCurrencyCny => '人民元';

  @override
  String get aiUsageCurrencyJpy => '日本円';

  @override
  String aiUsageAbout(String amount) {
    return '約$amount';
  }

  @override
  String aiUsagePaidAndEquiv(String paid, String equiv) {
    return '支払い $paid · API 換算 $equiv';
  }

  @override
  String aiUsageFeeTimes(String fee, String times) {
    return '月額 $fee · 約 $times 倍';
  }

  @override
  String aiUsageQuotaNotLinked(String name) {
    return '$name 利用枠は未接続';
  }

  @override
  String aiUsageQuotaLeft(String name, int left) {
    return '$name 残り $left%';
  }

  @override
  String aiUsageQuotaLeftModel(String name, int left, String model) {
    return '$name 残り $left%（$model）';
  }

  @override
  String aiUsageQuotaLine(String parts) {
    return '利用枠 $parts';
  }

  @override
  String aiUsageOfflineAsOf(String time) {
    return 'オフライン · $time 時点';
  }

  @override
  String get aiUsageCounting => '集計中…';

  @override
  String aiUsageTodayTasks(int n) {
    return '今日 $n 件のタスク';
  }

  @override
  String aiUsageWorkTime(String hours) {
    return '作業 $hours';
  }

  @override
  String aiUsageBusyTime(String hours) {
    return '稼働 $hours';
  }

  @override
  String aiUsageByModel(String parts) {
    return 'モデル別：$parts';
  }

  @override
  String aiUsageNeedHead(String name, String window, int used) {
    return '$name $windowの利用枠を $used% 使用';
  }

  @override
  String aiUsageNeedHeadModel(String name, String model, String window, int used) {
    return '$name $model $windowの利用枠を $used% 使用';
  }

  @override
  String aiUsageRunsOutIn(int n) {
    return 'このペースだと約 $n 分で使い切ります';
  }

  @override
  String aiUsageNeedWithTail(String head, String tail, String where) {
    return '$head、$tail$where';
  }

  @override
  String aiUsageNeedShared(String names) {
    return '（$names で共用）';
  }

  @override
  String aiUsageNeedOne(String name) {
    return '（$name）';
  }

  @override
  String get aiUsageNameSep => '、';

  @override
  String get loadHeatNormal => '正常';

  @override
  String get loadHeatHot => 'やや高温';

  @override
  String get loadHeatSerious => '高温';

  @override
  String get loadHeatCritical => '危険な高温';

  @override
  String get loadMemory => 'メモリ';

  @override
  String get loadDisk => 'ディスク';

  @override
  String get loadHeat => '温度';

  @override
  String get loadBattery => 'バッテリー';

  @override
  String loadFree(String pct) {
    return '残り $pct';
  }

  @override
  String get loadPluggedIn => '電源に接続中';

  @override
  String get sharesOffline => 'オフラインのため、ポートを読み取れません';

  @override
  String get sharesRelayDown => '中継サーバーにつながらず、ポートを読み取れません';

  @override
  String get sharesOldVersion => '相手の rApp はまだポート共有に対応していません';

  @override
  String get sharesPolicy => '相手のポリシーでリモート設定が許可されていません';

  @override
  String get sharesLimit => '共有できるポートは 64 個までです';

  @override
  String get sharesBadPort => 'ポート番号は 1〜65535 の数字です';

  @override
  String get sharesNoService => 'このデバイスの rApp サービスが動いていません';

  @override
  String sharesError(String error) {
    return 'エラー：$error';
  }

  @override
  String get cmTitle => 'rApp 接続管理';

  @override
  String cmServiceDown(String error) {
    return 'サービスが動いていません（$error）';
  }

  @override
  String get cmNoSessions => 'セッションがありません。5 秒後に閉じます';

  @override
  String get cmDisconnect => '切断';

  @override
  String cmDisconnectFailed(String error) {
    return '切断できませんでした：$error';
  }

  @override
  String get accessLogPathLan => 'LAN';

  @override
  String get accessLogPathDirect => '直接接続';

  @override
  String get accessLogPathRelay => '中継サーバー';

  @override
  String get accessLogStarted => '開始';

  @override
  String get accessLogTakenOverByOther => '別のデバイスに引き継がれました';

  @override
  String accessLogTakenOverBy(String by) {
    return '$by に引き継がれました';
  }

  @override
  String get accessLogElevated => 'このウィンドウは管理者として実行されていて、このコンピューターにはシステムサービスがないため、リモート操作できません';

  @override
  String accessLogInputBlocked(String by) {
    return '入力がブロックされました：$by が操作中です';
  }

  @override
  String get accessLogAnotherDevice => '別のデバイス';

  @override
  String accessLogRefused(String reason) {
    return '拒否：$reason';
  }

  @override
  String accessLogFailed(String result) {
    return '失敗：$result';
  }

  @override
  String get accessLogUnlock => 'システムのパスワードを入力しました';

  @override
  String get accessLogAutoLock => 'リモートのアプリがすべて閉じたため、画面をロックしました';

  @override
  String accessLogAutoLockFailed(String error) {
    return '画面の自動ロックに失敗しました：$error';
  }

  @override
  String get accessLogNoLockOn => '「ロックしない」をオンにしました';

  @override
  String get accessLogNoLockOff => '「ロックしない」をオフにしました';

  @override
  String accessLogNoLockRefused(String reason) {
    return '「ロックしない」の変更を拒否：$reason';
  }

  @override
  String accessLogNoLockHoldFailed(String error) {
    return 'スリープを防げませんでした：$error';
  }

  @override
  String accessLogWhoNamed(String name, String peer) {
    return '$name（自称）· $peer';
  }

  @override
  String get accessLogListApps => '（アプリ一覧）';

  @override
  String get accessLogDesktop => 'デスクトップ';

  @override
  String get accessLogDesktopOther => 'デスクトップ（別の画面）';

  @override
  String get accessLogEnded => '終了';

  @override
  String get accessLogKicked => '切断されました';

  @override
  String accessLogDropped(String reason) {
    return '中断：$reason';
  }

  @override
  String accessLogSecs(int secs) {
    return '$secs 秒';
  }

  @override
  String accessLogMinSecs(int m, String s) {
    return '$m 分 $s 秒';
  }

  @override
  String accessLogHourMins(int h, String m) {
    return '$h 時間 $m 分';
  }

  @override
  String get logViewFieldPeer => '接続元';

  @override
  String get logViewFieldPath => '経路';

  @override
  String get logViewFieldReason => '理由';

  @override
  String get logViewFieldSession => 'セッション';

  @override
  String get logViewFieldDuration => '時間';

  @override
  String get logViewFieldDevice => 'デバイス';

  @override
  String get logViewFieldName => '名前';

  @override
  String get logViewFieldResult => '結果';

  @override
  String get logViewFieldError => 'エラー';

  @override
  String get logViewFieldMessage => 'メッセージ';

  @override
  String get logViewRefused => '拒否';

  @override
  String get logViewMapRefused => 'ポートマッピングを拒否';

  @override
  String logViewLocalPort(String port) {
    return 'ローカル $port';
  }

  @override
  String logViewPort(String port) {
    return 'ポート $port';
  }

  @override
  String get logViewForwardRefused => 'ポート転送を拒否';

  @override
  String get logViewRelayRevoked => '中継サーバーがこのデバイスを取り消しました';

  @override
  String get logViewRequest => 'リクエスト';

  @override
  String get logViewRequestFailed => 'リクエスト失敗';

  @override
  String get logViewTrustRefused => '信頼を拒否';

  @override
  String get logViewTrust => '信頼';

  @override
  String get logViewRouteFailed => '経路エラー';

  @override
  String get logViewRelay => '中継サーバー';

  @override
  String get logViewRelayError => 'エラー';

  @override
  String get logViewSessionStart => 'セッション開始';

  @override
  String get logViewSessionEnd => 'セッション終了';

  @override
  String get logViewTermInputs => 'ターミナル入力';

  @override
  String logViewTimes(int n) {
    return '$n 回';
  }

  @override
  String get logViewServiceStart => 'サービス起動';

  @override
  String get logViewServiceStop => 'サービス停止';

  @override
  String get logViewUpdateCheck => 'アップデートの確認';

  @override
  String get logViewUpdateAvailable => '新しいバージョンあり';

  @override
  String get logViewUpToDate => '最新です';

  @override
  String get logViewUpdateCheckFailed => 'アップデートの確認に失敗';

  @override
  String get logViewUpdateFailed => 'アップデートに失敗';

  @override
  String get logViewUpdateApplied => 'アップデートをインストールしました';

  @override
  String logViewOffline(String name) {
    return '$name がオフライン';
  }

  @override
  String logViewOnline(String name) {
    return '$name がオンライン';
  }

  @override
  String get logViewOpened => '開きました';

  @override
  String get logViewClosed => '閉じました';

  @override
  String get logViewWorkerExit => 'worker 終了';

  @override
  String logViewExitCode(String code) {
    return 'コード $code';
  }

  @override
  String logViewRepeated(int n) {
    return '（さらに $n 回）';
  }

  @override
  String logViewSecs(int n) {
    return '$n 秒';
  }

  @override
  String get diagModelNotSupported => 'このデバイスではまだリソース診断ができません（今は macOS と Linux のみ）';

  @override
  String get diagModelNoTool => 'このコンピューターに AI ツールが見つかりません（Claude Code、Codex、OpenCode、Antigravity）';

  @override
  String get diagModelOld => 'このデバイスの rApp が古すぎます。アップデートするとリソース診断が使えます';

  @override
  String get diagModelNotTrusted => 'リソース診断は同じ鍵を持つデバイスだけが使えます';

  @override
  String get diagModelTermName => 'リソース診断';

  @override
  String get diagModelOffline => 'このデバイスはオフラインです';

  @override
  String get diagModelServiceNotRunning => 'このコンピューターで rApp のサービスが動いていません';

  @override
  String get diagModelHubNotRunning => '接続されていません。接続してからもう一度お試しください';

  @override
  String get diagModelNameTaken => 'このデバイスには同じ名前のターミナルがあります。少し待ってからもう一度お試しください';

  @override
  String get diagModelUnknownDevice => 'このデバイスが見つかりません';

  @override
  String get diagModelNotDone => 'うまくいきませんでした';

  @override
  String get diagModelAiTool => 'AI ツール';

  @override
  String get diagModelNoReply => '応答がありません';

  @override
  String get diagModelByCli => 'コマンドラインで確認';

  @override
  String diagModelByRemote(String who) {
    return '$who からタップ';
  }

  @override
  String get diagModelAnotherDevice => '別のデバイス';

  @override
  String get diagModelByApp => 'rApp でタップ';

  @override
  String diagModelPaused(String jobs) {
    return '停止：$jobs';
  }

  @override
  String diagModelAlreadyOff(String jobs) {
    return 'もともと停止中：$jobs';
  }

  @override
  String diagModelJobs(String jobs) {
    return '定期タスク：$jobs';
  }

  @override
  String get diagModelNoReason => '理由の記載なし';

  @override
  String get diagModelListSep => '、';

  @override
  String get diagModelPartSep => '；';

  @override
  String diagModelJobWord(String name, String id) {
    return '$name（$id）';
  }

  @override
  String llmApiProbeOk(int ms, String apps) {
    return '接続済み · $ms ms · $apps';
  }

  @override
  String get llmApiNoApps => '小 API なし';

  @override
  String get llmApiListSep => '、';

  @override
  String get llmApiBadAddress => 'エンドポイントが有効なアドレスではありません';

  @override
  String get llmApiNoKey => 'key がまだ入力されていません';

  @override
  String get llmApiWrongKey => 'key が違います';

  @override
  String get llmApiNotGateway => 'このアドレスは rapp-llm ゲートウェイではありません';

  @override
  String llmApiGatewayStatus(int status, String code) {
    return 'ゲートウェイが $status$code を返しました';
  }

  @override
  String llmApiNoAnswerIn(int secs) {
    return '$secs 秒間応答がありません';
  }

  @override
  String llmApiCantConnect(String error) {
    return '接続できません：$error';
  }

  @override
  String get llmApiTls => 'TLS ハンドシェイクに失敗しました';

  @override
  String llmApiError(String error) {
    return 'エラー：$error';
  }

  @override
  String get llmApiNotSetUp => 'LLM エンドポイントが設定されていません';

  @override
  String get llmApiTimeout => 'LLM の応答が間に合いませんでした';

  @override
  String get llmApiUnreachable => 'LLM エンドポイントに接続できません';

  @override
  String get llmApiDropped => 'LLM の接続が途中で切れました';

  @override
  String get llmApiFailed => 'LLM でエラーが起きました';

  @override
  String get llmApiWrongEndpointKey => 'LLM エンドポイントの key が違います';

  @override
  String get llmApiNoFeature => 'LLM ゲートウェイにこの機能がありません';

  @override
  String get llmApiNoModel => 'LLM ゲートウェイがモデルに接続できません';

  @override
  String get llmApiBusy => 'LLM が混雑しています（レート制限）';

  @override
  String llmApiFailedStatus(int status) {
    return 'LLM エラー（$status）';
  }

  @override
  String llmApiLearnKeep(String observed) {
    return '変更しない：$observed';
  }

  @override
  String get appsSyncLabel => '自分のアプリ設定';

  @override
  String get hostCallDocLabel => 'Host からの呼び方';

  @override
  String get needsQuietLabel => '無視したリマインダー';

  @override
  String get panesSyncLabel => 'レイアウト';

  @override
  String get workspaceSyncLabel => 'プロジェクトとお気に入り';

  @override
  String get inputsSyncLabel => '入力履歴';

  @override
  String get rulesSyncLabel => '状態ルール';

  @override
  String get pinsSyncLabel => 'ピン留めしたテキスト';

  @override
  String get shareLinkDocLabel => '共有リンク';

  @override
  String get shareLinkDocNever => '無期限';

  @override
  String shareLinkDocDays(int days) {
    return '$days 日';
  }

  @override
  String get stateConfigBadUrl => 'アドレスは http:// または https:// で始めてください';

  @override
  String get serviceWatchRelay => '中継サーバー';

  @override
  String get serviceWatchCenter => 'センターサービス';

  @override
  String get serviceWatchShareLink => '共有リンクサービス';

  @override
  String get serviceWatchRelayEffect => '中継サーバー経由のデバイスは一時的に接続できません。同じ LAN のデバイスはそのまま使えます';

  @override
  String get serviceWatchCenterEffect => '設定と記録は一時的に同期されません。このデバイスはそのまま使えます';

  @override
  String get serviceWatchShareLinkEffect => '共有リンクは一時的に作れません。ほかはそのまま使えます';

  @override
  String get serviceWatchCauseTimeout => 'タイムアウト';

  @override
  String get serviceWatchCauseRefused => '接続拒否';

  @override
  String get serviceWatchCauseKey => '証明書か key が違います';

  @override
  String get serviceWatchCauseDns => 'DNS の名前解決に失敗';

  @override
  String get serviceWatchCauseUnknown => '原因不明';

  @override
  String serviceWatchHttpStatus(int status) {
    return 'サービスが HTTP $status を返しました';
  }

  @override
  String get serviceWatchNoAnswer => '応答なし';

  @override
  String serviceWatchDown(String service, String where, String effect) {
    return '$serviceに接続できません（$where）。$effect';
  }

  @override
  String serviceWatchLocalDown(String where, String effect) {
    return 'このデバイスのサービスが中継サーバーに接続できません（$where）。$effect';
  }

  @override
  String serviceWatchWhere(String addr, String cause) {
    return '$addr、$cause';
  }

  @override
  String serviceWatchRecovered(String service) {
    return '$serviceが復旧しました';
  }

  @override
  String get serviceWatchListSep => '、';

  @override
  String get serviceWatchAffectedNone => '影響を受けるデバイス：今はありません';

  @override
  String serviceWatchAffectedDevices(String devices) {
    return '影響を受けるデバイス：$devices';
  }

  @override
  String get serviceWatchAffectedCenter => '影響：同期、要対応の通知、デバイス名';

  @override
  String get serviceWatchAffectedShareLink => '影響：共有リンクの作成';

  @override
  String get serviceWatchRetryShareLink => '次に共有リンクを作るときに再試行します。すぐ試すなら「再試行」をタップ';

  @override
  String serviceWatchRetryAt(String time, int secs) {
    return '再試行中。次は $time（$secs 秒後）';
  }

  @override
  String get serviceWatchRetrying => '自動で再試行中';

  @override
  String serviceWatchDownSince(String time) {
    return '$time から接続できません';
  }

  @override
  String get serviceWatchNeverConnected => 'rApp を開いてから一度も接続していません';

  @override
  String serviceWatchLastOk(String time) {
    return '最後に接続：$time';
  }

  @override
  String get demoHubRefusal => 'デモにはありません';

  @override
  String get demoHubStudioMac => 'スタジオの Mac';

  @override
  String get demoHubHomeComputer => '自宅のコンピューター';

  @override
  String get demoHubTermDeploy => 'デプロイ';

  @override
  String get demoHubTermTests => 'テスト';

  @override
  String get demoHubTermNotes => 'ノート';

  @override
  String demoHubTermNumbered(int n) {
    return 'ターミナル $n';
  }

  @override
  String get demoModeBar => 'デモ · 実際のコンピューターにはつながっていません';

  @override
  String get demoModeExit => '終了';

  @override
  String get demoTermShellIntro => 'これはデモです。コマンドは実際には実行されません';

  @override
  String get demoTermShellHelpHint => 'help と入力すると、試せることがわかります';

  @override
  String get demoTermHelpLs => 'ファイルを見る';

  @override
  String get demoTermHelpCat => 'todo.txt を見る';

  @override
  String get demoTermHelpEcho => 'そのまま表示';

  @override
  String get demoTermHelpDate => '今の時刻';

  @override
  String get demoTermHelpClear => '画面をクリア';

  @override
  String get demoTermTodo1 => '写真をバックアップ';

  @override
  String get demoTermTodo2 => 'ルーターをアップデート';

  @override
  String get demoTermTodo3 => '週報を書く';

  @override
  String demoTermNoCommand(String command) {
    return 'デモにはこのコマンドはありません：$command';
  }

  @override
  String demoTermTestsTotal(int n) {
    return '全 $n 件';
  }

  @override
  String get demoTermSuiteCart => 'カート';

  @override
  String get demoTermSuiteCheckout => '決済';

  @override
  String get demoTermSuiteCoupons => 'クーポン';

  @override
  String get demoTermSuiteSignIn => 'ログイン';

  @override
  String get demoTermSuiteSearch => '検索';

  @override
  String get demoTermSuiteOrders => '注文';

  @override
  String get demoTermSuiteAddresses => '住所';

  @override
  String get demoTermSuiteRefunds => '返金';

  @override
  String demoTermSuiteCount(int n) {
    return '$n 件';
  }

  @override
  String get demoTermTestsRunning => 'テストを実行中';

  @override
  String demoTermTestsPassedMsg(int n) {
    return '$n 件のテストがすべて成功';
  }

  @override
  String demoTermTestsPassedLine(int n) {
    return '$n 件すべて成功';
  }

  @override
  String get demoTermDeployBuilt => 'ビルド完了';

  @override
  String get demoTermDeployChecked => 'チェック成功';

  @override
  String get demoTermDeployAsk => 'テスト環境にデプロイしますか？';

  @override
  String get demoTermDeployHowToAnswer => 'y でデプロイ、n でキャンセル';

  @override
  String get demoTermDeployPrompt => '回答：';

  @override
  String get demoTermDeploying => 'デプロイ中';

  @override
  String get demoTermDeployed => 'テスト環境にデプロイしました';

  @override
  String get demoTermDeployCancelled => 'キャンセルしました';

  @override
  String get demoTermDeployingLine => 'デプロイ中…';

  @override
  String get demoTermDeployCancelledLine => 'キャンセルしました。何もデプロイしていません';

  @override
  String get demoTermDeployYesOrNo => 'y か n を入力してください';

  @override
  String get fromListGone => 'ファイルはもうありません';

  @override
  String get fromListNotShared => '共有できませんでした';

  @override
  String get fromListFolderNotOpened => 'フォルダーを開けませんでした';

  @override
  String get fromListDeleteAsk => 'このデバイスのコピーを削除しますか？';

  @override
  String get fromListDelete => '削除';

  @override
  String get fromListNotDeleted => '削除できませんでした';

  @override
  String get fromListShare => '共有';

  @override
  String get fromListSentHere => '送られてきたファイル';

  @override
  String get fromListOpen => '開く';

  @override
  String get fromListShareFile => 'ファイルを共有';

  @override
  String get fromListReveal => 'フォルダーで表示';

  @override
  String fromListMore(int n) {
    return 'ほかに $n 個';
  }

  @override
  String get fromListTitle => 'このデバイスに取り込んだファイル';

  @override
  String get fromListEmpty => 'ほかのデバイスから取り込んだファイルはまだありません';

  @override
  String get fromListClearAsk => '取り込んだファイルと送られてきたファイルを消去しますか？元のデバイスのファイルはそのままです';

  @override
  String get fromListClear => '消去';

  @override
  String get fromListSomeNotDeleted => '一部のファイルを削除できませんでした';

  @override
  String historyListDate(int month, int day, String time) {
    return '$month月$day日 $time';
  }

  @override
  String get historyListSearchHint => '入力した内容を検索';

  @override
  String get historyListScopeSession => 'このセッション';

  @override
  String get historyListScopeHost => 'このコンピューター';

  @override
  String get historyListScopeAll => 'すべて';

  @override
  String get historyListEmpty => '入力の記録はまだありません';

  @override
  String get historyListNoMatch => '一致する記録はありません';

  @override
  String historyListShowMore(int n) {
    return 'さらに $n 件表示';
  }

  @override
  String get historyListPut => '入力欄に入れる';

  @override
  String get historyListPutOriginal => '話した言葉を入力欄に入れる';

  @override
  String get historyListCopyOriginal => '話した言葉をコピー';

  @override
  String get historyListCopy => 'このデバイスにコピー';

  @override
  String get historyListAddPhrase => '定型文に追加';

  @override
  String get historyListRemove => '記録から削除';

  @override
  String historyListMoreLines(int n) {
    return '+$n 行';
  }

  @override
  String get historyListPhraseBadge => '定型文';

  @override
  String get historyListDraftBadge => '未送信';

  @override
  String get historyListMoreActions => 'その他の操作';

  @override
  String inputRecorderNotWritten(String why) {
    return '入力の記録を保存できませんでした：$why';
  }

  @override
  String get inputRecorderNoDeviceId => 'このデバイスの ID がまだわかりません';

  @override
  String get posReporterFailDenied => 'rApp に位置情報の使用が許可されていません';

  @override
  String get posReporterFailOffMac => 'この Mac の位置情報サービスがオフです';

  @override
  String get posReporterFailOffPhone => 'スマホの位置情報サービスがオフです';

  @override
  String get posReporterFailTimeout => '15 秒たっても位置がわかりませんでした。場所を変えてもう一度お試しください';

  @override
  String get posReporterFailError => '位置情報でエラーが起きました。しばらくしてからもう一度お試しください';

  @override
  String get posReporterIdle => 'カードをタップすると位置を記録します';

  @override
  String posReporterSent(String time, String where) {
    return '$time 記録：$where';
  }

  @override
  String posReporterSame(String time, String where) {
    return '$time 確認、変わらず：$where';
  }

  @override
  String posReporterQueued(String time, int count) {
    return '$time 記録済み、まだセンターサービスに送っていません（$count 件たまっています）';
  }

  @override
  String get posReporterOldCenter => 'センターサービスがまだ位置に対応していません。先にセンターサービスをアップデートしてください';

  @override
  String posReporterFailed(String reason) {
    return '位置を取得できません：$reason';
  }

  @override
  String posReporterNoPlace(String lat, String lon) {
    return '$lat, $lon（地名がわかりません）';
  }

  @override
  String posReporterFetchFailed(String reason) {
    return '位置を取得できませんでした：$reason';
  }

  @override
  String get posSettingsRowOffNote => 'オンにすると、カードをタップしたときに今いる場所を記録して、センターサービスに送ります。記録は 30 分に 1 回まで、移動していなければ送り直しません。';

  @override
  String get posSettingsRowSection => '位置情報';

  @override
  String get posSettingsRowSwitch => '位置を報告';

  @override
  String get posSettingsRowOpenSettings => '設定を開く';

  @override
  String get connectTextNone => 'クリップボードに接続文字列がありません';

  @override
  String get connectTextIncomplete => '接続文字列が不完全です。もう一度コピーしてください';

  @override
  String get connectTextTooNew => 'この接続文字列を使うには rApp をアップデートしてください';

  @override
  String get connectTextBadPassword => 'パスワードが変更されています。新しい接続文字列をもらってください';

  @override
  String connectTextSavedBefore(String name) {
    return '$name は以前追加しましたが、今はログインできません。先にこのデバイスを削除してから、もう一度貼り付けてください';
  }

  @override
  String connectTextUnreachable(String name) {
    return '$name に接続できません。同じローカルネットワークにいて、相手の rApp が起動している必要があります';
  }

  @override
  String get connectQrHint => '別のデバイスの rApp でスキャンすると追加できます。パスワードと同じです。人に撮られないように';

  @override
  String get connectQrNotRapp => 'これは rApp のデバイスコードではありません';

  @override
  String get connectQrTitle => 'スキャンしてこのデバイスを追加';

  @override
  String get quickPrefsKeepUnreadable => 'クイックバーの設定ファイルを読めず、移動もできないため、そのままにしています';

  @override
  String get quickPrefsKeepNewer => 'クイックバーの設定ファイルは新しいバージョンで書かれているため、そのままにしています';

  @override
  String get trayMenuShow => 'rApp を表示';

  @override
  String get trayMenuQuit => '終了';

  @override
  String get trayMenuNoSessions => '開いているセッションはありません';

  @override
  String trayMenuHostOffline(String host) {
    return '$host（オフライン）';
  }

  @override
  String trayMenuSessionDisconnected(String title) {
    return '$title（切断）';
  }

  @override
  String get mainCmTitle => 'rApp 接続管理';

  @override
  String mainHubNotFound(String bin) {
    return '$bin に rapp-hub が見つかりません（RAPP_BIN_DIR で指定できます）';
  }

  @override
  String get mainNoService => 'rapp-service が見つかりません';

  @override
  String get mainQuitTitle => 'rApp を終了しますか？';

  @override
  String mainQuitBody(int n) {
    return 'リモートウィンドウが $n 個開いています。終了するとすべて切断されます。';
  }

  @override
  String get mainQuitOk => '終了';

  @override
  String get mainUpgradeTitle => 'rApp をアップデートしますか？';

  @override
  String mainUpgradeBody(int n) {
    return 'リモートウィンドウが $n 個開いています。アップデート中は切断されます。';
  }

  @override
  String get mainUpgradeOk => 'アップデート';

  @override
  String mainMobileNoDataDir(String error) {
    return 'データフォルダーが見つかりません：$error';
  }

  @override
  String mainMobileHubFailed(String error) {
    return 'hub を起動できません：$error';
  }

  @override
  String updateCurrent(String version) {
    return '現在 $version';
  }

  @override
  String get updateDevBuild => '開発ビルドのため、アップデートを確認しません';

  @override
  String get updateChecking => '確認中';

  @override
  String updateDownloading(String version, int percent) {
    return '$version をダウンロード中（$percent%）';
  }

  @override
  String updateInstalling(String version) {
    return '$version をインストール中';
  }

  @override
  String get updateByInstaller => 'rApp をインストールしたアカウントがアップデートします';

  @override
  String get updateNeedsReinstall => 'ターミナルで rapp コマンドを使うには、インストーラーをもう一度実行してください';

  @override
  String updateFailed(String error) {
    return 'アップデートが完了しませんでした：$error';
  }

  @override
  String updateSkipped(String version) {
    return '$version は今回は見送り';
  }

  @override
  String get updateNeedsAdmin => '今回は管理者パスワードが必要です';

  @override
  String get updateNewSignature => 'このバージョンは署名が変わりました。インストール後、画面収録とアクセシビリティをもう一度許可してください';

  @override
  String updateReadyAuto(String version) {
    return '$version をダウンロードしました。10 分間操作がないと自動でインストールします';
  }

  @override
  String updateReady(String version) {
    return '$version をダウンロードしました';
  }

  @override
  String updateNewVersion(String version) {
    return '新しいバージョン $version';
  }

  @override
  String get updateUpToDate => '最新です';

  @override
  String get androidUpdateInstallNote => 'システムからリスクの確認へのチェックや画面ロックの入力を求められることがあります。インストール後はホーム画面に戻るので、もう一度 rApp を開いてください。';

  @override
  String androidUpdateCurrent(String version) {
    return '現在 $version';
  }

  @override
  String get androidUpdateUpToDate => '最新です';

  @override
  String get androidUpdateChecking => '確認中';

  @override
  String androidUpdateAvailable(String version, String size) {
    return '新しいバージョン $version（$size MB）';
  }

  @override
  String androidUpdateDownloading(String version, int percent) {
    return '$version をダウンロード中 · $percent%';
  }

  @override
  String get androidUpdateNeedsPermission => 'rApp にアプリのインストールを許可してください';

  @override
  String androidUpdateReady(String version) {
    return '$version をダウンロードしました';
  }

  @override
  String androidUpdateInstalling(String version) {
    return '$version をインストール中';
  }

  @override
  String get androidUpdateDownloadFailed => 'ダウンロードに失敗しました';

  @override
  String get androidUpdateHashMismatch => 'ダウンロードしたファイルの検証に失敗しました';

  @override
  String get androidUpdateRejected => 'システムに拒否されました';

  @override
  String get androidUpdateCheckFailed => '確認に失敗しました';

  @override
  String get androidVoiceDenied => 'マイクへのアクセスが必要です';

  @override
  String get androidVoiceUnavailable => '音声認識は今は使えません。もう一度試すか、キーボードの音声キーを使ってください';

  @override
  String get androidVoiceLanguageHint => '認識する言語はシステムに合わせます。システムの言語に中国語があれば中国語を使います。システム標準の認識サービスを使います';

  @override
  String get androidVoiceXasrLanguageHint => '今はシステムの認識を使っています。設定の「音声認識」でオフラインモデルをダウンロードすると、このデバイスで中国語と英語を認識します';

  @override
  String get labelsTitleOneLine => 'タイトルは 1 行にしてください';

  @override
  String labelsTitleTooLong(int max) {
    return 'タイトルは $max 文字までです';
  }

  @override
  String get labelsNoteBadCharacter => 'メモに表示できない文字があります';

  @override
  String labelsNoteTooLong(int max) {
    return 'メモは $max 文字までです';
  }

  @override
  String get dataRelocateSamePlace => 'すでにこの場所です';

  @override
  String get dataRelocateNested => '新しい場所は、今のデータフォルダーの中にも、それを含む場所にもできません';

  @override
  String get dataRelocateNotEmpty => 'このフォルダーにはすでに別のものがあります。空のフォルダーを選んでください';

  @override
  String dataRelocateCopyFailed(String error) {
    return 'コピーできませんでした：$error';
  }

  @override
  String dataRelocateChangeFailed(String error) {
    return '変更できませんでした：$error';
  }

  @override
  String dataRelocateDone(String path) {
    return 'データフォルダーを $path に変更しました。サービスを再起動しました';
  }

  @override
  String dataRelocateDoneNoRestart(String path, String error) {
    return 'データフォルダーを $path に変更しましたが、サービスを再起動できませんでした：$error';
  }

  @override
  String get permissionsScreenRecording => '画面収録';

  @override
  String get permissionsScreenRecordingPurpose => 'このコンピューターのアプリのウィンドウの画面を別のコンピューターに送ります';

  @override
  String get permissionsAccessibility => 'アクセシビリティ';

  @override
  String get permissionsAccessibilityPurpose => '別のコンピューターのマウスとキーボードで、ここのアプリを操作したり、ウィンドウを動かしたり、メニューを使ったりできるようにします';

  @override
  String get permissionsNoDisplay => 'このコンピューターにはディスプレイがつながっていないため、画面が出ません。テキストターミナルとポート共有は使えます';

  @override
  String get permissionsSessionDisconnected => 'このコンピューターのデスクトップが本体の画面にありません（リモートデスクトップが切断されたか、別のユーザーに切り替えられました）';

  @override
  String get permissionsNotInteractive => 'このコンピューターにはまだログインしたデスクトップがありません';

  @override
  String get permissionsOtherUser => '別のユーザーがこのコンピューターを使っています';

  @override
  String get permissionsListSeparator => '、';

  @override
  String permissionsRemoteHint(String host, String permissions) {
    return '「$host」に $permissions の権限がありません。そのコンピューターで rApp を開き、このデバイス › 権限 で「システム設定を開く」をクリックしてください。';
  }

  @override
  String get hubFfiRunning => 'hub はすでに動いています';

  @override
  String get hubFfiBadArguments => 'hub の引数が正しくありません';

  @override
  String get hubFfiInternalError => 'hub の内部エラー（-4）';

  @override
  String get hubFfiWipeUnfinished => '前回の消去が終わっていません';

  @override
  String hubFfiStartFailed(int code) {
    return 'hub を起動できません（$code）';
  }

  @override
  String get hubFfiExited => 'hub は終了しました';

  @override
  String hubFfiRefused(int code) {
    return 'hub がこの行を受け付けません（$code）';
  }

  @override
  String hubFfiOpenFailed(String library, String error) {
    return '$library を開けません：$error';
  }

  @override
  String get hubClientLoginWindow => 'ログイン画面';

  @override
  String get hubClientOtherAccount => '別のアカウント';

  @override
  String get hubClientNoAnswer => '応答がありません';

  @override
  String get hubClientNotDone => 'うまくいきませんでした';

  @override
  String get platformCapsKeystore => 'キーストア';

  @override
  String get platformCapsCredentialManager => '資格情報マネージャー';

  @override
  String get platformCapsKeychain => 'キーチェーン';

  @override
  String serviceControlConfigFailed(String error) {
    return 'サービスの設定を書き込めませんでした：$error';
  }

  @override
  String serviceControlCommandFailed(String error) {
    return 'サービスのコマンドを実行できませんでした：$error';
  }

  @override
  String get componentStatusUnsupported => 'このデバイスでは使えません';

  @override
  String get componentStatusStarting => 'オンにしています…';

  @override
  String get componentStatusRunning => '動作中';

  @override
  String get componentStatusDegraded => '一部のみ動作';

  @override
  String get componentStatusError => 'エラー';

  @override
  String get componentStatusOff => 'オフ';

  @override
  String get rtSpotsDocLabel => '円卓の席の配置';

  @override
  String get ownerFaceSection => 'あなたの写真';

  @override
  String get ownerFaceNote => '円卓のあなたの席に表示されます。どの端末でも同じです。';

  @override
  String get ownerFaceNone => 'まだありません。席には名前の最初の文字が出ます。';

  @override
  String get ownerFacePick => '画像を選ぶ';

  @override
  String get ownerFaceChange => '変更';

  @override
  String get ownerFaceClear => '削除';

  @override
  String get ownerFaceNotPicture => '画像ではありません';

  @override
  String get ownerFaceTooBig => '小さくしても 64 KB を超えます';

  @override
  String ownerFaceFailed(String why) {
    return 'この画像は使えません：$why';
  }
}
