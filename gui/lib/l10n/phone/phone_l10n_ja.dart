// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'phone_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class PhoneL10nJa extends PhoneL10n {
  PhoneL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get canvasLookLight => 'ライト';

  @override
  String get canvasLookDark => 'ダーク';

  @override
  String get canvasLookTitle => '外観';

  @override
  String canvasEmptyTitle(String name) {
    return '$name にはまだキャンバスがありません';
  }

  @override
  String get canvasEmptyAbout => 'キャンバスは、ホスト とあなたが終えたことをタイムラインとボードに並べます。カードをタップすると、そのときの報告が見られます。';

  @override
  String canvasEmptyOnPhone(String name) {
    return 'スマートフォンでは作れません。$name のリポジトリがあるコンピューターで、リポジトリに入って次を実行してください：';
  }

  @override
  String canvasEmptyOnComputer(String name) {
    return '$name のリポジトリでターミナルを開き、次を実行してください：';
  }

  @override
  String get canvasEmptyAfter => '作成すると、ここに自動で表示されます。';

  @override
  String canvasNoRepoTitle(String name) {
    return '$name のリポジトリが見つかりません';
  }

  @override
  String get canvasNoRepoRun => 'このリポジトリがあるコンピューターで、リポジトリに入って次を実行してください：';

  @override
  String get canvasNoRepoAfter => '実行すると、ここに自動で表示されます。';

  @override
  String get canvasOfflineBody => 'キャンバスのファイルはそのデバイスにあります。オンラインになると、ここに自動で表示されます。';

  @override
  String get canvasExamplesLead => 'まずはサンプルを見てみましょう：';

  @override
  String get canvasExampleDelete => '削除';

  @override
  String get canvasExampleMark => 'サンプル';

  @override
  String get canvasExampleBoardName => 'プロジェクトボード';

  @override
  String get canvasExampleBoardAbout => '未着手・作業中・完了の 3 列。カード 1 枚が 1 つの作業です';

  @override
  String get canvasExampleDevicesName => 'デバイスとターミナル';

  @override
  String get canvasExampleDevicesAbout => 'このプロジェクトで使うデバイスとターミナル、そしてそのつながり';

  @override
  String get canvasExampleWeekName => '今週の予定';

  @override
  String get canvasExampleWeekAbout => '今週の作業をタイムラインに並べ、横に付箋を数枚';

  @override
  String get canvasExampleNote => '**これはサンプルです**\nプロジェクトのデータではなく、このデバイスでだけ見えます。不要なら、一覧に戻って「削除」をタップしてください。';

  @override
  String get canvasLaneTodo => '未着手';

  @override
  String get canvasLaneDoing => '作業中';

  @override
  String get canvasLaneDone => '完了';

  @override
  String get canvasExampleYou => 'あなた';

  @override
  String get canvasExampleCardGuide => 'キャンバスの使い方を書く';

  @override
  String get canvasExampleCardPhone => 'スマートフォンで一度試す';

  @override
  String get canvasExampleCardEntry => 'プロジェクトにキャンバスの入口を追加';

  @override
  String get canvasExampleCardLogin => 'ログインのタイムアウトを直す';

  @override
  String get canvasExampleCardGoals => '今週の目標を決める';

  @override
  String get canvasExampleCardTests => '全テストを実行する';

  @override
  String get canvasExampleCardMerge => 'main にマージ';

  @override
  String get canvasExampleThisProject => 'このプロジェクト';

  @override
  String canvasExampleThisComputer(String name) {
    return '**このコンピューター**\n$name のリポジトリはここにあります';
  }

  @override
  String get canvasExampleTermCode => '**ターミナル · Claude Code**\nコードを書く';

  @override
  String get canvasExampleTermTest => '**ターミナル · テスト**\nテストとチェック';

  @override
  String get canvasExampleCenter => '**センターサービス**\nホスト から送られる記録を受け取る';

  @override
  String get canvasExamplePhone => '**スマートフォン**\nキャンバスを見て、カードをタップするとターミナルへ';

  @override
  String get canvasExampleOtherComputer => '**別のコンピューター**\n別の OS のチェックを実行';

  @override
  String get canvasExampleEdgeOpens => '開く';

  @override
  String get canvasExampleEdgeSends => '記録を送る';

  @override
  String get canvasExampleEdgeGets => '記録を取得';

  @override
  String get canvasExampleEdgeEnters => 'タップでターミナルへ';

  @override
  String get canvasExampleEdgeSameRepo => '同じリポジトリ';

  @override
  String get canvasExampleWeekEntry => 'キャンバスの入口が完成';

  @override
  String get canvasExampleWeekDevices => '実機で確認';

  @override
  String get canvasExampleWeekRelease => 'リリース';

  @override
  String get canvasExampleWeekReview => '週のふりかえり';

  @override
  String get canvasExampleNoteRemember => '**忘れずに**\n木曜のリリース前に全テストを実行';

  @override
  String get canvasExampleNoteAsk => '**聞きたいこと**\nサンプルのキャンバスをもっと増やす？';

  @override
  String get canvasExampleNoteNext => '**来週**\nWindows でもキャンバスを見られるように';

  @override
  String canvasExampleTitle(String name) {
    return '$name（サンプル）';
  }

  @override
  String canvasExampleStrip(String project) {
    return 'サンプル：$project のデータではありません。このデバイスにだけあります';
  }

  @override
  String get canvasBackToExamples => 'サンプル一覧に戻る';

  @override
  String canvasFrames(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '図 $n 個',
    );
    return '$_temp0';
  }

  @override
  String canvasReadyLatest(String frames, String time) {
    return '$frames · 最新 $time';
  }

  @override
  String get canvasInOwnWindow => '別ウィンドウで表示中';

  @override
  String get canvasWord => 'キャンバス';

  @override
  String get canvasNoneYet => 'まだありません';

  @override
  String get canvasNoneHint => 'タップして作り方を見る';

  @override
  String get canvasNoRepoShort => 'リポジトリが見つかりません';

  @override
  String get canvasRepoDeviceOffline => 'リポジトリのあるデバイスがオフラインです';

  @override
  String canvasDeviceOffline(String name) {
    return '$name はオフラインです';
  }

  @override
  String canvasStaleSince(String away, String time) {
    return '$away。$time 時点の表示です';
  }

  @override
  String canvasFromDevice(String project, String device) {
    return '$project のキャンバス · $device から表示';
  }

  @override
  String get canvasCenterOld => 'キャンバスにカードを出すには、センターサービスのアップデートが必要です';

  @override
  String get canvasPlaceNoRepo => '移動できませんでした：このプロジェクトのリポジトリが見つかりません';

  @override
  String canvasPlaceFailed(String why) {
    return '移動できませんでした：$why';
  }

  @override
  String canvasPlaceOldApp(String device) {
    return '移動できませんでした：$device の rApp が古いバージョンです';
  }

  @override
  String get canvasPlaceNotWritten => '移動できませんでした：キャンバスのファイルを変更できませんでした';

  @override
  String get canvasFileTooBig => 'このキャンバスのファイルは大きすぎて開けません';

  @override
  String get canvasCantConnect => '今は接続できません';

  @override
  String get canvasSyncData => 'キャンバスのデータ';

  @override
  String get canvasRuntimeAgain => 'インストールしたら、キャンバスを閉じてもう一度開いてください。';

  @override
  String get canvasNoWebView2 => 'このコンピューターには WebView2 がありません';

  @override
  String get canvasWebView2About => 'キャンバスの表示には Microsoft の WebView2 が必要です。Windows 11 には最初から入っています。Windows 10 では入っていないことがあります。';

  @override
  String get canvasWebView2Get => 'Microsoft のサイトからダウンロード ›';

  @override
  String get viewNeedsWebView2 => '図・数式・コードの色分けには Microsoft の WebView2 が必要です。今は簡易表示です。Windows 11 には最初から入っています。Windows 10 では入っていないことがあります。';

  @override
  String get canvasNoWebKitGtk => 'このコンピューターには WebKitGTK がありません';

  @override
  String get canvasWebKitGtkAbout => 'キャンバスの表示には WebKitGTK が必要です。ターミナルで次を実行してください：';

  @override
  String get canvasKindDelivery => '成果物';

  @override
  String get canvasKindMilestone => 'マイルストーン';

  @override
  String get canvasKindItem => '作業項目';

  @override
  String get canvasKindGate => '検収';

  @override
  String get canvasKindDefect => '不具合';

  @override
  String get canvasKindTestrun => 'テスト';

  @override
  String get canvasKindAlert => 'アラート';

  @override
  String get canvasKindDeploy => 'デプロイ';

  @override
  String get canvasKindAction => '対処';

  @override
  String get canvasKindMessage => 'メッセージ';

  @override
  String get canvasKindRecovery => '復旧';

  @override
  String get canvasKindRisk => 'リスク';

  @override
  String get canvasKindMetric => '指標';

  @override
  String get canvasStateDone => '完了';

  @override
  String get canvasStateBlocked => '止まっています';

  @override
  String get canvasStatePlanned => '予定';

  @override
  String get canvasStateHit => '達成';

  @override
  String get canvasStateMissed => '未達';

  @override
  String get canvasStateTodo => '未着手';

  @override
  String get canvasStateDoing => '進行中';

  @override
  String get canvasStateReview => 'レビュー中';

  @override
  String get canvasStatePassed => '合格';

  @override
  String get canvasStateFailed => '不合格';

  @override
  String get canvasStateWaived => '免除';

  @override
  String get canvasStateOpen => '未解決';

  @override
  String get canvasStateFixed => '修正済み';

  @override
  String get canvasStateClosed => 'クローズ';

  @override
  String get canvasStateMitigating => '対処中';

  @override
  String get canvasStateOk => '正常';

  @override
  String get canvasStateWarn => '要注意';

  @override
  String get canvasStateBreach => '基準超過';

  @override
  String canvasFetchOffline(String away) {
    return '$away。このファイルを取得できません';
  }

  @override
  String get canvasFetchNotFound => 'リポジトリにこのファイルはありません';

  @override
  String get canvasFetchOutside => 'このファイルはプロジェクトの外にあるため、取得できません';

  @override
  String get canvasFetchTooBig => 'ファイルが大きすぎます（768 KB 超）';

  @override
  String canvasFetchOldApp(String device) {
    return '$device の rApp が古いため、ファイルを取得できません';
  }

  @override
  String get canvasFetchOldAppRepo => 'リポジトリのあるデバイスの rApp が古いため、ファイルを取得できません';

  @override
  String get canvasFetchFailed => 'このファイルを取得できませんでした';

  @override
  String get canvasReportClosed => '報告が閉じたため、ファイルは開きませんでした';

  @override
  String canvasTimeRange(String from, String to) {
    return '$from〜$to';
  }

  @override
  String get canvasReportTime => '時間';

  @override
  String get canvasReportBy => '担当';

  @override
  String get canvasReportBySomeone => '誰か';

  @override
  String get canvasReportByProgram => 'プログラム';

  @override
  String get canvasSessionDeviceOffline => 'デバイスがオフライン';

  @override
  String get canvasSessionOpen => 'まだ開いています';

  @override
  String get canvasSessionEnded => '終了しました';

  @override
  String get canvasReportSession => 'セッション';

  @override
  String get canvasReportCommit => 'コミット';

  @override
  String get canvasReportPersonal => '個人';

  @override
  String get canvasReportTitle => 'この作業の報告';

  @override
  String get canvasLinkFile => 'ファイル';

  @override
  String get canvasLinkUrl => 'URL';

  @override
  String get canvasOpenHere => '開く ›';

  @override
  String get canvasOpenInReader => 'リーダーで開く ›';

  @override
  String get canvasOpenInBrowser => 'ブラウザーで開く ›';

  @override
  String get canvasSwitch => 'キャンバスを切り替える';

  @override
  String get canvasBackToOverview => '全体ビューに戻る';

  @override
  String get canvasMore => 'その他';

  @override
  String get canvasAttach => 'メインウィンドウに戻す';

  @override
  String get canvasDetach => '別ウィンドウに分ける';

  @override
  String get canvasPageError => 'キャンバスのページでエラーが起きました。閉じてもう一度開いてください。';

  @override
  String get canvasAwayInWindow => 'キャンバスは別ウィンドウで開いています';

  @override
  String get canvasRaise => 'ウィンドウへ切り替え';

  @override
  String get viewDocBack => '戻る';

  @override
  String get viewDocOutline => 'アウトライン';

  @override
  String get viewDocCard => 'カード';

  @override
  String get viewDocAskCard => 'カードを作成';

  @override
  String get viewDocOriginal => '元の画像';

  @override
  String get viewDocShare => '共有';

  @override
  String get viewDocForward => '進む';

  @override
  String get viewDocBrowser => 'ブラウザで開く';

  @override
  String get viewDocOutside => '外部アプリで開く';

  @override
  String get viewDocFit => 'ウィンドウに合わせる';

  @override
  String get viewDocLook => '外観';

  @override
  String get viewDocDone => '完了';

  @override
  String get viewDocRefresh => '更新';

  @override
  String viewLiveUpdated(String time, String device) {
    return '$time に更新 · $device';
  }

  @override
  String viewLiveNoNet(String time) {
    return 'スマートフォンがオフラインです。$time 時点の内容です';
  }

  @override
  String viewLiveOffline(String device, String time) {
    return '$device はオフラインです。$time 時点の内容です';
  }

  @override
  String get viewLiveCatching => '更新中…';

  @override
  String get viewLiveLate => 'まだ更新中です';

  @override
  String get viewLiveOff => '自動更新はオフです';

  @override
  String get viewLiveGone => 'ファイルがなくなりました。これは最後に見た内容です';

  @override
  String get viewLiveEnded => 'そのターミナルは終了したため、更新も止まりました';

  @override
  String get viewLiveTooBig => 'ファイルが大きくなりすぎたため、ここでは更新できません';

  @override
  String viewLiveLogin(String device) {
    return '自動更新するには、まず $device にログインしてください';
  }

  @override
  String get viewLiveGit => 'このファイルには Git の競合があります。コンピューターで解消してください';

  @override
  String get viewLiveBelowOne => '下で 1 か所変わりました';

  @override
  String viewLiveBelowMany(String n) {
    return '下で $n か所変わりました';
  }

  @override
  String get viewLiveAboveOne => '上で 1 か所変わりました';

  @override
  String viewLiveAboveMany(String n) {
    return '上で $n か所変わりました';
  }

  @override
  String get viewBesideOffline => '相手に接続できません';

  @override
  String get viewSessionEnded => 'そのセッションは終了しています';

  @override
  String get viewBesideNoAiTool => 'そのセッションにはカードを書ける AI ツールがありません';

  @override
  String get viewBesideAnswerFirst => '回答を待っています。先に回答してください。';

  @override
  String get viewBesideBadName => 'このファイル名はコマンドに入れられません';

  @override
  String viewBesideUpgrade(String version) {
    return 'カードを書くには、相手の rApp を $version 以降にアップデートしてください';
  }

  @override
  String get viewBesideBusy => 'そのセッションは使用中です。少し待ってからもう一度お試しください。';

  @override
  String get viewBesideTyped => 'そのセッションで誰かが入力しました。そちらで依頼してください。';

  @override
  String get viewBesideFailed => 'うまくいきませんでした。セッションを確認してください。';

  @override
  String get viewCardAsked => 'カードを依頼しました。できたらここに表示されます。';

  @override
  String get viewCardNotYet => 'カードはまだできていません。セッションを確認できます。';

  @override
  String get viewNotOpened => '開けませんでした';

  @override
  String get viewNotShared => '共有できませんでした';

  @override
  String get viewLinkLeadsOut => 'このリンクはここでは開けません';

  @override
  String get viewLinkNotFetched => 'このファイルは取得されていません';

  @override
  String get viewLinkCannot => 'この種類のファイルはまだ共有リンクを作れません';

  @override
  String get viewLinkFailed => '共有リンクを作成できませんでした';

  @override
  String get viewLinkTooBig => 'このファイルは大きすぎます。Web ページは 25 MB まで、画像と動画は 50 MB までです。';

  @override
  String viewLinkTooBigNamed(String name) {
    return '$name は大きすぎます。Web ページは 25 MB まで、画像と動画は 50 MB までです。';
  }

  @override
  String get viewLinkOldPeer => '共有リンクを作るには、相手の rApp をアップデートしてください';

  @override
  String get viewLinkOldService => 'このデバイスの rApp サービスが古すぎます。rApp を再起動してもう一度お試しください。';

  @override
  String get viewLinkBadKey => '共有リンクのキーが正しくありません。センターサービスの設定で変更してください。';

  @override
  String get viewLinkNotWorker => '共有リンクのサービスのアドレスが正しくありません。センターサービスの設定で変更してください。';

  @override
  String get viewLinkNoWorker => '共有リンクのサービスに接続できません';

  @override
  String get viewLinkWorkerFailed => '共有リンクのサービスでエラーが起きました。しばらくしてからもう一度お試しください。';

  @override
  String get viewLinkBadSettings => '共有リンクの設定が正しくありません。センターサービスの設定で変更してください。';

  @override
  String get viewLinkNotListed => 'このファイルはもう一覧にありません。少し待ってからもう一度タップしてください。';

  @override
  String get viewLinkCopied => 'リンクをコピーしました';

  @override
  String viewLinkCopiedExpires(int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: '$days 日後に使えなくなります',
    );
    return 'リンクをコピーしました。$_temp0。';
  }

  @override
  String get viewLinkMaking => '共有リンクを作成中…';

  @override
  String get viewShareFile => 'ファイルを共有';

  @override
  String get viewShareLink => '共有リンク';

  @override
  String viewLeasing(String port) {
    return 'ポート $port を借りています…';
  }

  @override
  String viewLoopbackOn(String device) {
    return 'このアドレスは $device 上にあるため、ここでは開けません';
  }

  @override
  String get viewLoopback => 'このアドレスはそのデバイス上にあるため、ここでは開けません';

  @override
  String viewGotSent(String month, String day, String time) {
    return '$month月$day日 $time に送られてきたコピーです';
  }

  @override
  String viewGotFetched(String month, String day, String time) {
    return '$month月$day日 $time に取得したコピーです';
  }

  @override
  String get viewRunnable => 'このファイルは実行できるため、開きませんでした';

  @override
  String get viewRevealed => 'この形式は開けません。フォルダーに表示したので、別の場所に保存できます。';

  @override
  String get viewNoApp => '開けるアプリがありません';

  @override
  String get viewVideoPreview => 'プレビュー動画';

  @override
  String viewVideoSizeOrig(String size, String orig) {
    return '$size（元の動画 $orig）';
  }

  @override
  String get viewNoPlayer => '再生できるアプリがありません';

  @override
  String get viewVideoGot => '元の動画を取得しました';

  @override
  String get viewVideoPlay => '再生';

  @override
  String get viewVideoOriginal => '元の動画';

  @override
  String get viewOpenThere => 'そのデバイスで開く';

  @override
  String viewOriginalSize(String name, String size) {
    return '$name は $size です';
  }

  @override
  String get viewDownloadAnyway => 'ダウンロードする';

  @override
  String get viewGone => 'ファイルはもうありません';

  @override
  String get viewPreviewPicture => 'プレビュー画像';

  @override
  String viewPreviewPictureOrig(String size) {
    return 'プレビュー画像 · 元の画像 $size';
  }

  @override
  String get viewOpening => '開いています…';

  @override
  String get viewCantOpenFormat => 'この形式は開けません';

  @override
  String get viewSaveHint => 'ファイルとして保存して、別のアプリで開いてください。';

  @override
  String get viewSaveAs => 'ファイルとして保存';

  @override
  String get viewBadPicture => 'この画像は開けません';

  @override
  String get viewDocChanged => 'この後で文書が変更されました';

  @override
  String get viewWebDataAsk => 'Web データを消去しますか？';

  @override
  String get viewWebDataLogout => 'Web ページからログアウトされます';

  @override
  String get viewWebDataClear => '消去';

  @override
  String get viewWebDataCleared => 'Web データを消去しました';

  @override
  String get viewWebDataNotCleared => '消去できませんでした';

  @override
  String get viewWebDataRow => 'Web データを消去';

  @override
  String get viewWebDataNoKeep => 'このデバイスの Web ページはログインを保持しません。ブラウザを閉じると消去されます。';

  @override
  String get viewChecked => '完了';

  @override
  String get viewUnchecked => '未完了';

  @override
  String viewNoPicture(String name) {
    return '画像がありません：$name';
  }

  @override
  String get replyGone => 'この質問はもう待っていません';

  @override
  String get replyGoLook => 'うまくいきませんでした。開いて確認してください';

  @override
  String get replyOldRun => 'このセッションはアップデート前に始まりました。開いて確認してください';

  @override
  String get replyNoLink => 'A に接続できないため、送信していません';

  @override
  String get replyCardFirst => '先に上のカードのボタンを押してください';

  @override
  String get replySent => '送信しました';

  @override
  String get replySourceAgent => 'AI が自分で書いた要点 · 上の文字をタップすると全文を表示';

  @override
  String get replySourceRule => '計画の原文から抜粋 · 上の文字をタップすると全文を表示';

  @override
  String get replyDenied => '拒否しました';

  @override
  String get replyAllowed => '許可しました';

  @override
  String get replyGoIn => '開いて見る';

  @override
  String get replyAllow => '許可';

  @override
  String replyAnswered(String n) {
    return '$n で回答しました';
  }

  @override
  String get replyRevise => '修正を頼む';

  @override
  String get replyApprove => '承認';

  @override
  String get replyApproved => '承認しました';

  @override
  String get replySay => 'ひとこと話す';

  @override
  String get replyGotIt => '了解';

  @override
  String get replyDenyHint => '拒否の理由をひとこと（空欄でも可）';

  @override
  String get replyBarVoice => '押して話して返信';

  @override
  String get replyBarPicture => '押して話す';

  @override
  String get replyAttach => '添付を追加';

  @override
  String get replyAlwaysAsk => '毎回確認';

  @override
  String get replyMaybeCut => 'コマンドが全部表示されていない可能性があります。開いて確認してから答えてください';

  @override
  String get replyEditGoIn => 'ファイルの変更は、開いて確認してから答えてください';

  @override
  String get replyTrustFolder => 'このフォルダーを信頼しますか？信頼すると、Claude Code がここのファイルを読み取り・変更・実行できます';

  @override
  String get replyTrustDenyNote => '拒否すると Claude Code は終了します';

  @override
  String get replyDenyAllNote => '拒否すると、このセッションで待っているほかのリクエストもまとめて拒否されます';

  @override
  String get replyCutNote => 'コマンドがここでは全部表示されません。許可するなら、開いて全部見てから押してください。';

  @override
  String get replyScopeNote => 'コマンド、または今後確認しない範囲がここでは全部表示されません。常に許可するなら、開いて全部見てから押してください。';

  @override
  String get replyEditNote => '一度に複数のファイルを変更することがありますが、ここには 1 つしか表示されません。許可するなら、開いて全部見てから押してください。';

  @override
  String get replyCheckingScope => '範囲を確認中';

  @override
  String get replyAllowOnce => '今回だけ許可';

  @override
  String replyPressed(String label) {
    return '「$label」を押しました';
  }

  @override
  String get replyBack => '戻る';

  @override
  String get replyWentBack => '戻りました';

  @override
  String get replyConfirmAlways => '常に許可する';

  @override
  String get replyNeverAskInProject => 'このプロジェクトでは今後確認しません：';

  @override
  String replyRunsNow(String command) {
    return '確定すると、すぐにこれが実行されます：$command';
  }

  @override
  String get replyCantUndo => '元に戻せません';

  @override
  String get replyPlainTest => 'テストを実行しようとしています';

  @override
  String get replyPlainBuild => 'ビルドしようとしています';

  @override
  String get replyPlainCommit => '変更をコミットしようとしています';

  @override
  String get replyPlainPush => '変更をリモートにプッシュしようとしています';

  @override
  String get replyPlainDelete => 'ファイルを削除しようとしています';

  @override
  String get replyPlainInstall => '依存パッケージをインストールしようとしています';

  @override
  String get replyPlainEdit => 'ファイルを変更しようとしています';

  @override
  String get replyPlainRead => 'ファイルを読もうとしています';

  @override
  String get replyRiskDeleted => '削除すると元に戻せません';

  @override
  String get replyRiskPushed => 'プッシュすると取り消せません';

  @override
  String get replyRiskPublished => '公開すると取り消せません';

  @override
  String get replyRiskMerged => 'マージを取り消すには、別の操作が必要です';

  @override
  String get replyRiskReleased => 'リリースすると、すぐにほかの人に見えます';

  @override
  String get replyRiskRequest => 'リクエストを送ると取り消せません';

  @override
  String get replyRiskData => '削除したデータは元に戻せません';

  @override
  String get replyDone => '完了';

  @override
  String get homePlanWaiting => '計画ができました。承認を待っています。';

  @override
  String get homeGoLook => '何が必要か言っていません。上の文字をタップして確認してください。';

  @override
  String get homeWhatPermission => '承認待ち';

  @override
  String get homeWhatQuestion => '質問中';

  @override
  String get homeWhatAuth => 'ログインが必要';

  @override
  String get homeWhatWaiting => '対応待ち';

  @override
  String get homeWhatDisconnected => '切断';

  @override
  String get homeWhatPassword => 'パスワードが必要';

  @override
  String get homeWhatOffline => 'オフライン';

  @override
  String get homeWhatResource => 'リソース';

  @override
  String get homeWhatAiQuota => 'AI の利用枠';

  @override
  String get homeWhatModel => 'モデル';

  @override
  String get homeWhatPickModel => 'モデルの選択待ち';

  @override
  String get homeWhatNotReopened => '自動で開き直していません';

  @override
  String get homeWhatError => 'エラー';

  @override
  String get homeWhatDone => '完了';

  @override
  String get homeWhatMessage => 'メッセージ';

  @override
  String get homeErrorLine => 'エラーが起きました。';

  @override
  String get homeDoneLine => '完了しました。';

  @override
  String get homeHoldAssistant => '押して話す（アシスタントへ）';

  @override
  String get homeHoldRevise => '押して話す（この計画を直す）';

  @override
  String get homeHoldSay => '押して話す（ひとこと返す）';

  @override
  String get homeAssistantShort => 'アシスタント';

  @override
  String homeBusy(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 件作業中',
    );
    return '$_temp0';
  }

  @override
  String homeDoneCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 件完了',
    );
    return '$_temp0';
  }

  @override
  String get homeNothingWaiting => '待っているものはありません。';

  @override
  String homeWaitingCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 件が対応待ち',
    );
    return '$_temp0';
  }

  @override
  String homeCameFrom(String name) {
    return '直前：$name';
  }

  @override
  String homeMoreItems(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'ほか $n 件',
    );
    return '$_temp0';
  }

  @override
  String get homeMyDevices => 'マイデバイス';

  @override
  String get homeCronReject => '断る';

  @override
  String get homeCronLook => '見てみる';

  @override
  String homeWorkedFor(String time) {
    return '作業時間 $time';
  }

  @override
  String get homeWorkingHeading => '作業中';

  @override
  String homeRestWorking(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'ほか $n 件',
    );
    return '$_temp0';
  }

  @override
  String get homeCanvases => 'キャンバス';

  @override
  String homeMoreCanvases(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'ほか $n 件',
    );
    return '$_temp0';
  }

  @override
  String get homeDoneUnseenHeading => '完了・未確認';

  @override
  String get homeUnderAMinute => '1 分未満';

  @override
  String homeMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 分',
    );
    return '$_temp0';
  }

  @override
  String homeHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 時間',
    );
    return '$_temp0';
  }

  @override
  String get layoutAreaPresetOne => '1 マス';

  @override
  String get layoutAreaPresetLeftRight => '左右';

  @override
  String get layoutAreaPresetTopBottom => '上下';

  @override
  String get layoutAreaPresetQuad => '4 分割';

  @override
  String get layoutAreaPresetLeftOneRightTwo => '左 1・右 2';

  @override
  String get layoutAreaNoLayout => 'レイアウトを使わない';

  @override
  String get layoutAreaNewMenu => '新規レイアウト ▾';

  @override
  String get layoutAreaNew => '新規レイアウト';

  @override
  String get layoutAreaTitle => 'レイアウト';

  @override
  String get layoutCellMenuSwap => '入れ替える…';

  @override
  String get layoutCellMenuSplitRow => '左右に分割';

  @override
  String get layoutCellMenuSplitColumn => '上下に分割';

  @override
  String get layoutCellMenuMerge => '隣のマスと結合';

  @override
  String get layoutCellMenuRemove => 'このマスを削除';

  @override
  String get layoutCellMenuClear => 'このマスを空にする';

  @override
  String get layoutCellBodyEmpty => '左のパネルを開いてセッションを選ぶか、デバイスでアプリを開いてください。';

  @override
  String get layoutCellBodyOpenPanel => 'パネルを開く';

  @override
  String get layoutCellBodyConnecting => '接続しています';

  @override
  String layoutCellBodyOwnWindow(String app, String device) {
    return '$app は別のウィンドウで開いています · $device';
  }

  @override
  String get layoutCellBodyFocusWindow => 'ウィンドウへ移動';

  @override
  String get layoutCellBodyAttach => 'メインウィンドウに戻す';

  @override
  String get layoutCellBodyEndSession => 'セッションを終了';

  @override
  String get layoutCellBodyEndTerminal => 'ターミナルを終了';

  @override
  String layoutCardCells(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n マス',
    );
    return '$_temp0';
  }

  @override
  String get layoutCardNameSeparator => '、';

  @override
  String get layoutCardDuplicate => '複製';

  @override
  String get layoutCardDelete => '削除…';

  @override
  String layoutCardDeleteFailed(String error) {
    return '削除できませんでした：$error';
  }

  @override
  String layoutCardSpoken(String title, String second) {
    return 'レイアウト $title、$second';
  }

  @override
  String layoutCardDeleteTitle(String name) {
    return 'レイアウト「$name」を削除しますか？';
  }

  @override
  String get layoutCardDeleteBody => '中のセッションは閉じません。';

  @override
  String get layoutCardDeleteOk => '削除';

  @override
  String get layoutStageBackToLayout => 'レイアウトに戻る';

  @override
  String layoutStageOffline(String device) {
    return 'オフライン · $device';
  }

  @override
  String layoutStageCellMenu(String n) {
    return 'マス $n のメニュー';
  }

  @override
  String get layoutStagePlace => 'セッションを置く';

  @override
  String get layoutStageEnded => '終了 · ';

  @override
  String get layoutStageReopen => '開き直す';

  @override
  String get layoutStageSmall => '縮小表示 · タップで拡大';

  @override
  String get sessionPickerNone => '開いているセッションはまだありません';

  @override
  String sessionPickerInto(String n) {
    return 'マス $n に入れる';
  }

  @override
  String layoutPeekInto(String n, String title) {
    return 'マス $n に入れる · $title';
  }

  @override
  String get layoutPeekEmpty => '空き';

  @override
  String layoutModelAutoTerminals(String dir, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'ターミナル $n 個',
    );
    return '$dir · $_temp0';
  }

  @override
  String layoutModelAutoSessions(String dir, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'セッション $n 個',
    );
    return '$dir · $_temp0';
  }

  @override
  String layoutModelAutoNumbered(String n) {
    return 'レイアウト $n';
  }

  @override
  String get widgetsOffline => '接続できません。つながると自動で戻ります。';

  @override
  String get homeNoNetwork => 'ネットワークがありません。つながると自動で戻ります。Wi‑Fi かモバイル通信がオンなら、「設定」で rApp にネットワークの使用が許可されているか確かめてください。';

  @override
  String get homeAfterConnect => 'つながると表示します。';

  @override
  String get homeEarlier => '離れていた間のもっと前のメッセージがあります。多すぎてここでは取り込めませんでした。';

  @override
  String get widgetsBack => '戻る';

  @override
  String widgetsYesterday(String time) {
    return '昨日 $time';
  }

  @override
  String widgetsDate(String month, String day, String time) {
    return '$month月$day日 $time';
  }

  @override
  String widgetsDateYear(String year, String month, String day, String time) {
    return '$year年$month月$day日 $time';
  }

  @override
  String get widgetsSpokenSeparator => '、';

  @override
  String widgetsSpokenOn(String what, String device) {
    return '$device の $what';
  }

  @override
  String get widgetsGoLook => '開いて見る';

  @override
  String get widgetsReconnect => '再接続';

  @override
  String get widgetsGotIt => '了解';

  @override
  String get widgetsEnterPassword => 'パスワードを入力';

  @override
  String get widgetsShowRaw => '原文を見る';

  @override
  String widgetsFiles(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'このセッションはファイルを $n 個渡しました',
    );
    return '$_temp0';
  }

  @override
  String get sessionViewReading => '読みやすい表示';

  @override
  String get sessionViewRaw => 'そのまま表示';

  @override
  String get sessionViewMore => 'その他';

  @override
  String get sessionViewWritingPanel => '入力パネル';

  @override
  String get sessionViewHideKeyboard => 'キーボードを閉じる';

  @override
  String get sessionViewType => '文字入力';

  @override
  String get sessionViewZoomReset => '元に戻す';

  @override
  String get sessionViewOpenTextBox => '入力欄を開く';

  @override
  String get devicesFirstTerminal => '最初のターミナルを開く';

  @override
  String get devicesFavorite => 'よく使う';

  @override
  String get devicesAdd => 'デバイスを追加';

  @override
  String get devicesTitle => 'デバイス';

  @override
  String get settingsComponents => 'コンポーネント';

  @override
  String get pmTitle => 'プロジェクトマネージャー';

  @override
  String get settingsLicenses => 'オープンソースライセンス';

  @override
  String get settingsThemeNote => 'スマホと展開した Pad の画面は同じテーマを使います。';

  @override
  String get sheetAssistant => 'アシスタント';

  @override
  String get sheetFiles => 'ファイル';

  @override
  String get assistantNotYet => 'アシスタントはまだ答えられません。いまはメモとして残しておきます。';

  @override
  String get assistantDelete => '削除';

  @override
  String get assistantHint => 'メモを書く';

  @override
  String get assistantSave => '保存';

  @override
  String get formPad => 'タブレット';

  @override
  String get cardKitSent => '送信しました';

  @override
  String get filesSheetFolder => 'フォルダー';

  @override
  String get filesSheetLoadFailed => '一覧を取得できませんでした';

  @override
  String get filesSheetRetry => 'もう一度試す';

  @override
  String get filesSheetEmpty => '一覧にファイルはもうありません';

  @override
  String get pmIntro => '各プロジェクトは 1 台のデバイスのホストが担当し、フリーゾーンはガーデナーが見守ります。行をタップすると、別のデバイスに変えたり外したりできます。';

  @override
  String get pmEmpty => 'プロジェクトはまだありません。';

  @override
  String get holdConfirm => 'もう一度タップして確認';

  @override
  String get viewDocNotes => '注釈';

  @override
  String get viewDocMore => 'その他';

  @override
  String get docVersions => 'バージョン';

  @override
  String get docNote => '注釈';

  @override
  String get docHighlight => 'ハイライト';

  @override
  String get docEditPara => '段落を編集';

  @override
  String docSavedHere(int n) {
    return 'このスマートフォンに保存しました。未送信 $n 件';
  }

  @override
  String docSavedTo(String device) {
    return '$device に保存しました';
  }

  @override
  String docEditOff(String device) {
    return '$device では編集がオフです。変更はこのスマートフォンに残ります';
  }

  @override
  String docStuck(int n) {
    return '$n 件を送信できませんでした';
  }

  @override
  String get docConflictOne => '1 か所が両方で変更されました。タップして選んでください';

  @override
  String docConflictMany(int n) {
    return '$n か所が両方で変更されました。タップして選んでください';
  }

  @override
  String get docCovered => 'あなたの変更が上書きされました。元に戻しますか？';

  @override
  String get docSource => 'このファイルは元の資料なので、見るだけです';

  @override
  String get docNotHere => 'このファイルはここでは編集できません';

  @override
  String get docReadOnly => 'このファイルは読み取り専用に設定されています';

  @override
  String get docDangling => '元の文が変わりました';

  @override
  String get docWaiting => 'ファイルの変更が落ち着いたら書き込みます';

  @override
  String get docHand => 'エージェントに渡す';

  @override
  String get docFull => '未送信の変更が多すぎます。先に接続してください';

  @override
  String get docTakeMine => '自分のを使う';

  @override
  String get docTakeNow => '今のを残す';

  @override
  String get docTakeBoth => '両方残す';

  @override
  String get docTakeFile => '自分のを別ファイルに保存';

  @override
  String get docNoPlace => 'ここには注釈を付けられません。近くの文を選んでください';

  @override
  String get docTooLong => '選べるのは 1000 文字までです';

  @override
  String get docNoHighlight => 'ここはハイライトできません。注釈なら付けられます';

  @override
  String get docParaTooLong => 'この段落は長すぎて、ここでは編集できません';

  @override
  String get docEditTooLong => '長すぎて保存できません。短くしてください';

  @override
  String get docNotSaved => '保存できませんでした。もう一度試してください';

  @override
  String get docSave => '保存';

  @override
  String get docNoteHint => '注釈を書く';

  @override
  String get docJustNote => 'メモだけ';

  @override
  String get docAskAgent => 'エージェントに質問';

  @override
  String get docNotesEmpty => '注釈はまだありません。文を選ぶと付けられます';

  @override
  String get docNotesNone => '注釈はありません';

  @override
  String get docGroupOpen => '未対応';

  @override
  String get docGroupDone => '対応済み';

  @override
  String get docWaitsAnswer => '回答待ち';

  @override
  String get docAnswered => '回答済み';

  @override
  String docAnsweredBy(String who) {
    return '$who が回答';
  }

  @override
  String get docClosed => '終了';

  @override
  String get docDone => '対応済み';

  @override
  String get docAskMore => 'さらに質問';

  @override
  String get docChange => '編集';

  @override
  String get docClose => '終了する';

  @override
  String get docReopen => '再開する';

  @override
  String get docRepick => '文を選び直す';

  @override
  String get docHangHint => 'この注釈が指す文を選んでください';

  @override
  String get docHangHere => 'ここに付ける';

  @override
  String get docNotFound => 'このページにその文は見つかりません';

  @override
  String docNotLoaded(String device) {
    return '$device から取得できませんでした';
  }

  @override
  String get docYou => '自分';

  @override
  String get docOnComputer => 'コンピューターで変更';

  @override
  String docWentBack(String who) {
    return '$who · 古いバージョンに戻しました';
  }

  @override
  String get docNow => '現在のバージョン';

  @override
  String get docRestoreThis => 'このバージョンに戻す';

  @override
  String get docCompare => 'その後の変更を見る';

  @override
  String get docVersionsNone => '以前のバージョンはありません';

  @override
  String get docAsksTitle => '残すほうを選ぶ';

  @override
  String get docMine => '自分の変更';

  @override
  String get docCurrent => '現在の内容';

  @override
  String get docGonePara => 'この段落はなくなりました';

  @override
  String get docCoveredTitle => 'あなたの変更が上書きされました';

  @override
  String get docRestoreEdit => '元に戻す';

  @override
  String get docLeaveIt => 'このままにする';

  @override
  String get docNothingLeft => 'すべて片付きました';

  @override
  String get docOutTitle => '未送信';

  @override
  String get docCopy => 'コピー';

  @override
  String get docCopied => 'コピーしました';

  @override
  String get docDrop => '破棄';

  @override
  String docOld(String device) {
    return '$device の rApp を更新してください';
  }

  @override
  String get docNotesGit => '注釈ファイルに Git の競合があります。コンピューターで直してください';

  @override
  String get docNoAgent => 'そのセッションに AI ツールはありません';

  @override
  String get docCopySentence => 'この文をコピー';

  @override
  String get docHanded => 'エージェントに伝えました';

  @override
  String get docListTitle => 'ドキュメント';

  @override
  String docListEmpty(String device) {
    return '$device で開いているドキュメントはありません';
  }

  @override
  String docLogin(String device) {
    return '先に $device にログインしてください';
  }

  @override
  String docKeptFull(String device) {
    return '$device の古いバージョンがいっぱいです。新しい変更は待機します';
  }

  @override
  String get docDraft => '書きかけがあります。タップして続ける';

  @override
  String get docDropAsk => '書いた内容を破棄しますか？';

  @override
  String get docDropKeep => '書き続ける';

  @override
  String get docDropOk => '破棄';

  @override
  String get docOverlap => 'この文にはすでに注釈があります';

  @override
  String get docNoNote => 'この注釈はもうありません';

  @override
  String get docNoVersion => 'その版は削除されました';

  @override
  String get docGone => 'ファイルがなくなりました';

  @override
  String get docEnded => 'そのターミナルは終了したため、変更できません';

  @override
  String get docNoEditHere => 'ここは編集できません。近くの段落を選んでください';

  @override
  String get docVersionGit => 'その版には Git の競合マークがあるため、戻せません';

  @override
  String docUnsent(int n) {
    return '未送信 $n 件';
  }

  @override
  String get docNotesFence => '注釈ファイルのコードブロックが閉じていません。コンピューターで直してください';

  @override
  String docNotTaken(String device) {
    return '$device はこの変更を受け付けませんでした';
  }

  @override
  String get docLeaveGone => 'なしのままにする';

  @override
  String docSince(String time) {
    return '$time 以降の変更';
  }

  @override
  String docRestoreAt(String time) {
    return '$time のバージョンに戻す';
  }

  @override
  String get docEditSection => 'このセクションを編集';

  @override
  String get docEditWhole => 'ドキュメント全体を編集';

  @override
  String get docWholeTooLong => '長すぎて全体は編集できません。セクションごとに編集してください';

  @override
  String get docNoSection => 'このドキュメントには見出しがないため、セクションごとには編集できません';

  @override
  String docHeld(String device, String section) {
    return '$device が「$section」を編集中です';
  }

  @override
  String docHeldWhole(String device) {
    return '$device がドキュメント全体を編集中です';
  }

  @override
  String docSavedMerged(String device) {
    return '$device に保存し、ほかの変更とまとめました';
  }

  @override
  String get docPutBack => 'あなたの変更が上書きされたので、元に戻しました';

  @override
  String get docUndoPutBack => '取り消す';

  @override
  String get docKeepPutBack => 'このままにする';

  @override
  String get docCompareNow => '今と比べる';

  @override
  String get docCompareThis => 'この版と比べる';

  @override
  String docUnchanged(String n) {
    return '変更なしの段落 $n 個';
  }

  @override
  String docVersionOf(int n, String who) {
    return '第 $n 版 · $who';
  }

  @override
  String docVersionLine(String who, String section, int n) {
    return '$whoが「$section」ほか $n か所を変更';
  }

  @override
  String docVersionLineOne(String who, String section) {
    return '$whoが「$section」を変更';
  }

  @override
  String docVersionOnComputer(String section, int n) {
    return 'コンピューターで「$section」ほか $n か所を変更';
  }

  @override
  String docVersionOnComputerOne(String section) {
    return 'コンピューターで「$section」を変更';
  }

  @override
  String docVersionPutBack(String section) {
    return 'rApp が「$section」を元に戻しました';
  }

  @override
  String get docByRApp => 'rApp が元に戻しました';

  @override
  String docByTool(String tool, String where) {
    return '$tool（$where）';
  }

  @override
  String get docTopPart => '冒頭';

  @override
  String docCompareNowTitle(int n) {
    return '第 $n 版と現在';
  }

  @override
  String docCompareTwoTitle(int a, int b) {
    return '第 $a 版と第 $b 版';
  }

  @override
  String docSumChanged(int n) {
    return '変更 $n か所';
  }

  @override
  String docSumAdded(int n) {
    return '追加 $n か所';
  }

  @override
  String docSumRemoved(int n) {
    return '削除 $n か所';
  }

  @override
  String get docSumSame => '違いはありません';

  @override
  String get docSentenceBoth => 'この文は両方で変更されました';

  @override
  String get docKeepBothSentences => '両方残す';

  @override
  String get docUseOther => '別のコンピューターを使う';

  @override
  String get docLooking => 'ほかのコンピューターでこのドキュメントを探しています…';

  @override
  String docFoundOn(String device, String time, int n) {
    return '$device：$time の版。このスマートフォンとの違いは $n か所';
  }

  @override
  String get docFoundNone => 'ほかのコンピューターにはこのドキュメントがありません';

  @override
  String get docNoHome => 'このドキュメントは Vault にも Git リポジトリにもないため、ほかのコンピューターでは見つかりません';

  @override
  String docUnsentGoes(int n, String device) {
    return '未送信の $n 件は、切り替えると $device に送られます';
  }

  @override
  String docMakeMain(String device) {
    return '$device をメインにする';
  }

  @override
  String docSwitchAsk(String old) {
    return 'この後 $old で変更した内容は、自動では移りません。切り替えますか？';
  }

  @override
  String docSwitched(String device, String date) {
    return '現在は $device がメインです（$date に切り替え）';
  }

  @override
  String docMovedTo(String device) {
    return 'このドキュメントは現在 $device がメインです';
  }

  @override
  String docBehind(String device, int n) {
    return '$device には、切り替え後の変更が $n か所あります';
  }

  @override
  String get docBringOver => '取り込む';

  @override
  String docSwitchBack(String device) {
    return '$device に戻す';
  }

  @override
  String get docSectionTooLong => 'このセクションは長すぎるため、ここでは編集できません';

  @override
  String get docCannotEditNow => '今は編集できません。しばらくしてからもう一度お試しください';

  @override
  String get docSwitchYes => '切り替える';

  @override
  String docFoundOnPlain(String device, String time) {
    return '$device：$time の版';
  }

  @override
  String get docSwitchFailed => '切り替えられませんでした。しばらくしてからもう一度お試しください';

  @override
  String get docWhereFailed => 'ほかのコンピューターを探せませんでした。しばらくしてからもう一度お試しください';

  @override
  String get homeHoldGroup => '長押しで全員に話す';

  @override
  String get homeGroupShort => '全員';

  @override
  String homeGroupSaid(String name, String how) {
    return '$name に話しました · $how';
  }

  @override
  String get assistantMoved => 'これからの話は全員へ：ホームで長押しすると全員に話します。以前この端末に残したメモはここにあります。';

  @override
  String get replyAllowSession => 'このセッション中は許可';

  @override
  String replyAllowProject(String project) {
    return '$project では許可';
  }

  @override
  String get replyAllowedSession => 'このセッション中は許可しました';

  @override
  String replyAllowedProject(String project) {
    return '$project では許可しました';
  }
}
