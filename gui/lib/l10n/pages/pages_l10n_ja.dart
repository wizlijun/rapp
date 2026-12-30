// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'pages_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class PagesL10nJa extends PagesL10n {
  PagesL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get appProfileModeDuogray => '2色・グレー';

  @override
  String get appProfileModeDuocolor => '2色・カラー';

  @override
  String get appProfileModeColor16 => 'フルカラー';

  @override
  String get appProfileDensitySaver1x => 'データ節約 1x';

  @override
  String get appProfileDensityAdaptive => '自動調整';

  @override
  String get appProfileDensityOriginal => 'オリジナル';

  @override
  String get appProfileKindAny => 'すべての種類';

  @override
  String get appProfileKindNormal => '通常のウインドウ';

  @override
  String get appProfileKindDialog => 'ダイアログ';

  @override
  String get appProfileKindFloating => 'フローティングウインドウ';

  @override
  String get appProfileKindSheet => 'シート';

  @override
  String get appProfileKindPopover => 'ポップオーバー';

  @override
  String get appProfileKindMenu => 'メニュー';

  @override
  String get appProfileKindTooltip => 'ツールチップ';

  @override
  String get appProfileActionHide => '隠す';

  @override
  String get appProfileActionNoComposer => '入力エリアなし';

  @override
  String get appProfileNewTitle => '新しいアプリ設定';

  @override
  String appProfileTitle(String name) {
    return 'アプリ設定 · $name';
  }

  @override
  String get appProfileHealthOk => '正常';

  @override
  String get appProfileHealthSwitched => '別のバリエーションに自動で切り替えました';

  @override
  String get appProfileHealthUnfit => '合っていません';

  @override
  String get appProfileHealthInvalid => 'ルールを読み込めません';

  @override
  String get appProfileStateRules => '状態ルール';

  @override
  String get appProfileRulesAuto => '自動';

  @override
  String get appProfileRulesOff => 'オフ';

  @override
  String get appProfileRulesPack => '指定';

  @override
  String get appProfileRulesPackHint => 'パック名';

  @override
  String get appProfileRulesNoSession => 'セッションが開いていないため、使用中のパックはわかりません';

  @override
  String get appProfileRulesNone => '使用中のパック：なし';

  @override
  String appProfileRulesUsed(String pack, int rev, String source) {
    return '使用中のパック：$pack · 改訂 $rev · $source';
  }

  @override
  String appProfileRulesUsedPatched(String pack, int rev, String source) {
    return '使用中のパック：$pack · 改訂 $rev · $source（パッチあり）';
  }

  @override
  String get appProfileLayerBuiltin => '内蔵';

  @override
  String get appProfileLayerMine => '自分用';

  @override
  String appProfileRulesTally(int tested, int seen, int reported, int untested) {
    return '検証：検証済み $tested · 確認済み $seen · 報告あり $reported · 未検証 $untested';
  }

  @override
  String appProfileRulesHealth(String health) {
    return '状況：$health';
  }

  @override
  String get appProfileRulesStale => '状態ルールが古くなっているかもしれません';

  @override
  String appProfileAppVersion(String version) {
    return 'アプリのバージョン：$version';
  }

  @override
  String appProfileRulesUnreadable(int count) {
    return '「自分用」に読み込めないファイルが $count 個あります';
  }

  @override
  String get appProfileRuleTitleHint => 'タイトル（* は任意の文字）。空欄ならタイトルは見ません';

  @override
  String get appProfileMoveUp => '上へ';

  @override
  String get appProfileMoveDown => '下へ';

  @override
  String get appProfileDelete => '削除';

  @override
  String get appProfileRuleAllWindows => 'このルールはこのアプリのすべてのサブウインドウに適用されます';

  @override
  String get appProfileRuleMayWait => '応答を待っているかもしれません';

  @override
  String get appProfileUntested => '未検証';

  @override
  String get appProfileName => '名前';

  @override
  String get appProfileIds => 'ID（カンマ区切り）';

  @override
  String get appProfileIdsMissing => 'ID を 1 つ以上入力してください';

  @override
  String get appProfilePicture => '画面';

  @override
  String get appProfileMode => 'モード';

  @override
  String get appProfileDensity => '密度';

  @override
  String get appProfileFps => 'FPS';

  @override
  String get appProfileFocusPane => 'スマート時はフォーカスで分割';

  @override
  String get appProfileAfterSend => '送信後';

  @override
  String get appProfilePasteOnly => '貼り付けのみ（Enter は押さない）';

  @override
  String get appProfilePasteEnter => '貼り付けて Enter を押し、入力パネルを閉じる';

  @override
  String get appProfileComposer => '入力エリア';

  @override
  String get appProfileShowComposer => '「入力」を表示';

  @override
  String get appProfileRecordInput => 'このアプリに送った文を記録';

  @override
  String get appProfileRecordInputNote => 'オフにすると、下書きはこのデバイスにだけ保存されます';

  @override
  String get appProfileTypeToCompose => '画面上で文字キーを押すと入力パネルを開く';

  @override
  String get appProfileTypeToComposeNote => 'オフにすると、文字はそのままこのアプリに送られます。Figma、ゲーム、パスワード管理アプリ向けです';

  @override
  String get appProfileChinese => '画面上で中国語を入力';

  @override
  String get appProfileChineseLiveNote => '確定で送信：確定するたびに送り、入力履歴には残しません。このバージョンではまだ未完成のため、今は「その場の入力バー」と同じ動きです';

  @override
  String get appProfileChinesePanelNote => 'このデバイスを中国語入力にして文字を押すと、入力パネルが開き、文字はピンインに入ります';

  @override
  String get appProfileChineseBarNote => 'このデバイスを中国語入力にして文字を押すと、カーソル位置に入力バーが出ます。Enter で送信します';

  @override
  String get appProfileRemoteIme => '接続先の入力方式を使う';

  @override
  String get appProfileRemoteImeNote => 'キーはそのまま送られ、接続先の入力方式で入力します。入力バーは出ません';

  @override
  String get appProfilePhraseStrip => '定型文バー';

  @override
  String get appProfilePhraseStripNote => 'キーバーの上に定型文が 1 列並びます。タップすると送信して Enter を押します';

  @override
  String get appProfileRime => '物理キーボードでは内蔵の入力方式を使う';

  @override
  String get appProfileRimeNote => 'オフにすると、このアプリの入力パネルはシステムの入力方式を使います';

  @override
  String get appProfileInputPointNone => '入力欄の位置：未設定（セッションの「このデバイス」メニューの「入力エリアを指定」で設定）';

  @override
  String appProfileInputPointBottom(int x, int dy) {
    return '入力欄の位置：左から $x%、下から $dy pt。送信前にここをタップします';
  }

  @override
  String appProfileInputPointTop(int x, int dy) {
    return '入力欄の位置：左から $x%、上から $dy pt。送信前にここをタップします';
  }

  @override
  String get appProfileClear => 'クリア';

  @override
  String get appProfileComposerAtDefault => '入力パネルの位置：下中央（デフォルト）';

  @override
  String appProfileComposerAtBottom(int x, int dy) {
    return '入力パネルの位置：左から $x%、下から $dy';
  }

  @override
  String appProfileComposerAtTop(int x, int dy) {
    return '入力パネルの位置：左から $x%、上から $dy';
  }

  @override
  String get appProfileBackToDefault => 'デフォルトに戻す';

  @override
  String get appProfileWindowRules => 'ウインドウのルール';

  @override
  String get appProfileAddRule => 'ルールを追加';

  @override
  String get appProfileSave => '保存';

  @override
  String get appProfilesTitle => 'アプリ設定';

  @override
  String get appProfilesNew => '新規';

  @override
  String get appProfilesOpenFolder => '設定フォルダーを開く';

  @override
  String appProfilesDuplicate(String name) {
    return '$name と重複';
  }

  @override
  String get appProfilesEdit => '編集';

  @override
  String get appProfilesRestoreBuiltin => '内蔵に戻す';

  @override
  String get layoutTitle => 'キー配列';

  @override
  String layoutRow(int n) {
    return '$n 行目';
  }

  @override
  String get layoutRow2Blocked => '1 行目が 10 個のときは 2 行目に追加できません：⋯ が 1 行目の 1 つを使います';

  @override
  String get layoutHintReplace => '下のキーをタップすると、ここと入れ替わります';

  @override
  String layoutHintAdd(int n) {
    return '下のキーをタップすると $n 行目の末尾に追加されます';
  }

  @override
  String get layoutHintStart => 'まずキーか、行末の ＋ をタップ';

  @override
  String get layoutDeleteCell => 'このキーを削除';

  @override
  String get layoutRules => '1 行に最大 10 個。2 行目にキーがあるときは 1 行目は 9 個までで、⋯ が 1 行目の末尾に入ります。ドラッグで動かせるのは同じ行の中だけです。別の行へ移すには、削除してからその行に追加してください。';

  @override
  String get layoutRestore => 'デフォルトの配列に戻す';

  @override
  String get cmdsTitle => 'コマンド';

  @override
  String get cmdsNewTitle => 'コマンドを追加';

  @override
  String get cmdsEditTitle => 'コマンドを編集';

  @override
  String get cmdsLabelHint => 'キーの表示（バーに出る文字）';

  @override
  String get cmdsPickKey => 'キーを選ぶ';

  @override
  String get cmdsTextHint => '送る文字（例：/clear）。空欄＝なし';

  @override
  String get cmdsModeText => 'テキスト';

  @override
  String get cmdsModeKey => 'キー';

  @override
  String get cmdsResetRow => 'この項目を戻す';

  @override
  String get cmdsAdd => '＋ コマンドを追加';

  @override
  String get cmdsReset => 'デフォルトに戻す';

  @override
  String get cmdsNote => 'コマンドは、テキストターミナルで Claude Code、Codex、OpenCode などのツールを認識したときだけ表示されます。';

  @override
  String get phrasesTitle => '定型文';

  @override
  String get phrasesNewTitle => '定型文を追加';

  @override
  String get phrasesEditTitle => '定型文を編集';

  @override
  String get phrasesTextHint => '送る文';

  @override
  String get phrasesAfterTap => 'タップしたら';

  @override
  String get phrasesSend => '送信して Enter';

  @override
  String get phrasesPut => '入力欄に入れる';

  @override
  String get phrasesShowStrip => '定型文バーを表示';

  @override
  String get phrasesShowStripNote => 'キーバーの上に表示。タップすると送信して Enter を押します。書きかけの下書きはそのままです';

  @override
  String get phrasesAdd => '＋ 定型文を追加';

  @override
  String get phrasesReset => 'デフォルトに戻す';

  @override
  String get phrasesNote => '定型文は送信のあと必ず Enter を 1 回押します。接続先がメニューや選択画面で止まっているときは、Enter でいまハイライトされている項目が選ばれます。タップする前に画面を確認してください。';

  @override
  String get quickSyncLocal => 'このデバイスだけに保存（センターサービスなし）';

  @override
  String get quickSyncSynced => 'センターサービスと同期済み';

  @override
  String quickSyncSyncedOn(String device) {
    return '$device のセンターサービスと同期済み';
  }

  @override
  String get quickSyncWaiting => 'センターサービスにつながりません。つながったら変更を同期します';

  @override
  String get renameNameRule => '名前は 1〜64 文字、改行なしで';

  @override
  String get renameFailed => '名前を変更できませんでした。あとでもう一度お試しください';

  @override
  String get renameUpgradeService => '先にこのデバイスの rApp サービスをアップデートしてください';

  @override
  String get renameNoCenter => 'センターサービスに接続していません';

  @override
  String get renameOldCenter => 'センターサービスのバージョンが古すぎます。アップデートすると名前を変更できます';

  @override
  String get renameReopen => 'アプリを開き直すと反映されます';

  @override
  String get renameAction => '名前を変更';

  @override
  String get renameNewName => '新しい名前';

  @override
  String renameIdChanged(String id) {
    return 'ほかのデバイスとデバイス ID が重複していたため、新しい ID $id に変わりました。以前このデバイスを追加したデバイスでは、追加し直してください。';
  }

  @override
  String get renameGotIt => '了解';

  @override
  String get dataCantOpenFolder => 'フォルダーを開けません';

  @override
  String get dataNewLocation => '新しい場所';

  @override
  String get dataPathHint => 'フォルダーのフルパス';

  @override
  String get dataOk => 'OK';

  @override
  String dataAdoptBody(String to, String from) {
    return '$to にはすでに rApp のデータがあるので、そのまま使います。$from のデータはコピーしません。サービスが再起動するので、接続中のセッションは一度切れます。';
  }

  @override
  String dataCopyBody(String from, String to) {
    return '$from のデータを $to にコピーします。元のデータはそのまま残ります。サービスが再起動するので、接続中のセッションは一度切れます。';
  }

  @override
  String get dataMoveTitle => 'データフォルダーの場所を変更しますか？';

  @override
  String get dataMoveConfirm => '変更';

  @override
  String get dataEnvSet => '場所は環境変数 RAPP_HOME で決まっています';

  @override
  String get dataChangeLocation => '場所を変更…';

  @override
  String get dataBackToDefault => 'デフォルトに戻す';

  @override
  String get dataTitle => 'データフォルダー';

  @override
  String get dataLocation => '場所';

  @override
  String get dataOpen => 'データフォルダーを開く';

  @override
  String get iosLocalName => '名前';

  @override
  String get iosLocalDataUsage => 'データ使用量';

  @override
  String get iosLocalCounting => '計算中…';

  @override
  String get iosLocalVersion => 'バージョン';

  @override
  String get iosLocalKeepAwake => '画面を常にオン';

  @override
  String get iosLocalKeepAwakeNote => 'セッション中は画面が自動で消えません';

  @override
  String get iosLocalChangeAccess => '接続設定を変更';

  @override
  String get iosLocalSetUpAccess => '接続を設定';

  @override
  String get localTitle => 'このデバイス';

  @override
  String get localShow => '表示';

  @override
  String get localHide => '非表示';

  @override
  String get localNotSet => '未設定';

  @override
  String get localRelayAddress => '中継サーバーのアドレス';

  @override
  String get localSave => '保存';

  @override
  String get localMultiAccount => 'この Mac では複数のアカウントが同時にログインしています。バックグラウンドのアカウントは、rApp のデバイスのパスワードを知っていればログインパスワードなしでリモートから操作できます。アカウントごとに別のデバイスのパスワードを設定してください。';

  @override
  String get localBadInstallerUrl => 'インストーラーのアドレスが無効です';

  @override
  String get localCantOpenBrowser => 'ブラウザーを開けません';

  @override
  String get localCheckFileVault => 'FileVault がオンです：再起動後はまずこの Mac でディスクのロックを解除する必要があり、リモートから接続できません';

  @override
  String get localCheckDaemon => 'バックグラウンドサービスが動いていません：システム設定 → 一般 → ログイン項目 で rApp をオンにしてください';

  @override
  String get localCheckData => 'データの保存場所が起動時に読めません：ログインするまでこの Mac に接続できません';

  @override
  String get localCheckAutoRestart => '停電後に自動で起動しません：システム設定 → エネルギー でオンにできます';

  @override
  String get localCopiedConnect => '接続文字列をコピーしました。パスワードと同じなので、自分にだけ送ってください';

  @override
  String get localAwake => '作業中のターミナルがある間はスリープしない';

  @override
  String get localAwakeNote => 'ターミナルが作業中か返事待ちの間、このコンピューターは自動ではスリープしません。蓋を閉じたときやバッテリーが少ないときは通常どおりスリープします。';

  @override
  String localAwakeHeld(int count) {
    return '$count 個のターミナルが作業中なので、スリープしません';
  }

  @override
  String get localAwakeHeldIdle => 'ターミナルが落ち着きました。2 分ほどでスリープできるようになります';

  @override
  String get localAwakeFailing => 'スリープを止められませんでした。通常どおりスリープすることがあります。';

  @override
  String get localAutoLock => 'リモートのアプリがすべて閉じたら画面をロック';

  @override
  String get localNoLockOn => '「ロックしない」がオンなので、いまは自動でロックしません';

  @override
  String get localAutoLockNoteMac => 'ロック後、B がアプリを開くにはこの Mac のログインパスワードが必要です。';

  @override
  String get localAutoLockNotePc => 'ロック後、B がアプリを開くにはこのコンピューターのログインパスワードが必要です。';

  @override
  String get localNoServiceBinary => 'rapp-service が見つかりません';

  @override
  String localDone(String action) {
    return '実行しました：$action';
  }

  @override
  String get localCopiedId => 'ID をコピーしました';

  @override
  String get localCopiedPassword => 'パスワードをコピーしました';

  @override
  String get localCopiedKey => 'key をコピーしました';

  @override
  String get localShowQr => 'QR コードを表示';

  @override
  String get localCopyId => 'ID をコピー';

  @override
  String get localNoIdYet => '（まだありません）';

  @override
  String localLanAddresses(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'LAN アドレス（$count 件）',
    );
    return '$_temp0';
  }

  @override
  String get localPassword => 'パスワード';

  @override
  String get localHidePassword => 'パスワードを隠す';

  @override
  String get localShowPassword => 'パスワードを表示';

  @override
  String get localCopyPassword => 'パスワードをコピー';

  @override
  String get localChangePassword => 'パスワードを変更';

  @override
  String get localCopyConnect => '接続文字列をコピー';

  @override
  String get localName => '名前';

  @override
  String get localNewPassword => '新しいパスワード';

  @override
  String get localPasswordNote => '変更すると、このコンピューターに接続中のデバイスはすべて切断され、再接続には新しいパスワードが必要です。';

  @override
  String get localSaved => '保存しました';

  @override
  String get localPasswordSavedAnyway => '新しいパスワードは有効になりましたが、ログイン済みデバイスの記録は消えていません';

  @override
  String get localRelayConnected => '接続中';

  @override
  String get localRelayConnecting => '接続しています';

  @override
  String localRelayConnectingWhy(String reason) {
    return '接続しています：$reason';
  }

  @override
  String localRelayError(String reason) {
    return 'エラー：$reason';
  }

  @override
  String get localRelay => '中継サーバー';

  @override
  String get localChangeRelay => '中継サーバーを変更';

  @override
  String get localStatus => '状態';

  @override
  String get localKeyChanged => 'セキュリティの変更：中継サーバーの key が変わりました';

  @override
  String get localNewKeyBad => 'エラー：新しい key が正しくありません';

  @override
  String get localKeyChangedNote => 'このデバイスは中継サーバーから切断されました。中継サーバーの管理者に新しい key をもらって入力してください。';

  @override
  String get localEnterNewKey => '新しい key を入力';

  @override
  String get localPaste => '貼り付け';

  @override
  String get localCopyKey => 'key をコピー';

  @override
  String get localStart => '起動';

  @override
  String get localStop => '停止';

  @override
  String get localRestart => '再起動';

  @override
  String get localService => 'サービス';

  @override
  String localServiceDown(String reason) {
    return '停止中（$reason）';
  }

  @override
  String get localServiceUp => '実行中';

  @override
  String get localPairedUnreadable => 'ログイン済みデバイスの記録を読めません。いまは key だけで接続を許可しています';

  @override
  String get localPermissions => '権限';

  @override
  String get localDesktop => 'デスクトップ';

  @override
  String get localDesktopReady => 'ほかのデバイスから接続できます';

  @override
  String get localNoDesktop => '共有できるデスクトップが見つかりません';

  @override
  String get localResident => '常駐';

  @override
  String get localResidentSystem => 'システムサービス付き';

  @override
  String get localResidentUser => '自分だけ';

  @override
  String get localDisplay => 'ディスプレイ';

  @override
  String get localDisplayOn => 'ディスプレイ接続済み';

  @override
  String get localNoDisplay => 'ディスプレイが見つかりません';

  @override
  String localPermissionMarks(String screen, String access) {
    return '画面収録 $screen   アクセシビリティ $access';
  }

  @override
  String get localSessions => 'セッション';

  @override
  String localSessionsOpen(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 件アクセス中',
    );
    return '$_temp0';
  }

  @override
  String get localCapsUnknown => 'バックグラウンドサービスを起動またはアップデートすると、このデバイスで共有できるものを確認できます。';

  @override
  String get localCapsDesktopTerminal => 'このデバイスはデスクトップ共有、ポート共有、テキストターミナルに対応しています。単一アプリの共有にはまだ対応していません。';

  @override
  String get localCapsDesktop => 'このデバイスはデスクトップ共有とポート共有に対応しています。単一アプリの共有にはまだ対応していません。';

  @override
  String get localCapsTerminal => 'このデバイスはポート共有とテキストターミナルに対応しています。このサービスはデスクトップ共有を提供していません。';

  @override
  String get localCapsPorts => 'このデバイスはポート共有に対応しています。このサービスはデスクトップ共有を提供していません。';

  @override
  String get trustNote => '許可した種類はこのデバイスの Host にだけ効きます。ほかのターミナルは今まで通りあなたに確認します。取り消せない削除や変更、お金を使うこと、あなたの名前で外に出すこと、セキュリティ設定そのものの変更の 4 種類は、いつも確認が必要で、許可できません。';

  @override
  String trustAppLabel(String device, String app) {
    return 'Host に $device の $app を使わせる';
  }

  @override
  String get trustThisDevice => 'このデバイス';

  @override
  String get trustTitle => '自動許可';

  @override
  String get trustNoDevices => 'まだデバイスがありません';

  @override
  String trustFailed(String error) {
    return 'うまくいきませんでした：$error';
  }

  @override
  String get trustRegretNoClose => '今回通したものは取り消されません。この種類のコマンドの回数がリセットされるだけです。';

  @override
  String trustRegretReadOnly(String kind) {
    return '$kind をオフにします。中のコマンドはまたあなたの確認待ちに戻ります';
  }

  @override
  String trustRegretReadOnlyMore(String kind, String others) {
    return '$kind をオフにします。中のコマンドはまたあなたの確認待ちに戻ります。$others も取り消します';
  }

  @override
  String trustRegretOthers(String others) {
    return '$others を取り消して、回数をリセットしますか？';
  }

  @override
  String get trustConfirm => 'OK';

  @override
  String trustOneCommand(String command) {
    return 'このコマンド：$command';
  }

  @override
  String trustPageTitle(String device) {
    return '自動許可 · $device';
  }

  @override
  String get trustLoading => '読み込み中…';

  @override
  String get trustTooOld => 'このデバイスの rApp は古いため、自動許可がありません';

  @override
  String trustCantRead(String error) {
    return '読み込めません：$error';
  }

  @override
  String get trustBuiltinHeading => '組み込みの 4 種類';

  @override
  String get trustOpenHeading => '許可済み';

  @override
  String get trustNoOthers => 'ほかにはありません';

  @override
  String get trustDefaultOpen => 'rApp の既定で許可';

  @override
  String get trustRevoke => '取り消す';

  @override
  String get trustRecentHeading => '最近の記録';

  @override
  String get trustNoRecent => '過去 7 日間の記録はありません';

  @override
  String get trustProposalsHeading => 'Host に任せられるもの';

  @override
  String trustProposalCount(int count) {
    return '$count 回許可し、一度も拒否していません';
  }

  @override
  String get trustNotNeeded => '不要';

  @override
  String get trustHandToHost => 'Host に任せる';

  @override
  String trustWhen(int month, int day, String time) {
    return '$month月$day日 $time';
  }

  @override
  String get trustDecisionOpen => '許可済み、そのまま実行';

  @override
  String get trustDecisionAllowedOnce => '今回だけ許可';

  @override
  String get trustDecisionDenied => '拒否';

  @override
  String get trustDecisionVoid => '無効';

  @override
  String get trustDecisionExpired => '期限切れ';

  @override
  String get trustDecisionRefused => 'ターミナルに答えさせなかった';

  @override
  String get trustDecisionAnswered => '人が確認ダイアログに答えた';

  @override
  String get trustDecisionOpened => '許可';

  @override
  String get trustDecisionClosed => '取り消し';

  @override
  String get trustWhoYou => 'あなた';

  @override
  String get trustWhoTerminal => 'あるターミナル';

  @override
  String get trustAlwaysAsk => '常に確認';

  @override
  String get trustUnknownCommand => '判別できないコマンド';

  @override
  String get trustListSeparator => '、';

  @override
  String trustYouSaid(String said) {
    return 'あなたの言葉：$said';
  }

  @override
  String get trustRegretted => '「通すべきでなかった」と記録済み';

  @override
  String get trustRegret => '今回は通すべきでなかった';

  @override
  String get trustOpenThisKind => 'この種類を許可';

  @override
  String trustOpenKind(String kind) {
    return '$kind を許可';
  }

  @override
  String get trustOpenThisOne => 'これを許可';

  @override
  String get syncBlockPrefs => '設定';

  @override
  String get syncBlockInputs => '入力履歴';

  @override
  String get syncBlockPins => 'ピン留めしたテキスト';

  @override
  String get syncBlockRules => 'ステータスルール';

  @override
  String get syncBlockState => '状態';

  @override
  String get syncBlockDevices => 'デバイス名';

  @override
  String get syncBlockGather => 'プロジェクトデータ';

  @override
  String get syncBlockWho => '能力ディレクトリ';

  @override
  String get syncSynced => '同期済み';

  @override
  String get syncPending => '未送信の変更があります';

  @override
  String syncPendingFor(int minutes) {
    return '未送信の変更があります（$minutes 分）';
  }

  @override
  String get syncLocal => 'このデバイスだけに保存';

  @override
  String get syncOld => 'このデバイスだけに保存（センターサービスが古い）';

  @override
  String get syncWaiting => 'センターサービスにつながりません。つながったら同期します';

  @override
  String get syncQuickItems => '定型文、コマンド、スター、キーボード配列';

  @override
  String get syncTitle => '同期';

  @override
  String get syncViaCenter => 'デバイス間のデータはセンターサービスで同期します';

  @override
  String syncUsingCenter(String device) {
    return '$device のセンターサービスを使用中';
  }

  @override
  String syncOtherCenter(String device) {
    return '$device でもセンターサービスが動いています。デバイスごとに別のものにつながり、設定が合わなくなるかもしれません';
  }

  @override
  String get syncTurnItOff => '止める';

  @override
  String syncCenterSize(String size) {
    return 'センターサービスのデータ：$size';
  }

  @override
  String syncCenterSizeOver(String size) {
    return 'センターサービスのデータが $size あります。多めなので整理できます';
  }

  @override
  String get syncCleanup => '整理…';

  @override
  String get syncRulesHistory => 'ステータスルールの履歴…';

  @override
  String syncDropInputsConfirm(String month) {
    return '$month より前の入力履歴を削除しますか？すべてのデバイスから削除され、元に戻せません。';
  }

  @override
  String get syncDelete => '削除';

  @override
  String get syncDropFailed => '削除できませんでした。あとでもう一度試してください';

  @override
  String syncDroppedEntries(int count) {
    return '$count 件削除しました';
  }

  @override
  String get syncCleanupTitle => 'センターサービスのデータを整理';

  @override
  String syncBlockSize(String name, String size) {
    return '$name：$size';
  }

  @override
  String get syncInputsHint => '月を選ぶと、それより前の入力履歴をすべて削除します。';

  @override
  String get syncLoading => '読み込み中…';

  @override
  String get syncNoInputs => 'センターサービスに入力履歴はありません';

  @override
  String syncMonthLine(String month, int count, String size) {
    return '$month：$count 件、$size';
  }

  @override
  String syncDropBeforeMonth(String month) {
    return '$month より前を削除';
  }

  @override
  String get syncPinsHint => 'クリップボードでピン留めを外すと、すべてのデバイスから削除されます。';

  @override
  String get syncOldRules => 'ステータスルールの古いバージョン';

  @override
  String get syncOpenRulesHistory => 'ステータスルールの履歴を開く…';

  @override
  String get syncVersionDeleted => '（この版は削除）';

  @override
  String get syncVersionUnreadable => 'この版を読み込めません';

  @override
  String get syncRestored => 'この版に戻しました';

  @override
  String get syncRestoreFailed => '戻せませんでした';

  @override
  String get syncRestore => 'この版に戻す';

  @override
  String syncDropVersionsConfirm(String when) {
    return '$when より前の古い版を削除しますか？使用中の版は残ります。';
  }

  @override
  String get syncDropVersionsFailed => '削除できませんでした';

  @override
  String syncDroppedVersions(int count) {
    return '古い版を $count 件削除しました';
  }

  @override
  String get syncRulesHistoryTitle => 'ステータスルールの履歴';

  @override
  String get syncHistoryNeedsCenter => '履歴に対応したセンターサービスにつなぐと見られます';

  @override
  String get syncNoRules => '自分のステータスルールはまだありません';

  @override
  String get syncAllRules => 'すべてのルール';

  @override
  String get syncVersionInUse => '（使用中）';

  @override
  String get syncVersionDeletedMark => '（削除）';

  @override
  String get syncDropBeforeTooltip => 'この版より前の古い版を削除';

  @override
  String get permRestart => '再起動';

  @override
  String get permOpenSettings => 'システム設定を開く';

  @override
  String get permResetRecords => '設定でオンにしたのに ✗ のまま？許可の記録をリセット';

  @override
  String get permAccessibilityManual => 'アクセシビリティの古い記録はシステム設定で削除します：rApp を選び、「−」をクリックして、もう一度追加します。';

  @override
  String permAutoCheck(String button) {
    return '許可するとここが自動で ✓ になります。変わらないときは「$button」をクリックしてください。';
  }

  @override
  String get permGuideTitle => '別のコンピューターからこのコンピューターの app を使えるようにする';

  @override
  String get permServiceNotRunning => 'サービスが動いていません';

  @override
  String get permRestartService => 'サービスを再起動';

  @override
  String get permLater => 'あとで';

  @override
  String get permDone => '完了';

  @override
  String stateConnected(String url) {
    return '$url に接続中';
  }

  @override
  String get stateUnreachable => '接続できません';

  @override
  String get stateNone => 'センターサービスが見つかりません';

  @override
  String get stateOff => 'オフ';

  @override
  String get stateConnecting => '接続中…';

  @override
  String get stateShareLink => '共有リンク';

  @override
  String get stateShareForever => '既定で無期限';

  @override
  String stateShareDays(int days) {
    return '既定で $days 日';
  }

  @override
  String get stateShareNotSet => '未設定';

  @override
  String get stateTitle => 'センターサービス';

  @override
  String get stateAuto => '自動';

  @override
  String get stateModeOff => 'オフ';

  @override
  String get stateManual => 'アドレスを入力';

  @override
  String get accessLogTitle => 'アクセス記録';

  @override
  String get accessLogRefresh => '更新';

  @override
  String accessLogReadFailed(String error) {
    return '読み込みに失敗しました：$error';
  }

  @override
  String get accessLogLoading => '読み込み中…';

  @override
  String get accessLogEmpty => '（まだ記録はありません）';

  @override
  String get accessLogMore => 'もっと見る';

  @override
  String get accessLogOpenFolder => 'ログフォルダーを開く';

  @override
  String get appLockTitle => 'アプリロック';

  @override
  String get appLockAskFirst => 'rApp を開くときにパスワードを求める';

  @override
  String appLockWhose(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'このデバイスは誰のもの',
        'other': 'このパソコンは誰のもの',
      },
    );
    return '$_temp0';
  }

  @override
  String get appLockMine => '自分の';

  @override
  String appLockNotMine(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': '自分のデバイスではない',
        'other': '自分のパソコンではない',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockQuick(String method) {
    String _temp0 = intl.Intl.selectLogic(
      method,
      {
        'face': '顔認証でロック解除',
        'other': '指紋認証でロック解除',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockPublicNote(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'ほかの人は接続できません。1 分以上離れると消去します。',
        'other': 'ほかの人は接続できません。ウィンドウを閉じると消去します。',
      },
    );
    return '$_temp0';
  }

  @override
  String get appLockChangePin => 'パスワードを変更';

  @override
  String get appLockWipeQuit => '消去して終了';

  @override
  String get appLockWipeAsk => '消去して終了しますか？';

  @override
  String appLockWipeBody(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'このデバイスの rApp のデータを削除して終了します。',
        'other': 'このパソコンの rApp のデータを削除して終了します。',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockWipeFailed(String why) {
    return '消去できませんでした：$why';
  }

  @override
  String get appLockNewPin => '新しいパスワード（4〜20 文字）';

  @override
  String get appLockWrong => 'パスワードが違います。もう一度入力してください';

  @override
  String appLockWait(int seconds) {
    return '間違いが多すぎます。$seconds 秒後にもう一度どうぞ';
  }

  @override
  String get appLockEnterPin => 'パスワードを入力';

  @override
  String get appLockAgain => 'もう一度入力';

  @override
  String get appLockMismatch => '一致しません。もう一度入力してください';

  @override
  String appLockNotSet(String error) {
    return '設定できませんでした：$error';
  }

  @override
  String get appLockEnterCurrent => '現在のパスワードを入力';

  @override
  String get appLockChanged => 'パスワードを変更しました';

  @override
  String get appLockCurrentWrong => '現在のパスワードが違います。変更していません';

  @override
  String get lockFirstRunSetPin => 'パスワードを設定（4〜20 文字）';

  @override
  String get lockFirstRunPreparing => 'まだ準備中です。数秒後にもう一度どうぞ';

  @override
  String get lockFirstRunMismatch => '一致しません。設定し直してください';

  @override
  String get lockFirstRunOk => 'OK';

  @override
  String lockFirstRunQuickAsk(String method) {
    String _temp0 = intl.Intl.selectLogic(
      method,
      {
        'face': '今後は顔認証でロックを解除しますか？',
        'other': '今後は指紋認証でロックを解除しますか？',
      },
    );
    return '$_temp0';
  }

  @override
  String get lockFirstRunNo => '使わない';

  @override
  String lockFirstRunWhose(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'このデバイスは誰のものですか？',
        'other': 'このパソコンは誰のものですか？',
      },
    );
    return '$_temp0';
  }

  @override
  String get lockFirstRunLater => 'あとで';

  @override
  String get lockScreenHubStuck => 'rApp のバックグラウンドに接続できません。終了してもう一度開いてください';

  @override
  String get lockScreenUnlockReason => 'rApp のロックを解除';

  @override
  String get lockScreenWiping => '消去中…';

  @override
  String get lockScreenWipeData => 'このデバイスのデータを消去';

  @override
  String get lockScreenQuit => '終了';

  @override
  String get lockScreenBroken => 'ロックの記録を読み込めません';

  @override
  String lockScreenWaitMinutes(int minutes) {
    return '間違いが多すぎます。$minutes 分以内にもう一度試せます';
  }

  @override
  String get lockScreenForgot => 'パスワードを忘れた';

  @override
  String get wipeForgotBody => 'このデバイスの rApp のデータを削除します：追加したデバイス、アクセスキー、保存したパスワード、送受信したファイル。ほかのファイルはそのままです。すでにコピーされたものは削除できません。漏えいが心配なら、接続先のパスワードを変更してください。';

  @override
  String get wipeNoReason => '理由は記録されていません';

  @override
  String wipeLastLeft(String items) {
    return '前回の消去は完了しませんでした：$items';
  }

  @override
  String get wipeJoin => '、';

  @override
  String get wipeNoCli => 'rapp コマンドが見つからないため消去できません';

  @override
  String get wipeYes => '消去';

  @override
  String get keypadDelete => '1 文字削除';

  @override
  String get keypadDone => '決定';

  @override
  String idleNotice(int secs) {
    return '$secs 秒後にロックします。操作するとロックしません';
  }

  @override
  String get licensesTitle => 'オープンソースライセンス';

  @override
  String get licensesThanks => 'rApp は以下のオープンソースプロジェクトを使っています。作者の皆さんに感謝します。';

  @override
  String licensesLine(String use, String license) {
    return '$use。$license ライセンス';
  }

  @override
  String get licensesFullTexts => 'ライセンス全文';

  @override
  String get licensesNameSherpaOnnx => 'sherpa-onnx（k2-fsa）';

  @override
  String get licensesNameOnnxRuntime => 'ONNX Runtime（Microsoft）';

  @override
  String get licensesNameOrt => 'ort（pyke）';

  @override
  String get licensesNameRimeIce => '雾凇拼音（rime-ice）';

  @override
  String get licensesNameMarkdown => 'markdown（Dart）';

  @override
  String get licensesNameConpty => 'ConPTY（Microsoft）';

  @override
  String get licensesNameWebview2 => 'WebView2 SDK（Microsoft）';

  @override
  String get licensesNameNet => 'Tokio、Quinn、rustls';

  @override
  String get licensesNameP2l => 'PSD2Live Web プレーヤー';

  @override
  String get licensesNerdLicense => 'MIT（アイコンはそれぞれのライセンス）';

  @override
  String get licensesUseXAsr => '中国語と英語のオフライン音声認識モデル。インストーラーには含まれず、「ダウンロード」をタップしたときに GitHub か ModelScope からダウンロードします';

  @override
  String get licensesUseSherpaOnnx => '変換済みの X-ASR モデルを配布。認識のデコード方法も参考にしています';

  @override
  String get licensesUseOnnxRuntime => 'このデバイスで音声モデルを実行';

  @override
  String get licensesUseOrt => 'ONNX Runtime の Rust バインディングとビルド済みライブラリ';

  @override
  String get licensesUseVoicekey => 'Android の録音・認識インターフェース（これを改変）';

  @override
  String get licensesUseLibrime => '内蔵入力方式のエンジン';

  @override
  String get licensesUseRimeIce => '内蔵入力方式の辞書とスキーマ';

  @override
  String get licensesUseMarkdown => '取得した Markdown 文書を解析';

  @override
  String get licensesUseGascity => 'ターミナルのプログラムの状態の検出とスキャン（これから移植）';

  @override
  String get licensesUseZellij => 'ターミナルのプログラムの状態レポートの解析（これから移植）';

  @override
  String get licensesUseConpty => 'Windows のテキストターミナルのランタイム';

  @override
  String get licensesUseWebview2 => 'Windows でプロジェクトのキャンバスを表示';

  @override
  String get licensesUseWebkitgtk => 'Linux でプロジェクトのキャンバスを表示（システムにインストール済みのもの）';

  @override
  String get licensesUseJetbrainsMono => 'ターミナルと等幅テキストのフォント';

  @override
  String get licensesUseNerdFonts => 'ターミナルのアイコンと Powerline 記号';

  @override
  String get licensesUseNet => 'ネットワーク接続';

  @override
  String get licensesUseRoundtable => 'iPhone・iPad の「円卓の騎士」ページ';

  @override
  String get licensesUseP2l => '「円卓の騎士」のキャラクターを動かします';

  @override
  String get licensesUseFlutter => 'ユーザーインターフェース';

  @override
  String firewallAllowTitle(String port) {
    return 'UDP $port へのアクセスを許可';
  }

  @override
  String get firewallUfwHelp => 'UFW の場合は、このデバイスのターミナルで次のコマンドを実行し、指定したデバイスだけを許可します。ほかのファイアウォールの場合は、対応する UDP の受信ルールを追加してください。';

  @override
  String get firewallPeerLabel => '許可するデバイスの IP';

  @override
  String get firewallPeerEmpty => '相手のデバイスの IPv4 または IPv6 アドレスを入力するとコマンドが表示されます。';

  @override
  String get firewallAfter => 'ルールを変更したら、相手にもう一度接続してもらってください。古いブロック記録はしばらく残ります。ブロック記録がなくても、通信できるとは限りません。';

  @override
  String get firewallCopyCommand => 'コマンドをコピー';

  @override
  String get firewallCopied => '許可コマンドをコピーしました';

  @override
  String firewallBlocked(String peers, String port) {
    return '直近 10 分間に、UFW が $peers からの UDP $port への要求をブロックしました。これらのデバイスを許可してから、もう一度接続してください。';
  }

  @override
  String get firewallPeerJoin => '、';

  @override
  String firewallUfwOn(String port) {
    return 'UFW が有効です。ほかのデバイスからこのデバイスの UDP $port にアクセスできるか確認してください。サービスが動いていても、ポートが開いているとは限りません。';
  }

  @override
  String firewallLan(String port) {
    return 'LAN での直接接続は UDP $port を使います。ほかのデバイスからの接続がタイムアウトする場合は、このデバイスのファイアウォールがこのポートを許可しているか確認してください。';
  }

  @override
  String get firewallNoRecord => '最近の UFW のブロック記録はありません。ポートが開いているとは限りません。';

  @override
  String get firewallUnchecked => 'ブロック記録はまだ確認していません。許可するとシステムログを確認できます。';

  @override
  String get firewallChecking => '確認中…';

  @override
  String get firewallCheck => 'ブロック記録を確認（要許可）';

  @override
  String get firewallHowTo => '許可する方法';

  @override
  String get firewallCheckNote => '確認は最近の UFW のログを読むだけです。管理者の認証を求められることがあります。ファイアウォールのルールは変更しません。';

  @override
  String get linuxUpdateNoCheck => '今はアップデートを確認できません。リリースページを開けます';

  @override
  String get linuxUpdateNoBrowser => 'ブラウザーを開けません';

  @override
  String linuxUpdateCurrent(String version) {
    return '現在 $version · Omarchy / Linux';
  }

  @override
  String get linuxUpdateChecking => '確認中';

  @override
  String linuxUpdateNoAsset(String version) {
    return '$version の Linux パッケージはまだありません';
  }

  @override
  String linuxUpdateOlder(String version) {
    return 'リリース済みの Linux 版 $version は現在のバージョンより古いため、ダウングレードは不要です';
  }

  @override
  String linuxUpdateLatest(String version) {
    return 'Linux の最新リリース $version です';
  }

  @override
  String linuxUpdateBehind(String version, String newest) {
    return 'Linux 版は $version までです。最新の $newest にはまだ Linux 版がありません';
  }

  @override
  String linuxUpdateNewer(String version) {
    return 'Linux の最新リリース $version · パッケージはシステムのパッケージマネージャーでインストールします';
  }

  @override
  String get linuxUpdatePage => 'リリースページ';

  @override
  String get linuxUpdatePackage => 'Linux パッケージをダウンロード';

  @override
  String get linuxUpdatePortable => 'Linux ポータブル版をダウンロード';

  @override
  String get updateTitle => 'アップデート';

  @override
  String get updateCheck => 'アップデートを確認';

  @override
  String get updateApply => '今すぐアップデート';

  @override
  String get updateApplyAnyway => 'それでもインストール';

  @override
  String get updateDismiss => 'このバージョンはスキップ';

  @override
  String get updateOpenPage => 'インストーラーを開く';

  @override
  String get updateReinstall => 'インストーラーをダウンロード';

  @override
  String get updateAuto => '自動アップデート';

  @override
  String get updateRollback => '前のバージョンに戻す';

  @override
  String get androidUpdateUpdate => 'アップデート';

  @override
  String get androidUpdateOpenSettings => '設定を開く';

  @override
  String get androidUpdateInstall => 'インストール';

  @override
  String get androidUpdateRetry => '再試行';

  @override
  String get shareTitle => '共有リンク';

  @override
  String get shareBadBase => 'https:// で始まるアドレスを入力してください';

  @override
  String get shareNoKey => 'キーを入力してください';

  @override
  String shareNotSaved(String error) {
    return '保存できませんでした：$error';
  }

  @override
  String get shareBase => 'サービスのアドレス';

  @override
  String get shareKey => 'キー';

  @override
  String get shareExpiry => '既定の有効期限';

  @override
  String get shareSave => '保存';

  @override
  String get rimeFolderHintAndroid => 'Rime フォルダーを Android/data/com.rapphub.rapp/files/Rime に入れると選べます';

  @override
  String get rimeFolderHintIos => 'Rime フォルダーを「ファイル」→ rApp → Rime に入れると選べます';

  @override
  String get rimeDeploying => 'デプロイ中…';

  @override
  String get rimeReady => '準備完了';

  @override
  String rimeError(String message) {
    return 'エラー：$message';
  }

  @override
  String get rimeBundled => '内蔵の雾凇';

  @override
  String get rimeMine => '自分のフォルダー';

  @override
  String get rimeRedeploy => '再デプロイ';

  @override
  String get pushPage => '通知';

  @override
  String get pushSwitchIos => 'プッシュ通知';

  @override
  String get pushSwitchAndroid => 'バックグラウンド通知';

  @override
  String get pushNoteIos => '対応が必要なことがあると、rApp を閉じていても「1 件の対応待ちがあります」と通知します。送るのは件数だけで、コマンド、セッション名、コンピュータ名は送りません。';

  @override
  String get pushNoteAndroid => '対応が必要なことがあると、rApp がバックグラウンドでも「1 件の対応待ちがあります」と通知します。そのため rApp は動き続け、電池を多く使います。';

  @override
  String get pushWorking => 'オンにしています…';

  @override
  String get pushDenied => 'rApp の通知がオフです。設定でオンにしてください。';

  @override
  String get pushNoEntitlement => 'このバージョンはまだプッシュ通知を受け取れません。';

  @override
  String get pushNotSetUp => 'プッシュ通知のサービスはまだ準備中です。';

  @override
  String get pushFailed => 'オンにできませんでした。あとでもう一度試してください。';

  @override
  String get pushQuiet => 'おやすみ時間';

  @override
  String pushQuietNote(String from, String to) {
    return '$from〜$to は通知しません。';
  }

  @override
  String get pushQuietFrom => '開始';

  @override
  String get pushQuietTo => '終了';

  @override
  String get pushVendor => 'バックグラウンド実行を許可';

  @override
  String get pushVendorNote => 'バックグラウンドのアプリを止める機種があります。rApp の自動起動とバックグラウンド実行を許可し、電池の制限をなしにしてください。';

  @override
  String get pushVendorNone => '設定を開けませんでした。設定のアプリ一覧から rApp を探してください。';

  @override
  String get pushTitle => 'rApp';

  @override
  String pushNeeds(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 件の対応待ちがあります',
    );
    return '$_temp0';
  }

  @override
  String pushWatching(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'rApp が $n 台のコンピュータを見ています',
      zero: 'rApp が対応待ちを見ています',
    );
    return '$_temp0';
  }

  @override
  String get pushChannelNeeds => '対応待ち';

  @override
  String get pushChannelWatch => 'バックグラウンド通知';

  @override
  String get pushChannelSec => 'セキュリティ点検';

  @override
  String get trustApproveHeading => '承認の許可';

  @override
  String get trustApproveNote => 'AI ツールのこれらの種類のリクエストは、確認なしで許可されます。危険なコマンドは毎回確認します。';

  @override
  String trustApproveSession(String term) {
    return 'このセッション · $term';
  }

  @override
  String trustApproveProject(String project) {
    return 'このプロジェクト · $project';
  }

  @override
  String get trustDecisionAllowedSession => 'セッション中は許可';

  @override
  String get trustDecisionAllowedProject => 'プロジェクトで許可';

  @override
  String get trustDecisionAllowedByRule => '承認の許可で自動許可';

  @override
  String get trustWhoRule => '承認の許可';

  @override
  String get secTitle => 'セキュリティ点検';

  @override
  String get secScheduled => '定期点検';

  @override
  String get secPhoneNote => '定期点検はパソコンでオンにします';

  @override
  String get secCheckNow => '今すぐ点検';

  @override
  String get secChecking => '点検中…';

  @override
  String secWhoChecks(String name) {
    return '今は $name が点検しています';
  }

  @override
  String get secNobody => 'どの機器も点検していません';

  @override
  String secBoth(String names) {
    return '$names がどれも点検しています。1 台をオフにしてください';
  }

  @override
  String get secAnd => ' と ';

  @override
  String secTakeAsk(String name) {
    return '今は $name が点検しています。この機器に切り替えますか？';
  }

  @override
  String get secTake => 'ここに切り替える';

  @override
  String secNotHere(String name) {
    return 'この機器は点検していません。$name で点検してください';
  }

  @override
  String get secNotHereNobody => 'どの機器も点検していません。パソコンで「定期点検」をオンにしてください';

  @override
  String get secBusy => 'すでに点検中です。少し待ってから試してください';

  @override
  String secFailed(String why) {
    return 'できませんでした：$why';
  }

  @override
  String secCantRead(String why) {
    return '読めませんでした：$why';
  }

  @override
  String get secLoading => '読み込み中…';

  @override
  String secDaily(int high, int medium, int low) {
    return 'セキュリティ点検：昨日 高 $high 件、中 $medium 件、低 $low 件';
  }

  @override
  String secDailyLearning(int high, int medium, int low) {
    return 'セキュリティ点検：昨日 高 $high 件、中 $medium 件、低 $low 件。まだ機器のふだんを覚えているところです';
  }

  @override
  String get secCoverage => '確認しきれなかったところ';

  @override
  String get secNone => '見つかったものはありません';

  @override
  String get secHistory => '履歴';

  @override
  String get secMarkedNormal => '正常と伝えたもの';

  @override
  String secUntil(String date) {
    return '$date まで';
  }

  @override
  String get secForGood => 'ずっと';

  @override
  String get secLevelHigh => '高';

  @override
  String get secLevelMedium => '中';

  @override
  String get secLevelLow => '低';

  @override
  String secHeading(String level) {
    return 'セキュリティ点検 · $level';
  }

  @override
  String secLine(String label, String value) {
    return '$label：$value';
  }

  @override
  String get secWho => 'だれ';

  @override
  String get secFrom => 'どこから';

  @override
  String get secTarget => '接続先';

  @override
  String get secCount => '回数';

  @override
  String get secEffect => '影響';

  @override
  String get secFix => '対処';

  @override
  String get secNote => 'メモ';

  @override
  String get secMine => '自分の機器';

  @override
  String get secNotMine => '知らない機器';

  @override
  String get secSeenBefore => '以前にも';

  @override
  String get secNeverSeen => '初めて';

  @override
  String secTargetId(String id) {
    return 'ID $id';
  }

  @override
  String secCountSpan(String span, int n) {
    return '$span、$n 回';
  }

  @override
  String secLocks(int waves, int max) {
    return '$waves 回ロック、最長 $max 秒';
  }

  @override
  String secLocksIp(int waves, int max) {
    return '同じグローバル IP が $waves 回ロック、最長 $max 秒';
  }

  @override
  String get secLocked => 'ロックされた接続がありました';

  @override
  String secHit(String names) {
    return '$names はその間つながりませんでした';
  }

  @override
  String get secListSep => '、';

  @override
  String secQuietUntil(String date) {
    return '$date まで知らせません。記録は続けます';
  }

  @override
  String get secActOk => '正常';

  @override
  String get secActQuiet => '30 日間知らせない';

  @override
  String get secActMine => '自分で追加した';

  @override
  String get secActRevoke => '失効させる';

  @override
  String get secActLater => 'あとで';

  @override
  String get secRevokeBody => 'この機器は中継側で失効させる必要があります。次のコマンドを中継の管理者に渡してください：';

  @override
  String get secRevokeOnComputer => 'パソコンの rApp でも失効できます：この項目を開いて「失効させる」を押してください';

  @override
  String secRevokeAsk(String name) {
    return '$name を失効させますか？';
  }

  @override
  String get secRevokeAskBody => '失効させると、もう一度追加しないとつながりません。中継はすぐに切断します。';

  @override
  String get secRevokeYes => '失効させる';

  @override
  String secRevokeDone(String name) {
    return '$name を失効させました。もう一度追加しないとつながりません';
  }

  @override
  String secRevokeAlready(String name) {
    return '$name はもう失効しています';
  }

  @override
  String get secStateNew => '新規';

  @override
  String get secStateSeen => '確認済み';

  @override
  String get secStateNormal => '正常';

  @override
  String get secStateDone => '対処済み';

  @override
  String get devicesIdGone => 'この ID はもうありません';

  @override
  String get devicesIdGoneRemove => '削除';

  @override
  String get devicesIdGoneReadd => 'もう一度追加';

  @override
  String secParen(String text, String note) {
    return '$text（$note）';
  }

  @override
  String secAlso(String a, String b) {
    return '$a、$b';
  }

  @override
  String get secHand => 'Host に任せる';

  @override
  String get secHandSent => 'Host に渡しました';

  @override
  String get secNoHost => 'このパソコンには Host がいません。Host がいるパソコンに切り替えてください';

  @override
  String secCrewOn(String name) {
    return 'セキュリティ点検の子分：$name が当番です';
  }

  @override
  String secCrewMissed(String name) {
    return 'セキュリティ点検の子分：$name が当番です。最近 2 回、返事がありません';
  }

  @override
  String pushSec(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'セキュリティ点検：見てほしいものが $n 件あります',
    );
    return '$_temp0';
  }
}
