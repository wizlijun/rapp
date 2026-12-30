// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_a_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class UiAL10nJa extends UiAL10n {
  UiAL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get firstRunConnectable => 'このコンピューターに接続できるようにする';

  @override
  String get firstRunAddDevice => 'もう 1 台のデバイスを追加';

  @override
  String get firstRunFirstTerm => '最初のターミナルを開く';

  @override
  String firstRunDone(int devices, int terms) {
    return '準備完了：$devices 台のデバイスを接続、$terms 個のターミナルを起動';
  }

  @override
  String get firstRunAway => 'Wi-Fi の外からも接続したいですか？';

  @override
  String get firstRunTermHow => 'スマホでこのコンピューターの「ターミナル」をタップし、「新規」をタップ';

  @override
  String get firstRunOpenSettings => 'システム設定を開く';

  @override
  String get firstRunGrantNote => '許可すると、ここが自動で ✓ になります';

  @override
  String get firstRunScan => 'スマホの rApp でスキャン';

  @override
  String get firstRunScanNote => 'パスワードと同じです。人に撮られないように。';

  @override
  String get firstRunShowQr => 'QR コードを表示';

  @override
  String get firstRunCopy => '接続文字列をコピー';

  @override
  String get firstRunPasteNote => 'もう 1 台がコンピューターなら、その「デバイスを追加」に貼り付け';

  @override
  String get hostSettingsOld => 'このデバイスの rApp は古すぎます。アップデートするとここで変更できます。';

  @override
  String get hostSettingsNone => 'このデバイスにはまだホストがいません';

  @override
  String get hostSettingsSoulNote => 'ホストはこれに従いますが、毎回必ずとは限りません。';

  @override
  String get hostSettingsTabProfile => 'プロフィール';

  @override
  String get hostSettingsTabSoul => 'ソウル・マトリクス';

  @override
  String get hostSettingsTabModels => 'モデル';

  @override
  String get hostSettingsTabPatrol => 'パトロール';

  @override
  String get hostSettingsTabPost => '持ち場';

  @override
  String get hostSettingsScopeHint => 'このコンピューターの担当範囲。例：会社のコンピューター、XX 社のプロジェクトとサービスを動かす';

  @override
  String get hostSettingsCronOld => 'このデバイスの rApp は古すぎます。アップデートすると定期タスクを追加できます。';

  @override
  String get hostSettingsPictureUnreadable => 'この画像を読み込めません';

  @override
  String get hostSettingsThisDevice => 'このデバイス';

  @override
  String hostSettingsFileUnreadable(String error) {
    return 'このファイルを読み込めません：$error';
  }

  @override
  String get hostSettingsNotPicture => '開ける画像ではありません';

  @override
  String get hostSettingsOpening => 'ホストの設定を開いています…';

  @override
  String get hostSettingsDeviceNotRead => 'このデバイスの情報をまだ読み込めていません';

  @override
  String hostSettingsHostFileUnreadable(String error) {
    return 'rapp-host.json を読み込めません：$error';
  }

  @override
  String hostSettingsSoulUnreadable(String error) {
    return 'ソウルを読み込めません：$error';
  }

  @override
  String get hostSettingsHostFileHealing => 'ホストの設定ファイルはまだできていません。起動中のホストが 1 分以内に自動で作ります。';

  @override
  String get hostSettingsHostFileMissing => 'ホストのフォルダーにまだ rapp-host.json がありません';

  @override
  String hostSettingsComponentNotSaved(String error) {
    return 'コンポーネントの設定を書き込めませんでした：$error';
  }

  @override
  String hostSettingsNewDirNotReady(String step, String why) {
    return '新しいフォルダーの準備ができていません：$step $why';
  }

  @override
  String hostSettingsNewDirProfileNotSaved(String error) {
    return '新しいフォルダーにプロフィールを書き込めませんでした：$error';
  }

  @override
  String get hostSettingsUnknownError => '不明なエラー';

  @override
  String get hostSettingsComponentBusy => 'コンポーネントの設定を書き込めませんでした：ほかの場所で変更され続けています。もう一度「書き込む」を押してください。';

  @override
  String get hostSettingsPatrolOff => 'パトロールはオフです';

  @override
  String get hostSettingsRoundsUnknown => '前回のパトロール — · 次回 —';

  @override
  String hostSettingsRounds(int ago, int next) {
    return '前回のパトロール $ago 分前 · 次回 $next 分後';
  }

  @override
  String hostSettingsRoundsNextNow(int ago) {
    return '前回のパトロール $ago 分前 · 次回はまもなく';
  }

  @override
  String hostSettingsLeaveAsk(int n) {
    return '書き込んでいない変更が $n か所あります。破棄しますか？';
  }

  @override
  String get hostSettingsKeep => '残す';

  @override
  String get hostSettingsDiscard => '破棄';

  @override
  String get hostSettingsCantRead => 'ホストの設定を読み込めません';

  @override
  String get hostSettingsSoulAverage => '4 グループの平均';

  @override
  String hostSettingsModelsUnreadable(String error) {
    return 'モデルを読み込めません：$error';
  }

  @override
  String get hostSettingsModelsDropBad => '読めない行を削除';

  @override
  String get hostSettingsModelsConfirm => '確定';

  @override
  String hostSettingsModelsErrorLine(int line, String text) {
    return '$line 行目：$text';
  }

  @override
  String hostSettingsModelsErrorLineWhy(int line, String text, String why) {
    return '$line 行目：$text（$why）';
  }

  @override
  String get hostSettingsAddOne => '＋ 追加';

  @override
  String get hostSettingsUses => 'どの作業にどのランクを使うか';

  @override
  String get hostSettingsUsesHint => '例：コードを書くなら「強」';

  @override
  String get hostSettingsPatrolLoop => 'パトロールループ';

  @override
  String get hostSettingsFrequency => 'パトロールの頻度';

  @override
  String hostSettingsEveryMinutes(int n) {
    return '$n 分';
  }

  @override
  String get hostSettingsPromptness => '止まったら報告';

  @override
  String hostSettingsWaitRounds(int n) {
    return '$n 回待つ';
  }

  @override
  String get hostSettingsReports => '呼び出しと報告';

  @override
  String get hostSettingsReportBad => 'トラブル';

  @override
  String get hostSettingsReportBadDesc => '壊れた・止まったら、すぐホストを呼び出す';

  @override
  String get hostSettingsReportRecovered => '復旧';

  @override
  String get hostSettingsReportRecoveredDesc => '直ったときも知らせる';

  @override
  String get hostSettingsReportStatus => 'ステータス';

  @override
  String get hostSettingsReportStatusDesc => 'パトロールごとに 1 行記録';

  @override
  String get hostSettingsReportDecide => '確認待ちに回答あり';

  @override
  String hostSettingsReportDecideDesc(String file) {
    return '$file の項目に回答した';
  }

  @override
  String get hostSettingsReportDaily => '日報';

  @override
  String get hostSettingsReportDailyDesc => '毎日 1 通の日報';

  @override
  String get hostSettingsSchedule => '定期タスク';

  @override
  String get hostSettingsAddLine => '＋ 追加';

  @override
  String hostSettingsSayEvery(String minutes) {
    return '$minutes 分ごと';
  }

  @override
  String hostSettingsSayText(String text) {
    return 'メッセージ：$text';
  }

  @override
  String hostSettingsCronUnreadable(String error) {
    return '定期タスクを読み込めません：$error';
  }

  @override
  String get hostSettingsCronNone => '定期タスクはまだありません';

  @override
  String get hostSettingsCronApproved => '承認しました。30 秒以内に予定どおり動き始めます。';

  @override
  String hostSettingsCronStopFailed(String error) {
    return '止められませんでした：$error';
  }

  @override
  String get hostSettingsCronStopped => 'このタスクは止まりました。ホストはもうオンにできません。';

  @override
  String get hostSettingsScope => '担当範囲';

  @override
  String get hostSettingsScopeUnreadable => 'CORE.md を読み込めません。ファイルを直接開いて確認してください';

  @override
  String get hostSettingsNotSet => '未設定';

  @override
  String get hostSettingsDir => 'ホストのフォルダー';

  @override
  String get hostSettingsDirHint => 'フルパス';

  @override
  String get hostSettingsTool => 'AI ツール';

  @override
  String hostSettingsToolUnguarded(String tool) {
    return '$tool では、ホストがこのコンピュータの rApp のデータを読めるため、承認では止められません。止めるには、サンドボックスをオンにした Claude Code を使ってください';
  }

  @override
  String get hostSettingsStart => '起動コマンド';

  @override
  String get hostSettingsTermName => 'ターミナル名';

  @override
  String get hostSettingsTermNameFollows => '「プロフィール」の名前に合わせて変わります';

  @override
  String get hostSettingsPostNote => 'フォルダーや AI ツールを変えると、ホストのターミナルを一度開き直します';

  @override
  String get hostSettingsWatch => '監視するファイル';

  @override
  String get hostSettingsWatchHint => 'ホストのフォルダーからの相対パス';

  @override
  String get hostSettingsIdentity => '基本情報';

  @override
  String get hostSettingsNameAvatar => '名前とアバター';

  @override
  String get hostSettingsName => '名前';

  @override
  String get hostSettingsCall => 'あなたの呼び名';

  @override
  String get hostSettingsCallUnset => '未設定（オーナーと呼びます）';

  @override
  String get hostSettingsSince => '入社';

  @override
  String get hostSettingsSinceTitle => '入社日';

  @override
  String hostSettingsDateFormat(String today) {
    return '日付は $today の形で書いてください';
  }

  @override
  String get hostSettingsVersion => 'バージョン';

  @override
  String hostSettingsVersionSince(int n, String since) {
    return '第 $n 版 · $since から';
  }

  @override
  String get hostSettingsVersionUp => '＋ 版を上げる';

  @override
  String get hostSettingsWorkload => '作業量';

  @override
  String get hostSettingsPeriodWork => '今期の作業時間';

  @override
  String get hostSettingsPeriodFee => '今期のコスト';

  @override
  String get hostSettingsTotalWork => '累計の作業時間';

  @override
  String get hostSettingsToolSelfWritten => '起動コマンドはあなたが書いたものなので、変えていません';

  @override
  String get hostSettingsRename => '名前を変える';

  @override
  String get hostSettingsChangeAvatar => 'アバターを変える';

  @override
  String get hostSettingsAvatarTooBig => '画像が大きすぎます（最大 512 KB）';

  @override
  String hostSettingsAvatarFailed(String why) {
    return 'アバターを変えられませんでした：$why';
  }

  @override
  String get hostSettingsCallHint => '空欄ならオーナーと呼びます';

  @override
  String get hostSettingsCallAll => 'すべてのホストにこう呼ばせる';

  @override
  String get hostSettingsVersionNote => 'この版で変わったこと';

  @override
  String get hostSettingsVersionNoteHint => '1 行、空欄でも可';

  @override
  String get hostSettingsNoTool => 'このデバイスに使える AI ツールが見つかりません。「その他…」を選んで自分で入力できます';

  @override
  String get hostSettingsProgramHint => 'プログラム名（例：gemini、qwen、kimi）';

  @override
  String get hostSettingsOk => 'OK';

  @override
  String get hostSettingsNoComponents => 'このデバイスのコンポーネントを読み込めません';

  @override
  String get hostSettingsBack => '戻る';

  @override
  String hostSettingsChanges(int n) {
    return '$n か所変更';
  }

  @override
  String get hostSettingsRevert => '元に戻す';

  @override
  String get hostSettingsWriting => '書き込み中';

  @override
  String get hostSettingsWrite => '書き込む';

  @override
  String get hostSettingsOnboard => '着任';

  @override
  String get hostSettingsRetry => '再試行';

  @override
  String get hostSettingsBackToLast => '前回に戻す';

  @override
  String get hostSettingsHowToFix => '直し方';

  @override
  String get hostSettingsRestart => '再着任…';

  @override
  String get hostSettingsOnboardNow => '今すぐ着任';

  @override
  String get hostSettingsReadOnly => 'ホストはこのページを変更できません';

  @override
  String hostSettingsCronWaits(String note) {
    return '$note · 承認待ち';
  }

  @override
  String get hostSettingsCronReject => '却下';

  @override
  String get hostSettingsCronApprove => '承認';

  @override
  String get hostSettingsModelsDefault => 'デフォルト';

  @override
  String hostSettingsModelsAddAt(String vendor, String tier) {
    return '$vendor のモデルを$tierランクに追加';
  }

  @override
  String hostSettingsModelsPickTitle(String maker, String tier) {
    return '$maker · $tierランク';
  }

  @override
  String hostSettingsModelsAddTo(String tier) {
    return '$tierランクに追加';
  }

  @override
  String get hostSettingsModelsAdd => 'モデルを追加';

  @override
  String get hostSettingsMore => 'もっと見る ▾';

  @override
  String get hostSettingsModelsMove => '別のランクへ移す';

  @override
  String hostSettingsTier(String tier) {
    return '$tierランク';
  }

  @override
  String hostSettingsModelsDelete(String model) {
    return '$model を削除';
  }

  @override
  String get hostSettingsOnDuty => '● 勤務中';

  @override
  String get hostSettingsOffDuty => '● 勤務外';

  @override
  String hostSettingsCallChip(String call) {
    return '呼び名：$call';
  }

  @override
  String get hostSettingsCallChipOwner => '呼び名：オーナー';

  @override
  String hostSettingsVersionN(int n) {
    return '第 $n 版';
  }

  @override
  String get hostSettingsUnitDays => '日';

  @override
  String get hostSettingsVitalToday => '今日の作業時間';

  @override
  String get hostSettingsVitalFill => '使用率';

  @override
  String get hostSettingsUnitTimes => '倍';

  @override
  String get hostSettingsVitalAsk => '確認待ち';

  @override
  String get hostSettingsUnitItems => '件';

  @override
  String hostSettingsDaysOnDuty(String avg) {
    return '14 日間の勤務 · 平均 $avg';
  }

  @override
  String get computeTodayHead => '工数 / 稼働';

  @override
  String get computeTodayTip => '工数は各タスクの時間の合計、稼働は何かのタスクが動いていた実際の時間です。工数が稼働より長いのは、タスクが並行して動いていたからです。';

  @override
  String computeTodayPaidEquiv(String real, String equiv) {
    return '実費 $real · 換算 $equiv';
  }

  @override
  String get computeTodayBackfilling => '集計中のため含めていません';

  @override
  String get computeTodayOfflineNotToday => 'オフライン · 今日の数字ではないため含めていません';

  @override
  String get computeTodayStale => '30 分以上更新がないため含めていません';

  @override
  String computeTodayOfflineAt(String time) {
    return 'オフライン · $time 時点の数字';
  }

  @override
  String get computeTodayOtherZone => '向こうはタイムゾーンが違うため、こちらの今日で数え直しました';

  @override
  String computeTodayCountedElsewhere(int n) {
    return '$n 件のタスクは別のデバイスで集計済み';
  }

  @override
  String get computeTodayNotTodayThere => '向こうは今日ではないため含めていません';

  @override
  String computeTodayDateThere(String date) {
    return '向こうは $date のため含めていません';
  }

  @override
  String get computeTodayTheirDay => '向こうの今日で集計';

  @override
  String get computeTodayCounting => '集計中…';

  @override
  String get computeTodayNothingNew => '今日の新しい数字はありません';

  @override
  String computeTodayTasks(int n) {
    return 'タスク $n 件';
  }

  @override
  String computeMenuTasks(int n) {
    return 'タスク $n 件';
  }

  @override
  String computeMenuUpdated(String when) {
    return '更新 $when';
  }

  @override
  String get computeMenuRefreshing => '更新中…';

  @override
  String get computeMenuRefresh => '更新';

  @override
  String computeMenuRefreshAt(String when) {
    return '更新 · 最終更新 $when';
  }

  @override
  String computeMenuFailed(String names) {
    return '読み取れません：$names';
  }

  @override
  String get computeMenuListSep => '、';

  @override
  String computeMenuSummed(int n) {
    return '$n 台の合計です。同じタスクは 1 回だけ数えます';
  }

  @override
  String aiUsageCardStale(String when) {
    return '最終更新 $when、期限切れ';
  }

  @override
  String get aiUsageCardSep => '、';

  @override
  String aiUsageCardSemantics(String label) {
    return 'AI 使用量、$label';
  }

  @override
  String get aiUsageCardQuota => '利用枠';

  @override
  String get aiUsageSourceThisDevice => 'このデバイス';

  @override
  String aiUsageSettingsLinkText(String name) {
    return '接続すると、rApp が $name のステータスライン設定を変更し、利用枠を rApp に渡すようにします。元のステータスラインはそのまま表示されます。元に戻すには「元に戻す」を押すと、設定が元どおりになります。';
  }

  @override
  String get aiUsageSettingsFeeNotNumber => '月額は数字で入力してください';

  @override
  String get aiUsageSettingsStale => '別のデバイスが変更したばかりです。最新の設定に切り替えました。もう一度変更してください。';

  @override
  String get aiUsageSettingsSaved => '保存しました';

  @override
  String aiUsageSettingsFailed(String error) {
    return 'できませんでした：$error';
  }

  @override
  String aiUsageSettingsLinkTitle(String name) {
    return '$name の利用枠を接続';
  }

  @override
  String get aiUsageSettingsLink => '接続';

  @override
  String aiUsageSettingsLinked(String name) {
    return '$name の利用枠を接続しました';
  }

  @override
  String get aiUsageSettingsLinkFailed => '接続できませんでした';

  @override
  String get aiUsageSettingsRestoreFailed => '元に戻せませんでした';

  @override
  String aiUsageSettingsRestored(String name) {
    return '$name のステータスライン設定を元に戻しました';
  }

  @override
  String get aiUsageSettingsClearStats => '統計データを消去';

  @override
  String get aiUsageSettingsClearText => 'このデバイスのタスク明細と日ごとの集計が削除されます。元に戻せません。利用枠と設定はそのままです。';

  @override
  String get aiUsageSettingsClear => '消去';

  @override
  String get aiUsageSettingsCleared => '統計データを消去しました';

  @override
  String aiUsageSettingsTitle(String device) {
    return '$device · AI 使用量';
  }

  @override
  String get aiUsageSettingsNoTools => 'AI コマンドラインツールはまだ見つかっていません';

  @override
  String get aiUsageSettingsCurrency => '表示通貨';

  @override
  String get aiUsageSettingsSave => '保存';

  @override
  String get aiUsageSettingsRefreshNow => '今すぐ更新';

  @override
  String get aiUsageSettingsRefreshed => '更新しました';

  @override
  String get aiUsageSettingsUnsupported => 'まだ集計に対応していません';

  @override
  String get aiUsageSettingsNotFound => '見つかりません';

  @override
  String get aiUsageSettingsFoundUnsupported => '見つかりました · まだ集計に対応していません';

  @override
  String aiUsageSettingsFoundUsed(String ago) {
    return '見つかりました · 最終使用 $ago';
  }

  @override
  String get aiUsageSettingsFound => '見つかりました';

  @override
  String get aiUsageSettingsUnknown => '不明';

  @override
  String aiUsageSettingsAuto(String plan) {
    return '自動：$plan';
  }

  @override
  String get aiUsageSettingsPlan => 'プラン';

  @override
  String get aiUsageSettingsFee => '月額';

  @override
  String get aiUsageSettingsOptional => '（任意）';

  @override
  String get aiUsageSettingsQuota => '利用枠';

  @override
  String get aiUsageSettingsLinkedState => '接続済み';

  @override
  String get aiUsageSettingsUnlinkedState => '未接続';

  @override
  String get aiUsageSettingsRestore => '元に戻す';

  @override
  String get aiUsageSettingsAutoRead => '自動で読み取り';

  @override
  String get aiUsageSettingsNoTokens => 'トークンは今は読み取れないため、工数だけを集計します';

  @override
  String get aiUsageDetailErrorKey => 'タスク明細は同じ鍵を持つデバイスにだけ表示されます';

  @override
  String get aiUsageDetailErrorOff => 'AI 使用量はオフです';

  @override
  String get aiUsageDetailErrorNoData => '集計中です。しばらくしてからもう一度見てください';

  @override
  String get aiUsageDetailErrorOld => 'このデバイスの rApp は古すぎます';

  @override
  String aiUsageDetailErrorOther(String error) {
    return '読み取れませんでした：$error';
  }

  @override
  String aiUsageDetailTitle(String device) {
    return '$device · AI 使用量';
  }

  @override
  String get aiUsageDetailRefreshing => '更新中…';

  @override
  String get aiUsageDetailRefresh => '更新';

  @override
  String get aiUsageDetailTabOverview => '概要';

  @override
  String get aiUsageDetailTabTasks => 'タスク';

  @override
  String get aiUsageDetailTabDaily => '日ごと';

  @override
  String get aiUsageDetailEmpty => 'AI 使用量がオフか、まだデータがありません';

  @override
  String get aiUsageDetailUnknown => '不明';

  @override
  String get aiUsageDetailPayg => '従量課金のため利用枠はありません';

  @override
  String get aiUsageDetailTokensOnly => 'トークンのみ集計';

  @override
  String get aiUsageDetailQuotaUnlinked => '利用枠は未接続';

  @override
  String get aiUsageDetailOfflineNoQuota => 'デバイスがオフラインのため、利用枠は表示しません';

  @override
  String get aiUsageDetailNoQuotaYet => '利用枠はまだ読み取れていません';

  @override
  String aiUsageDetailRefreshedAgo(String when, String ago) {
    return '最終更新 $when（$ago）';
  }

  @override
  String get aiUsageDetailNotReadYet => 'まだ読み取れていません';

  @override
  String get aiUsageDetailRecovered => '回復済み';

  @override
  String aiUsageDetailUsed(int pct) {
    return '$pct% 使用';
  }

  @override
  String aiUsageDetailUsedReset(int pct, String reset) {
    return '$pct% 使用 · $reset';
  }

  @override
  String get aiUsageDetailNeverUsed => '未使用';

  @override
  String aiUsageDetailWindowRecovered(String window) {
    return '$window 回復済み';
  }

  @override
  String aiUsageDetailWindowUsed(String window, int pct) {
    return '$window $pct% 使用';
  }

  @override
  String aiUsageDetailWindowUsedReset(String window, int pct, String reset) {
    return '$window $pct% 使用（$reset）';
  }

  @override
  String aiUsageDetailEta(String window, String min) {
    return '↑ このペースだと、$windowの枠は約 $min 分で使い切ります';
  }

  @override
  String aiUsageDetailRefreshedAgoNoNew(String when, String ago) {
    return '最終更新 $when（$ago）。その後、新しいデータはありません';
  }

  @override
  String aiUsageDetailRefreshedAt(String when) {
    return '最終更新 $when';
  }

  @override
  String get aiUsageDetailCounting => '集計中…';

  @override
  String get aiUsageDetailNoSubs => '集計中のサブスクリプションはありません';

  @override
  String get aiUsageDetailToday => '今日';

  @override
  String get aiUsageDetailThisWeek => '今週';

  @override
  String get aiUsageDetailThisMonth => '今月';

  @override
  String get aiUsageDetailTasks => 'タスク';

  @override
  String get aiUsageDetailWork => '工数';

  @override
  String get aiUsageDetailBusy => '稼働';

  @override
  String get aiUsageDetailCacheRead => 'キャッシュ読み取り';

  @override
  String get aiUsageDetailCost => 'コスト';

  @override
  String get aiUsageDetailEquivNote => '≈ は API 価格での換算です。サブスクリプションの請求額ではありません';

  @override
  String get aiUsageDetailRateNote => '概算：固定レートで換算';

  @override
  String get aiUsageDetailUnpriced => '価格のないモデルがあり、そのコストは含めていません';

  @override
  String aiUsageDetailPricedAt(String date) {
    return '価格は $date 時点の公式価格です';
  }

  @override
  String get aiUsageDetailAll90 => 'すべて（90 日）';

  @override
  String get aiUsageDetailSort => '並べ替え';

  @override
  String get aiUsageDetailRecent => '最近';

  @override
  String get aiUsageDetailLoading => '読み込み中…';

  @override
  String get aiUsageDetailNoTasks => 'この期間のタスクはありません';

  @override
  String get aiUsageDetailOpenTerm => '● = まだ開いているターミナル';

  @override
  String get aiUsageDetailOpenTermJump => '● = まだ開いているターミナル。タスクを開くとそこへ移動できます';

  @override
  String get aiUsageDetailUntitled => '（無題）';

  @override
  String aiUsageDetailTokens(String input, String cacheWrite, String cacheRead, String output) {
    return '入力 $input · キャッシュ書き込み $cacheWrite · キャッシュ読み取り $cacheRead · 出力 $output';
  }

  @override
  String aiUsageDetailStartLast(String start, String last) {
    return '$start 開始 · 最終アクティビティ $last';
  }

  @override
  String get aiUsageDetailNoTokens => 'トークンは読み取れないため、工数だけを集計します';

  @override
  String aiUsageDetailModelLine(String model, String tokens, String cost) {
    return '$model：$tokens · $cost';
  }

  @override
  String aiUsageDetailSubtasks(String tokens, String cost) {
    return 'うちサブタスク $tokens · $cost';
  }

  @override
  String get aiUsageDetailGoToTerm => 'このターミナルへ';

  @override
  String get aiUsageDetailLast30 => '過去 30 日';

  @override
  String aiUsageDetailMonth(int year, int month) {
    return '$year年$month月';
  }

  @override
  String get aiUsageDetailTotal30 => '30 日の合計';

  @override
  String aiUsageDetailMonthTotal(int month) {
    return '$month月の合計';
  }

  @override
  String get aiUsageDetailOlder => '前の月';

  @override
  String get aiUsageDetailNewer => '次の月';

  @override
  String get aiUsageDetailPickBar => '棒をタップするとその日を表示';

  @override
  String get aiUsageDetailNoRecords => 'この期間の記録はありません';

  @override
  String get aiUsageDetailDate => '日付';

  @override
  String aiUsageDetailCacheReadApart(String tokens) {
    return 'キャッシュ読み取り（別計上）：$tokens';
  }

  @override
  String loadRowSemantics(String headroom, String word) {
    return '余力 $headroom、$word';
  }

  @override
  String get loadRowHeadroom => '余力';

  @override
  String loadRowFullInHours(int n) {
    return '約 $n 時間で満杯';
  }

  @override
  String loadRowFullInMinutes(int n) {
    return '約 $n 分で満杯';
  }

  @override
  String get loadRowMemory => 'メモリ';

  @override
  String loadRowInTerm(String term) {
    return '（ターミナル $term）';
  }

  @override
  String loadRowCoresLoad(String cores, String load) {
    return '（$cores コア、負荷 $load）';
  }

  @override
  String loadRowCores(String cores) {
    return '（$cores コア）';
  }

  @override
  String loadRowLoad(String load) {
    return '（負荷 $load）';
  }

  @override
  String loadRowMemFree(String avail, String total) {
    return '残り $avail / $total';
  }

  @override
  String get loadRowPluggedIn => '電源に接続中';

  @override
  String get loadRowDataFolder => 'データフォルダー';

  @override
  String get loadRowUpdateCache => 'アップデートのキャッシュ';

  @override
  String get loadRowHomeFolder => 'ホームフォルダー';

  @override
  String loadRowTermPath(String path, int n) {
    return '$path（ターミナル $n 個）';
  }

  @override
  String get loadRowListSep => '、';

  @override
  String get loadRowUnreadable => '読み取れません';

  @override
  String loadRowDiskFree(String avail) {
    return '残り $avail';
  }

  @override
  String loadRowDiskFreeShare(String avail, String pct) {
    return '残り $avail ($pct)';
  }

  @override
  String loadRowInodeFree(int pct) {
    return 'inode 残り $pct%';
  }

  @override
  String get loadRowDisk => 'ディスク';

  @override
  String loadRowCovers(String cover) {
    return '対象：$cover';
  }

  @override
  String get loadRowHeat => '温度';

  @override
  String get loadRowBattery => 'バッテリー';

  @override
  String get loadRowTopProcesses => '使用量の多いプロセスを表示';

  @override
  String get loadRowFindCause => '原因を調べる';

  @override
  String get lifecycleHubExited => 'rapp-hub が終了しました';

  @override
  String get lifecycleHubRestartFailed => 'rapp-hub を再起動できませんでした。アプリを開き直してみてください';

  @override
  String get lifecycleSessionEnded => 'このセッションは終了しました';

  @override
  String get lifecycleTakeBack => '取り戻す';

  @override
  String get lifecycleReconnect => '再接続';

  @override
  String get lifecycleWindowElsewhere => 'このウィンドウは別のデバイスで開かれています';

  @override
  String lifecycleWindowOn(String device) {
    return 'このウィンドウは $device で開かれています';
  }

  @override
  String get lifecycleOpenElsewhere => '別のデバイスで開いています';

  @override
  String lifecycleOpenOn(String device) {
    return '$device で開いています';
  }

  @override
  String get lifecycleDropUser => '切断しました';

  @override
  String get lifecycleDropBackground => 'バックグラウンドに移りました';

  @override
  String get lifecycleDropFolded => '全体ビューで折りたたみました';

  @override
  String get lifecycleDropRemoteQuit => '接続先でアプリが閉じられました';

  @override
  String get lifecycleDropPasswordChanged => '相手がパスワードを変更しました。もう一度入力してください';

  @override
  String get lifecycleDropPasswordRequired => 'パスワードが必要です';

  @override
  String get lifecycleDropBadPassword => 'パスワードが違います';

  @override
  String get lifecycleDropRelayNotSet => '中継サーバーが未設定です。ID@IP で追加してください';

  @override
  String get lifecycleDropRelayUnreachable => '中継サーバーに接続できません';

  @override
  String get lifecycleDropRelayIdentity => '中継サーバーの身元が一致しません。アクセスポイントと key を確認してください';

  @override
  String get lifecycleDropKeyChanged => '中継サーバーの key が変わりました。「このデバイス」→ 新しい key を入力してください';

  @override
  String get lifecycleDropBadKey => 'key が違います';

  @override
  String get lifecycleDropHostKeyMismatch => '相手のデバイスキーが変わりました';

  @override
  String get lifecycleDropNotTrusted => '相手はまだこのデバイスを認めていません。相手の QR コードをもう一度スキャンするか、相手のデバイスのパスワードでもう一度追加してください。';

  @override
  String get lifecycleDropUnknownId => '接続できません：相手の電源が切れているか、この ID がもう使われていない可能性があります';

  @override
  String get addDeviceNoSuchId => 'この ID は見つかりません。番号を確認してください';

  @override
  String get lifecycleDropIdGone => 'この ID はもうありません。デバイス一覧から削除するか、そのデバイスをもう一度追加してください。';

  @override
  String get lifecycleDropBadAddress => 'アクセスポイントのアドレスが正しくありません';

  @override
  String get lifecycleDropLocked => '失敗が多すぎます。しばらくしてからもう一度お試しください';

  @override
  String lifecycleDropLockedFor(int seconds) {
    return '失敗が多すぎます。$seconds 秒後にもう一度お試しください';
  }

  @override
  String get lifecycleDropRelayLimit => '中継サーバーの上限を超えました。しばらくしてからもう一度お試しください';

  @override
  String get lifecycleDropRelayClosed => '中継サーバーは新しいデバイスを受け付けていません';

  @override
  String get lifecycleDropPeerOffline => '相手はオフラインです';

  @override
  String get lifecycleDropNoAddress => 'アドレスがありません。ID@IP でもう一度追加してください';

  @override
  String get lifecycleDropTimeout => '接続がタイムアウトしました';

  @override
  String get lifecycleDropNetworkDown => 'ネットワークが切れました';

  @override
  String get lifecycleDropGuiNotConnected => 'このデバイスはセッションに接続できませんでした';

  @override
  String get lifecyclePasswordHint => '相手のコンピューターのデバイスのパスワードを入力してください（そのコンピューターの「このデバイス」ページにあります。ログインのパスワードではありません）';

  @override
  String get lifecycleTimeoutRelayHint => '接続がタイムアウトしました。原因はまだわかりません。相手がオンラインで ID が正しいことを確認し、中継サーバーのアクセスポイント、ネットワークの分離、ファイアウォールが中継サーバーのポートを許可しているかを確認してください。';

  @override
  String get lifecycleUdpListenPort => 'UDP の待ち受けポート（相手の設定に従います）';

  @override
  String lifecycleTimeoutDirectHint(String udp) {
    return '接続がタイムアウトしました。原因はまだわかりません。相手がオンラインで ID/IP が正しいことを確認し、ネットワークの分離を確認して、相手とネットワークのファイアウォールで rApp の $udp を許可してください。';
  }

  @override
  String get lifecycleReconnecting => '再接続中…';

  @override
  String lifecycleReasonThenReconnecting(String reason) {
    return '$reason。再接続中…';
  }

  @override
  String lifecycleSentenceThenReconnecting(String reason) {
    return '$reason再接続中…';
  }

  @override
  String get lifecycleWaitRelay => '中継サーバーに接続できません。つながったら自動で再接続します';

  @override
  String get lifecycleWaitPeer => '相手はオフラインです。オンラインになったら自動で接続します';

  @override
  String get lifecycleWaitPeerNetwork => '相手のネットワークにつながりません。再試行中…';

  @override
  String get inventoryTierWaiting => 'あなた待ち';

  @override
  String get inventoryTierFault => 'エラー';

  @override
  String get inventoryTierDone => '完了';

  @override
  String get inventoryTierWorking => '作業中';

  @override
  String get inventoryTierIdle => '待機中';

  @override
  String get inventoryUnderAMinute => '1 分未満';

  @override
  String inventoryMinutes(int n) {
    return '$n 分';
  }

  @override
  String inventoryHours(int n) {
    return '$n 時間';
  }

  @override
  String inventoryDays(int n) {
    return '$n 日';
  }

  @override
  String inventoryOpenFor(String span) {
    return '開いてから $span';
  }

  @override
  String get inventoryHowParked => '折りたたみ';

  @override
  String get inventoryHowEnded => '終了';

  @override
  String get inventoryHowExited => 'プロセス終了';

  @override
  String get inventoryHowDropped => '切断';

  @override
  String inventoryEndedAgo(String span, String how) {
    return '$span前に$how';
  }

  @override
  String get inventoryLineOpen => '開いた';

  @override
  String get inventoryLineResumeLatest => '再開（最後の会話）';

  @override
  String get inventoryLineResume => '再開';

  @override
  String inventoryLineSaid(String text) {
    return '入力：$text';
  }

  @override
  String get inventoryLineCommandNotKept => 'コマンド 1 件（記録なし）';

  @override
  String inventoryLineCommand(String text) {
    return 'コマンド：$text';
  }

  @override
  String get inventoryLineKeys => 'キーボード入力あり';

  @override
  String inventoryLineProgram(String program) {
    return 'プログラム：$program';
  }

  @override
  String inventoryLineStop(String state) {
    return '停止：$state';
  }

  @override
  String inventoryLineLost(int n) {
    return '$n 件が失われました';
  }

  @override
  String get inventoryLineFull => '記録がいっぱいです。これ以降は再開と終了だけを記録します';

  @override
  String get inventoryListViewRecord => '記録を見る';

  @override
  String get inventoryListParked => '折りたたみ済み';

  @override
  String get inventoryListHistory => '履歴';

  @override
  String inventoryListErrorRetry(String device, String error) {
    return '$device：$error · タップして再試行';
  }

  @override
  String get inventoryListMore => 'さらに表示';

  @override
  String get inventoryListResume => '再開';

  @override
  String get inventoryListParkBusy => 'プログラムはまだ作業中か、あなたを待っています。折りたたむと中断されます。それでも折りたたみますか？';

  @override
  String get logModelPeerTooOld => '相手の rApp が古いため、ログを表示できません';

  @override
  String get logScreenUnreachable => '接続できない';

  @override
  String get logScreenRefused => '拒否された';

  @override
  String get logScreenFault => 'サービスのエラー';

  @override
  String logScreenYesterday(String time) {
    return '昨日 $time';
  }

  @override
  String get logScreenBack => '‹ 戻る';

  @override
  String get logScreenTitle => 'ログ';

  @override
  String get logScreenSearch => '検索…';

  @override
  String get logScreenRefresh => '更新';

  @override
  String get logScreenOpenFolder => 'フォルダーを開く';

  @override
  String get logScreenThisDevice => 'このデバイス';

  @override
  String get logScreenNoneIn24h => '24 時間以内はなし';

  @override
  String get logScreenProblemsOnly => '問題のみ';

  @override
  String get logScreenAll => 'すべて';

  @override
  String get logScreenSource => 'ソース：';

  @override
  String logScreenStartupOutput(String arrow) {
    return '起動時の出力 $arrow';
  }

  @override
  String logScreenAround(String span) {
    return '前後 1 分$span';
  }

  @override
  String get logScreenAroundClose => '× 戻る';

  @override
  String logScreenPendingNew(int n) {
    return '新着 $n 件';
  }

  @override
  String get logScreenLoading => '読み込み中…';

  @override
  String get logScreenLoadOlder => 'さらに古いものを読み込む';

  @override
  String get logScreenNoOlder => 'これより古いものはありません';

  @override
  String get logScreenSeeAround => '前後 ±1 分を見る';

  @override
  String get debugPanelTitle => 'デバッグ';

  @override
  String debugPanelFps(int fps) {
    return '画面 $fps fps';
  }

  @override
  String diagPauseOn(String jobs) {
    return 'Host の定期タスクを一時停止します：$jobs。';
  }

  @override
  String diagPauseOff(String jobs) {
    return 'すでに停止中のものはそのままです：$jobs。';
  }

  @override
  String get diagPauseRestore => 'あとで再開するには、Host の設定でオンにしてください。';

  @override
  String get diagListSeparator => '、';

  @override
  String get diagFailed => 'うまくいきませんでした';

  @override
  String get diagPromptSaved => 'プロンプトを保存しました。次の分析から使います';

  @override
  String diagTitle(String device) {
    return 'リソース診断 · $device';
  }

  @override
  String get diagAgain => 'もう一度分析';

  @override
  String get diagEditPrompt => 'プロンプトを編集';

  @override
  String get diagRunLog => '実行記録';

  @override
  String get diagStarting => '開始中…';

  @override
  String get diagNoRun => 'まだ分析していません';

  @override
  String diagWaiting(String device, String terminal, String tool) {
    return '$device でターミナル「$terminal」を開きました。$tool が分析中です。対策案ができるとここに表示されます。';
  }

  @override
  String diagLookFailed(String error) {
    return '今回は確認できませんでした：$error';
  }

  @override
  String diagBadPlans(String why) {
    return 'AI が書いた対策案を rApp が読み取れません：$why';
  }

  @override
  String get diagNoReason => '理由の記載なし';

  @override
  String get diagBadRetry => '「もう一度分析」を押して、書き直させてください。';

  @override
  String get diagNoPlans => 'AI は対策案を書きませんでした';

  @override
  String diagDoneAt(String time) {
    return '実行済み · $time';
  }

  @override
  String get diagApply => '実行';

  @override
  String get diagAdvice => 'アドバイス · rApp は代わりに実行しません';

  @override
  String diagEffect(String effect) {
    return '実行後：$effect';
  }

  @override
  String diagPausesJobs(String jobs) {
    return '一時停止する定期タスク：$jobs';
  }

  @override
  String diagApplyFailed(String error) {
    return '実行できませんでした：$error';
  }

  @override
  String get diagPromptReset => 'デフォルトに戻しました';

  @override
  String get diagPromptHelp => 'AI ツールは分析するときにこの文章に従います。読み取った数値、定期タスク、対策案の書き方は rApp が後ろに付け足すので、書かなくてかまいません。';

  @override
  String get diagPromptDefault => 'デフォルトに戻す';

  @override
  String get diagSave => '保存';

  @override
  String get diagRunLogEmpty => 'まだ対策案を実行していません';

  @override
  String diagPlanNumber(String n) {
    return '対策案 $n';
  }

  @override
  String get diagSucceeded => '成功';

  @override
  String get diagFailedShort => '失敗';

  @override
  String get hostCronDaily => '毎日';

  @override
  String get hostCronWeekdays => '平日';

  @override
  String get hostCronWeekly => '毎週';

  @override
  String get hostCronEvery => '一定の間隔で';

  @override
  String get hostCronOnce => '1 回だけ';

  @override
  String get hostCronOwnExpr => 'cron 式を自分で書く';

  @override
  String get hostCronSun => '日曜日';

  @override
  String get hostCronMon => '月曜日';

  @override
  String get hostCronTue => '火曜日';

  @override
  String get hostCronWed => '水曜日';

  @override
  String get hostCronThu => '木曜日';

  @override
  String get hostCronFri => '金曜日';

  @override
  String get hostCronSat => '土曜日';

  @override
  String get hostCronMinutes => '分';

  @override
  String get hostCronHours => '時間';

  @override
  String get hostCronDays => '日';

  @override
  String get hostCronBadTime => '時刻は 09:00 のように書いてください';

  @override
  String get hostCronBadEvery => '間隔には 0 より大きい数を書いてください';

  @override
  String get hostCronBadAt => '日時は 2026-12-12 15:00 のように書いてください';

  @override
  String get hostCronNoSuchTime => 'その日時はありません';

  @override
  String get hostCronBadExpr => 'cron 式は 5 つの欄で書きます：分 時 日 月 曜日';

  @override
  String get hostCronNeedCommand => 'コマンドを書いてください';

  @override
  String get hostCronNeedMessage => '送る内容を書いてください';

  @override
  String get hostCronOneLine => '1 行だけ書けます';

  @override
  String get hostCronNameTooLong => '名前は 40 文字までです';

  @override
  String get hostCronTime => '時刻';

  @override
  String get hostCronAddTitle => '定期タスクを追加';

  @override
  String get hostCronEditTitle => '定期タスクを編集';

  @override
  String get hostCronName => '名前';

  @override
  String get hostCronNameHint => '例：ログを見る';

  @override
  String get hostCronWhen => 'いつ';

  @override
  String get hostCronDay => '曜日';

  @override
  String get hostCronEveryLabel => '間隔';

  @override
  String get hostCronUnit => '単位';

  @override
  String get hostCronAt => '日時';

  @override
  String get hostCronExpr => 'cron 式';

  @override
  String get hostCronWhat => '内容';

  @override
  String get hostCronSendLine => 'ホストにメッセージを送る';

  @override
  String get hostCronRunCommand => 'コマンドを実行';

  @override
  String get hostCronCommand => 'コマンド';

  @override
  String get hostCronMessage => 'メッセージ';

  @override
  String get hostCronCommandHint => 'ホストのフォルダーで実行。例：./backup.sh';

  @override
  String get hostCronMessageHint => '例：昨日のログを見て';

  @override
  String get hostCronCommandNote => '失敗したときだけホストを呼び出すので、ホストの利用枠を使いません';

  @override
  String get hostCronDelete => '削除';

  @override
  String get hostCronOk => 'OK';

  @override
  String get hostOnboardDoes => 'rApp が行うこと：フォルダーと説明ファイル 8 つを作る、ホストのスキルを入れる、ホストのコンポーネントをオンにする、ホストのターミナルを開く';

  @override
  String get hostOnboardDone => 'ホストが着任しました。起動中です';

  @override
  String get hostOnboardTitleWho => '名前';

  @override
  String get hostOnboardTitleWhere => '着任先';

  @override
  String get hostOnboardTitleStart => '着任';

  @override
  String get hostOnboardStepDir => 'フォルダーを作る';

  @override
  String get hostOnboardStepConfig => 'rapp-host.json とプロフィールを書く';

  @override
  String get hostOnboardStepDocs => '説明ファイル 8 つを書く';

  @override
  String get hostOnboardStepSkills => 'ホストのスキルを入れる';

  @override
  String get hostOnboardStepComponent => 'ホストのコンポーネントをオンにしてターミナルを開く';

  @override
  String hostOnboardStepMore(String step, String more) {
    return '$step：$more';
  }

  @override
  String hostOnboardCantRead(String error) {
    return 'このデバイスを読み込めません：$error';
  }

  @override
  String hostOnboardFailed(String why) {
    return '着任できませんでした：$why';
  }

  @override
  String get hostOnboardNoReason => 'デバイスから理由が返ってきませんでした';

  @override
  String get hostOnboardFrequencyStale => 'パトロールの頻度を保存できませんでした：rapp-host.json が変更されたばかりです。設定画面で調整してください';

  @override
  String hostOnboardFrequencyFailed(String error) {
    return 'パトロールの頻度を保存できませんでした：$error。設定画面で調整してください';
  }

  @override
  String get hostOnboardHead => 'ホストを着任させる';

  @override
  String get hostOnboardClose => '閉じる';

  @override
  String get hostOnboardNext => '次へ';

  @override
  String get hostOnboardToSettings => '設定へ ›';

  @override
  String get hostOnboardRetry => 'もう一度';

  @override
  String get hostOnboardStarting => '着任中';

  @override
  String get hostOnboardGo => '着任 ›';

  @override
  String get hostOnboardBack => '戻る';

  @override
  String get hostOnboardAvatarPick => 'アイコンをタップすると画像を変えられます。変えなければこのままです';

  @override
  String get hostOnboardAvatarLater => '着任後に設定画面でアイコンを変えられます';

  @override
  String get hostOnboardName => '名前';

  @override
  String get hostOnboardCall => 'あなたの呼び名';

  @override
  String get hostOnboardCallHint => '空欄なら「オーナー」と呼びます';

  @override
  String get hostOnboardDir => 'ホストのフォルダー';

  @override
  String get hostOnboardTool => 'AI ツール';

  @override
  String get hostOnboardReading => 'このデバイスを読み込み中…';

  @override
  String get hostOnboardFrequency => 'パトロールの頻度';

  @override
  String get hostOnboardRestDefault => 'ほかは既定のままです。着任後に設定画面で調整できます';

  @override
  String get hostOnboardSince => '着任日';

  @override
  String get hostOnboardSinceHint => '年-月-日';

  @override
  String get hostOnboardVersion => 'バージョン';

  @override
  String get hostOnboardVersionOne => '第 1 版';

  @override
  String get hostOnboardNote => 'メモ';

  @override
  String get hostOnboardNoteHint => '任意';

  @override
  String get hostCardMenuSettings => '設定…';

  @override
  String get hostCardMenuOnboard => '今すぐ着任';

  @override
  String get hostCardMenuRestart => '再着任…';

  @override
  String get hostCardMenuWho => '能力ディレクトリ';

  @override
  String get hostCardMenuRetire => '離任…';

  @override
  String get hostCardMenuQuit => '終了';

  @override
  String hostCardMenuQuitQuestion(String name) {
    return 'ホスト「$name」は終了するとパトロールしなくなり、再着任するまで戻りません。ターミナルは閉じ、作業中のことは止まり、「ターミナルを復元」にも出なくなります。フォルダーとプロフィールは残ります。';
  }

  @override
  String hostCardMenuRetireQuestion(String name) {
    return '$name を離任させますか？ターミナルは閉じ、作業中のことは止まります。フォルダー、プロフィール、開いたターミナルはすべて残ります。デバイスメニューの「起こす」で戻ります。';
  }

  @override
  String get hostCardMenuRetireUnreachable => '離任できませんでした：このデバイスに接続できません';

  @override
  String get hostCardMenuRetireStale => '離任できませんでした：コンポーネントが変更されたばかりです。もう一度お試しください';

  @override
  String hostCardMenuRetireFailed(String why) {
    return '離任できませんでした：$why';
  }

  @override
  String get hostCardMenuNoHub => 'デバイスに接続していません';

  @override
  String hostCardMenuTermStayed(String why) {
    return 'ホストは離任しましたが、ターミナルが閉じませんでした：$why';
  }

  @override
  String get hostCardMenuQuitOk => '終了';

  @override
  String get hostCardMenuRetireOk => '離任';

  @override
  String get hostActOk => 'OK';

  @override
  String get hostActRetry => '再試行';

  @override
  String get hostActNoEffect => '反映されませんでした';

  @override
  String get hostActRestartOk => '再着任';

  @override
  String get hostBadgeSettings => 'ホストの設定';

  @override
  String hostBadgeSettingsOf(String name) {
    return '$name の設定';
  }

  @override
  String get llmSettingsTitle => 'LLM エンドポイント';

  @override
  String get llmSettingsTest => 'テスト';

  @override
  String get llmSettingsTesting => 'テスト中…';

  @override
  String get componentsSourceUnnamedHere => 'このデバイス';

  @override
  String get componentsTooOld => 'このデバイスの rApp は古いため、システムリソースだけ使えます';

  @override
  String get componentsOffline => 'デバイスがオフラインのため、今はスイッチを使えません';

  @override
  String componentsTitle(String name) {
    return '$name のコンポーネント';
  }

  @override
  String get componentsTitleHere => 'このデバイスのコンポーネント';

  @override
  String get componentsRefusalNotSupported => 'このデバイスのコンポーネントはここからは変更できません';

  @override
  String get componentsRefusalNoService => '本機サービスが動いていません';

  @override
  String componentsRefusalOther(String error) {
    return '変更できませんでした：$error';
  }

  @override
  String get componentsLoadingOffline => 'デバイスがオフラインのため、コンポーネントを読み込めません';

  @override
  String get componentsLoading => '読み込み中…';

  @override
  String get componentsStale => '別のデバイスが変更したため、最新の状態にしました';

  @override
  String get componentsTurningOn => 'オンにしています…';

  @override
  String get componentsTurningOff => 'オフにしています…';

  @override
  String get componentsHowToFix => '直し方';

  @override
  String get componentsRetry => '再試行';

  @override
  String get componentsSettings => '設定 ›';

  @override
  String get componentsSummaryOld => 'バージョンが古い';

  @override
  String get componentsSummaryOffline => 'オフライン';

  @override
  String get componentsSummaryAllOff => 'すべてオフ';

  @override
  String componentsSummaryOn(int n) {
    return '$n 個オン';
  }

  @override
  String get componentsDevicesHere => 'このデバイス';

  @override
  String get componentsDevicesTitle => 'コンポーネント';

  @override
  String get componentsNoDevices => 'まだデバイスがありません';

  @override
  String get componentsDevicesFooter => 'コンポーネントはデバイスごとに動き、オン・オフもデバイスごとです。';

  @override
  String devicesTabNameState(String name, String state) {
    return '$name、$state';
  }

  @override
  String get devicesTabNoOthers => 'ほかのデバイスはまだありません';

  @override
  String get devicesTabOthers => 'ほかのデバイス';

  @override
  String devicesTabOthersSemantics(String label) {
    return 'ほかのデバイス：$label';
  }

  @override
  String devicesTabCount(int n) {
    return '$n 台';
  }

  @override
  String get devicesTabHereUpdate => 'このデバイス、新しいバージョンあり';

  @override
  String get devicesTabHere => 'このデバイス';

  @override
  String get devicesTabHideAdd => 'デバイスの追加を閉じる';

  @override
  String get devicesTabAdd => 'デバイスを追加';

  @override
  String get devicesTabReconnect => '再接続';

  @override
  String devicesTabPathWeak(String path) {
    return '$path · ネットワークが弱い';
  }

  @override
  String get devicesTabRouteAuto => '自動に戻す';

  @override
  String get devicesTabForceRelay => '常に中継サーバーを使う';

  @override
  String get devicesTabRemove => 'デバイスを削除';

  @override
  String get devicesTabEnterPassword => 'パスワードを入力';

  @override
  String get devicesTabNoAppScreens => 'このデバイスはテキストターミナルとポート共有に対応しています。アプリの画面はまだ使えません';

  @override
  String get devicesTabNoWindows => '相手のデバイスに共有できるウィンドウがありません';

  @override
  String devicesTabTermsError(String error) {
    return 'ターミナル：$error';
  }

  @override
  String get devicesTabDefaultShell => 'デフォルトのシェル';

  @override
  String get devicesTabNoTerms => 'このデバイスには今ターミナルのセッションがありません。';

  @override
  String devicesTabSavedTerms(int n) {
    return '前回開いたままのターミナル $n 個';
  }

  @override
  String get devicesTabRestore => '復元…';

  @override
  String get devicesTabOpenNew => '新しく開く';

  @override
  String get devicesTabOpenAs => '開き方';

  @override
  String get devicesTabText => 'テキスト';

  @override
  String get devicesTabPixels => '画面';

  @override
  String get devicesTabOpening => 'ターミナルを開いています…';

  @override
  String get devicesTabUnfavorite => 'よく使う項目から外す';

  @override
  String get devicesTabFavorite => 'よく使う項目に追加';

  @override
  String get devicesTabAppProfile => 'アプリのプロファイル';

  @override
  String devicesTabOpenSemantics(String verb, String name, String state) {
    return '$verb $name、$state';
  }

  @override
  String devicesTabRenameSemantics(String name) {
    return '$name の名前を変更';
  }

  @override
  String get devicesTabPixelsOnly => '画面表示のみ';

  @override
  String devicesTabPixelsSemantics(String name, String state) {
    return '画面 $name、$state';
  }

  @override
  String get cardLinesKindCli => 'コマンドライン';

  @override
  String get cardLinesKindGui => 'グラフィカル画面';

  @override
  String get cardLinesSpokenJoin => '、';

  @override
  String get cardLinesFactProgram => 'プログラム';

  @override
  String get cardLinesFactStatus => '状態';

  @override
  String get cardLinesFactTerminal => 'ターミナル';

  @override
  String get cardLinesPermission => '許可待ち';

  @override
  String get cardLinesQuestion => '質問中';

  @override
  String get cardLinesAuth => 'ログインが必要';

  @override
  String get cardLinesWaiting => '応答待ち';

  @override
  String get cardLinesWorking => '作業中';

  @override
  String cardLinesWorkingProgress(int progress) {
    return '作業中 $progress%';
  }

  @override
  String get cardLinesError => 'エラー';

  @override
  String get cardLinesDone => '完了';

  @override
  String get cardLinesIdle => 'アイドル';

  @override
  String get cardDetailNote => 'メモ';

  @override
  String get cardDetailSpokenJoin => '、';

  @override
  String get cardMenuEditLabel => 'タイトルとメモを編集…';

  @override
  String get cardMenuReset => '元に戻す';

  @override
  String cardMenuResetDone(String title) {
    return '元に戻しました。タイトルは $title です';
  }

  @override
  String cardMenuResetFailed(String error) {
    return '元に戻せませんでした：$error';
  }

  @override
  String get cardMenuDetail => '詳細…';

  @override
  String get cardMenuResetWindow => 'ウィンドウを元に戻す';

  @override
  String get cardMenuOfflineNote => 'デバイスがオフラインです。接続してから変更してください';

  @override
  String get cardMenuMenu => 'メニュー';

  @override
  String get cardQuitQuit => '終了';

  @override
  String get adoptMenuOld => 'このデバイスは先にアップデートが必要です';

  @override
  String get adoptMenuNoHost => 'このデバイスのホストは稼働していません';

  @override
  String get adoptMenuCrew => 'もともとホストの管理下です';

  @override
  String get adoptMenuRisk => '外部リスクのカードはホストに渡せません';

  @override
  String get adoptMenuFar => '別のコンピューターから開かれました';

  @override
  String get adoptMenuTakeBack => 'ホストから戻す';

  @override
  String get adoptMenuHandOver => 'ホストに渡す';

  @override
  String get adoptMenuTakeOver => 'ターミナルを引き継ぐ…';

  @override
  String adoptMenuPickerTitle(String name) {
    return '$name に渡すターミナル';
  }

  @override
  String get adoptMenuNoTerms => 'このデバイスで開いているターミナルはありません';

  @override
  String get adoptMenuDone => '完了';

  @override
  String get adoptDragToHost => 'ここにドロップしてホストに渡す';

  @override
  String get adoptDragBack => 'ここにドロップして戻す';

  @override
  String get inboundDesktop => 'デスクトップ';

  @override
  String get inboundUnderMinute => '1 分未満';

  @override
  String inboundSeconds(int n) {
    return '$n 秒';
  }

  @override
  String inboundMinutes(int n) {
    return '$n 分';
  }

  @override
  String inboundHours(int n) {
    return '$n 時間';
  }

  @override
  String get inboundFiles => 'ファイル転送';

  @override
  String inboundKickFailed(String error) {
    return '切断できませんでした：$error';
  }

  @override
  String inboundHeading(int count) {
    return 'ほかのデバイスから接続中 · $count';
  }

  @override
  String inboundSpokenWithFiles(String who) {
    return '$who、ファイル転送';
  }

  @override
  String inboundLabeledHeading(int count) {
    return 'ラベル付きのセッション · $count';
  }

  @override
  String inboundSpokenLabeled(String spoken) {
    return 'ラベル付き、$spoken';
  }

  @override
  String inboundSpokenCard(String name, String kind, String rest) {
    return 'ほかのデバイスから接続中、$name、$kind、$rest';
  }

  @override
  String get inboundKick => '切断';

  @override
  String get localTermsTitle => 'ターミナル';

  @override
  String get localTermsNew => '新規';

  @override
  String get localTermsEmpty => 'rapp で開いたターミナルは、ほかのデバイスからも開けます';

  @override
  String localTermsMore(int count) {
    return 'ほか $count 個';
  }

  @override
  String localTermsOthers(int count) {
    return 'その他 $count';
  }

  @override
  String get localTermsExited => '終了';

  @override
  String localTermsWatching(int count) {
    return '$count 件が表示中';
  }

  @override
  String get localTermsModel => 'モデル';

  @override
  String get localServicesConnecting => '接続しています…';

  @override
  String get localServicesNotFound => '見つかりません';

  @override
  String get localServicesOff => 'オフ';

  @override
  String get localServicesUnreachable => '接続できません';

  @override
  String get localServicesHere => 'このデバイス';

  @override
  String get localServicesNotSet => '未設定';

  @override
  String get localServicesTitle => '接続中のサービス';

  @override
  String get localServicesCenter => 'センターサービス';

  @override
  String get localServicesDirectory => '能力ディレクトリ ›';

  @override
  String get localServicesLlm => 'LLM ゲートウェイ';

  @override
  String get lanStartNoConnectString => 'クリップボードに接続文字列がありません';

  @override
  String lanStartAdded(String name) {
    return '$name を追加しました';
  }

  @override
  String get lanStartNoDevices => 'まだデバイスがありません';

  @override
  String get lanStartScan => 'スキャンして追加';

  @override
  String get lanStartPaste => '接続文字列を貼り付け';

  @override
  String lanStartConnecting(String name) {
    return '$name に接続しています…';
  }

  @override
  String get lanStartManual => 'ID とパスワードを入力';

  @override
  String get lanStartDemo => 'デモを見る';

  @override
  String get lanStartQrNote => 'QR コードはパソコンの rApp で表示できます';

  @override
  String get lanStartAway => 'Wi-Fi の外からも接続しますか？';

  @override
  String get lanStartSettings => '設定を開く';

  @override
  String get deviceNameRule => '名前は空にできず、制御文字も使えません。64 文字までです';

  @override
  String get deviceNameOldService => 'バックグラウンドサービスが古すぎます。アップデートしてから変更してください';

  @override
  String deviceNameFailed(String error) {
    return '変更できませんでした：$error';
  }

  @override
  String get deviceNameTitle => 'このデバイスの名前を変更';

  @override
  String get deviceNameField => '名前';

  @override
  String get deviceNameNote => 'ほかのデバイスにはこの名前で表示されます。';

  @override
  String get deviceNameSave => '保存';

  @override
  String get deviceAppsTerminals => 'ターミナル';

  @override
  String get deviceAppsDesktop => 'デスクトップ';

  @override
  String get deviceAppsFavorites => 'お気に入り';

  @override
  String get deviceAppsFrequent => 'よく開く';

  @override
  String get deviceAppsRunning => '実行中';

  @override
  String get deviceAppsRecent => '最近開いた';

  @override
  String get deviceAppsOthers => 'その他のアプリ';

  @override
  String get deviceAppsNotRunning => '実行していない';

  @override
  String get addDeviceNoConnectString => 'クリップボードに接続文字列がありません';

  @override
  String addDeviceAdded(String name) {
    return '$name を追加しました';
  }

  @override
  String get addDevicePaste => '接続文字列を貼り付け';

  @override
  String get addDeviceScan => 'スキャン';

  @override
  String addDeviceConnecting(String name) {
    return '$name に接続しています…';
  }

  @override
  String get addDeviceTheirId => '相手の ID';

  @override
  String get addDeviceTheirIdIp => '相手の ID@IP';

  @override
  String get addDevicePassword => 'パスワード';

  @override
  String get addDeviceButton => 'デバイスを追加';

  @override
  String get addDeviceSettings => '設定を開く';

  @override
  String get disconnectedReconnect => '再接続';

  @override
  String get disconnectedRetrying => '再接続しています…';

  @override
  String get disconnectedConnecting => '接続しています';

  @override
  String get disconnectedStop => '停止';

  @override
  String get disconnectedEnd => 'セッションを終了';

  @override
  String get disconnectedPassword => 'パスワードを入力';

  @override
  String get lampActive => 'アクティブ';

  @override
  String get lampIdle => 'アイドル';

  @override
  String get lampConnecting => '接続しています';

  @override
  String get lampDisconnected => '切断';

  @override
  String get lampWaiting => 'あなた待ち';

  @override
  String get lampOffline => 'オフライン';

  @override
  String get lampNotOpened => '開いていない';

  @override
  String get appProfileLoadProblem => 'アプリごとの設定を読み込めなかったため、空の状態から始めます';

  @override
  String get appProfileSaveProblem => 'アプリごとの設定を保存できませんでした';

  @override
  String get appProfileBuiltin => '組み込み';

  @override
  String get appProfileMine => '自分用';

  @override
  String get appProfileChanged => '組み込み + 自分で変更';

  @override
  String get allowTitle => 'このポートを使えるデバイス';

  @override
  String get allowAll => 'すべてのデバイス';

  @override
  String get allowSome => 'チェックしたデバイスだけ';

  @override
  String get allowNone => 'ほかのデバイスがこのデバイスに接続すると選べます';

  @override
  String get allowSave => '保存';

  @override
  String get accessSetupRelay => '中継サーバーのアドレス';

  @override
  String get accessSetupGo => '接続';

  @override
  String get accessSetupChange => 'アクセスを変更';

  @override
  String get accessSetupSet => 'アクセスを設定';

  @override
  String get accessSetupNoNetwork => 'ネットワークの権限がありません';

  @override
  String get hintHistoryLabel => 'ヒントと状態';

  @override
  String hintHistoryLabelWith(String text) {
    return '$text、ヒントと状態';
  }

  @override
  String get hintHistoryInferred => '推測';

  @override
  String hintHistoryRowInferred(String time, String text) {
    return '$time $text、推測';
  }

  @override
  String hintHistoryRowFresh(String time, String text) {
    return '$time $text、新着';
  }

  @override
  String hintHistoryRowInferredFresh(String time, String text) {
    return '$time $text、推測、新着';
  }

  @override
  String get askOverTitle => '大きいファイルは先に確認';

  @override
  String get askOverNote => 'ターミナルのファイルを開くとき、これより大きければダウンロードの前に確認します';

  @override
  String askOverSpoken(String mb) {
    return '大きいファイルは先に確認、$mb MB';
  }

  @override
  String keepMarkRestarted(String time) {
    return '自動で開き直し $time';
  }

  @override
  String get keepMarkWord => '常駐';

  @override
  String get keepMarkAdopted => '引き継ぎ';

  @override
  String get deviceOsAndroidTablet => 'Android タブレット';

  @override
  String get deviceOsAndroidPhone => 'Android スマートフォン';

  @override
  String get deviceOsUnknown => 'OS 不明';

  @override
  String get controlsConfirmAgain => 'もう一度押して確定';

  @override
  String get commandFoldShow => 'コマンドを見る';

  @override
  String get hostSettingsSetUp => 'ホストを設定';

  @override
  String get hostRolesHead => '役割';

  @override
  String get hostRolePm => 'プロジェクトマネージャー';

  @override
  String get hostRolePmNone => '担当プロジェクトなし';

  @override
  String get hostRolePmPick => '担当するプロジェクト';

  @override
  String get hostRoleGardener => 'ガーデナー';

  @override
  String hostRoleGardenerNow(String host, String device) {
    return '今は $host · $device。オンにするとこのデバイスに替わります';
  }

  @override
  String get hostRolesPlainNote => 'どちらも担当しなければ普通のホストで、迷宮には入りません';

  @override
  String hostRoleSwitchConfirm(String host, String device) {
    return 'このホストをガーデナーにしますか？$host · $device はガーデナーでなくなります。';
  }

  @override
  String hostRolePmOffConfirm(int n) {
    return 'プロジェクトマネージャーをやめますか？担当の $n 件のプロジェクトが外れます。';
  }

  @override
  String get hostMazeHead => '迷宮';

  @override
  String get hostMazeQuota => '枠';

  @override
  String hostMazeQuotaStop(int pct) {
    return '1 日の予算の $pct%';
  }

  @override
  String get hostMazeQuotaOff => 'オフ';

  @override
  String get hostMazeNap => '仮眠';

  @override
  String hostMazeNapDesc(int n) {
    return '$n 分空いたら';
  }

  @override
  String hostMazeDream(String start, String end) {
    return '夢の時間帯 $start–$end';
  }

  @override
  String get hostMazeDreamAuto => '自動';

  @override
  String get hostMazeDreamTitle => '夢の時間帯';

  @override
  String get hostMazeDreamStart => '開始';

  @override
  String get hostMazeDreamEnd => '終了';

  @override
  String get hostMazeDreamAdapt => 'あなたの生活リズムに合わせて自動調整';

  @override
  String get hostMazeDreamHour => '時';

  @override
  String get hostMazeDreamMinute => '分';

  @override
  String hostMazeDreamLenH(int h) {
    return '$h 時間';
  }

  @override
  String hostMazeDreamLenHM(int h, int m) {
    return '$h 時間 $m 分';
  }

  @override
  String hostMazeDreamLenM(int m) {
    return '$m 分';
  }

  @override
  String hostMazeDreamSpan(String length) {
    return '合計 $length';
  }

  @override
  String hostMazeDreamOvernight(String length) {
    return '日をまたいで合計 $length';
  }

  @override
  String get hostMazeDreamSame => '開始と終了を同じにはできません';

  @override
  String hostMazeAwake(String why) {
    return '今は起きています：$why';
  }

  @override
  String get hostMazeCanEnter => '今は迷宮に入れます';

  @override
  String get hostMazeInNap => '仮眠中';

  @override
  String get hostMazeInDream => '夢の中';

  @override
  String get hostMazeLocked => 'プロジェクトマネージャーかガーデナーを担当すると迷宮に入れます';

  @override
  String get hostMazeStayAwake => '眠らないとき';

  @override
  String hostMazeDetailsBudget(String maze, String daily, int pct) {
    return '今夜は約 $maze トークン（先週の 1 日平均 $daily × $pct%）';
  }

  @override
  String hostMazeDetailsSleep(String asleep, String wake) {
    return '直近 14 日、あなたはだいたい $asleep に寝て $wake に起きています';
  }

  @override
  String get hostMazeDetailsNoSleep => '生活リズムを知るにはまだ日数が足りません';

  @override
  String hostMazeDetailsChecks(String headroom, String sub, int terms) {
    return '余力 $headroom · サブスク残り $sub · 作業中のターミナル $terms';
  }

  @override
  String get hostTagPm => 'プロジェクトマネージャー';

  @override
  String get hostTagGardener => 'ガーデナー';

  @override
  String get hostRolePmNoProjects => 'まだプロジェクトがありません';

  @override
  String hostRolePmMoveConfirm(String list) {
    return 'これらのプロジェクトはこのホストの担当に移ります：$list';
  }

  @override
  String hostRolePmMoveItem(String project, String host, String device) {
    return '$project（$host · $device）';
  }

  @override
  String hostMazeDetailsLeft(String left, String used) {
    return '今日の枠の残りは約 $left トークン（使用済み $used）';
  }

  @override
  String get hostMazeDetailsLeftYes => '今日の枠はまだあります';

  @override
  String get hostMazeDetailsLeftNo => '今日の枠を使い切りました';

  @override
  String hostMazeDetailsBudgetShare(String maze, String daily, int pct) {
    return 'この枠は約 $maze トークン（先週の 1 日平均 $daily × $pct%）';
  }

  @override
  String get addDeviceMaybeOff => '接続できません：相手の電源が切れているかもしれません';
}
