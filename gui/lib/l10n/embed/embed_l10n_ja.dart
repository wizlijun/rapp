// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'embed_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class EmbedL10nJa extends EmbedL10n {
  EmbedL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get trafficLabelWeakBoth => 'ネットワークが弱い';

  @override
  String get trafficLabelWeakHere => 'このデバイスの回線が弱い';

  @override
  String get trafficLabelWeakPeer => '相手側の回線が弱い';

  @override
  String trafficLabelSaving(int level) {
    return 'データ節約·$level';
  }

  @override
  String trafficLabelRate(String rate) {
    return '通信量 $rate';
  }

  @override
  String get trafficLabelRoundTripUnknown => '往復 不明';

  @override
  String trafficLabelRoundTrip(int whole) {
    return '往復 ${whole}ms';
  }

  @override
  String trafficLabelRoundTripSplit(int whole, int local, int peer) {
    return '往復 ${whole}ms（このデバイス $local · 相手側 約 $peer）';
  }

  @override
  String trafficLabelOpenMenu(String row) {
    return '$row、通信量の最適化メニューを開く';
  }

  @override
  String get quickToggleHide => 'クイックバーを折りたたむ';

  @override
  String get quickToggleShow => 'クイックバーを表示';

  @override
  String get directKeysHint => 'キーボードの入力をそのまま接続先に送ります';

  @override
  String get sessionCopyTooBig => 'この項目は 256 MB を超えています';

  @override
  String get sessionCopyNotAFile => 'ファイルが見つからないか、フォルダーです';

  @override
  String get sessionCopyUnsupported => 'この項目には対応していません';

  @override
  String attachStripRemove(String name) {
    return '$name を外す';
  }

  @override
  String get composerFloatGripTip => 'ドラッグで移動。ダブルクリックで下の中央に戻します';

  @override
  String get composerFloatMove => '入力パネルを移動';

  @override
  String get picturePopupCloseTip => 'このポップアップを閉じる（接続先に Esc を送ります）';

  @override
  String get picturePopupClose => 'ポップアップを閉じる';

  @override
  String get picturePopupHideLike => 'この種類のウィンドウを隠す';

  @override
  String get picturePopupHidden => 'この種類のポップアップを隠しました。「アプリ別の設定」で変更できます';

  @override
  String get sessionPortNoRunner => 'セッションに接続していません';

  @override
  String get streamMenuReconnect => '再接続';

  @override
  String get streamMenuRemoteIme => '接続先の入力方式';

  @override
  String get streamMenuRemoteLabel => 'リモートメニュー（接続先アプリのメニュー）';

  @override
  String get streamMenuLocalLabel => 'このデバイスのメニュー（セッション、クリップボード、入力方式）';

  @override
  String get streamMenuRemoteTip => 'リモートメニュー：接続先アプリ自身のメニュー';

  @override
  String get streamMenuLocalTip => 'このデバイスのメニュー：セッション、クリップボード、入力方式';

  @override
  String get streamMenuDuoGrayShort => '2色・グレー';

  @override
  String get streamMenuSavingData => '（回線が弱いため、一時的にデータを節約中）';

  @override
  String streamMenuSavingDown(String what) {
    return '（回線が弱いため、一時的に $what に下げています）';
  }

  @override
  String streamMenuPath(String path) {
    return '経路 $path';
  }

  @override
  String get streamMenuThisDevice => 'このデバイス';

  @override
  String get streamMenuFollowWindow => '自分のウィンドウに合わせる';

  @override
  String get streamMenuCantWhileDown => '切断中は変更できません';

  @override
  String get streamMenuRemote => 'リモートメニュー';

  @override
  String get streamMenuRemoteDown => '切断中のため、リモートメニューは使えません';

  @override
  String get streamMenuRemoteNone => '接続先のアプリにはまだメニューがありません';

  @override
  String streamMenuAppMenu(String app) {
    return '$app のメニュー';
  }

  @override
  String get streamMenuLayout => 'レイアウト';

  @override
  String get streamMenuPlaceInCell => 'セルに入れる';

  @override
  String get streamMenuBackToLayout => 'レイアウトに戻る';

  @override
  String get streamMenuSession => 'セッション';

  @override
  String get streamMenuAutoRoute => '経路の自動選択に戻す';

  @override
  String get streamMenuViaRelay => '中継サーバー経由にする';

  @override
  String get streamMenuDisconnect => '切断';

  @override
  String get streamMenuAttach => 'メインウィンドウに戻す';

  @override
  String get streamMenuDetach => '別のウィンドウに分ける';

  @override
  String get streamMenuTopLeft => '左上に移動';

  @override
  String get streamMenuLoginWindow => 'ログイン画面';

  @override
  String streamMenuLoginConfirm(String owner) {
    return 'Mac の画面がログイン画面に戻ります。$owner はログアウトせず、アプリは動き続けます。';
  }

  @override
  String get streamMenuLoginGo => '移動';

  @override
  String get streamMenuEndSession => 'セッションを終了';

  @override
  String get streamMenuEndTerm => 'ターミナルを終了';

  @override
  String get streamMenuClipboard => 'リモートのクリップボード';

  @override
  String get streamMenuEmpty => '（空）';

  @override
  String get streamMenuAllClips => 'クリップボードをすべて表示';

  @override
  String get streamMenuUseRemoteIme => '接続先の入力方式を使う（キーをそのまま送る）';

  @override
  String streamMenuInputNow(String name) {
    return '現在：$name';
  }

  @override
  String streamMenuInputEnglish(String name) {
    return '英語（$name）';
  }

  @override
  String get streamMenuToEnglish => '英語に切り替え';

  @override
  String streamMenuBackTo(String name) {
    return '$name に戻す';
  }

  @override
  String get streamMenuRemember => 'このアプリの既定にする';

  @override
  String get streamMenuInputArea => '入力エリア';

  @override
  String get streamMenuRemarkInput => '入力エリアを指定し直す（続けて画面をタップ）';

  @override
  String get streamMenuMarkInput => '入力エリアを指定（続けて画面をタップ）';

  @override
  String get streamMenuClearInput => '入力エリアの指定を解除';

  @override
  String get streamMenuRulesSwitched => '状態ルールが別のバリエーションに自動で切り替わりました';

  @override
  String get streamMenuRulesStale => '状態ルールが古いかもしれません';

  @override
  String get streamMenuAppProfile => 'アプリ別の設定…';

  @override
  String get streamMenuPresets => 'プリセット';

  @override
  String get streamMenuPresetLeast => '最小データ（2色・グレー + 自動調整 + 1 fps）';

  @override
  String get streamMenuPresetSmart => 'スマート（回線とフォーカスで自動調整）';

  @override
  String get streamMenuPresetSharpest => '最高画質（フルカラー + オリジナル + 15 fps）';

  @override
  String get streamMenuMode => '色数';

  @override
  String get streamMenuModeDuoGray => '2色・グレー（テキスト向け）';

  @override
  String get streamMenuModeDuoColor => '2色・カラー';

  @override
  String get streamMenuModeColor => 'フルカラー（画像向け）';

  @override
  String get streamMenuDensity => '密度';

  @override
  String get streamMenuDensitySaver => 'データ節約 1x';

  @override
  String get streamMenuDensityAdaptive => '自動調整';

  @override
  String get streamMenuDensityOriginal => 'オリジナル';

  @override
  String get streamMenuFrameRate => 'フレームレート';

  @override
  String get streamMenuFps30 => '30 fps（動画向け）';

  @override
  String get streamMenuInsert => '挿入';

  @override
  String streamMenuItemNote(String label, String note) {
    return '$label、$note';
  }

  @override
  String workerSessionPortDisconnected(String reason) {
    return '切断されました：$reason';
  }

  @override
  String get workerSessionPortCopyDisconnected => '接続先との接続が切れたため、コピーできません';

  @override
  String get workerSessionPortSessionEnded => 'セッションは終了しました';

  @override
  String get workerSessionPortConnectionLost => '接続が切れました';

  @override
  String get workerSessionPortAttachReopened => '追加できませんでした：接続し直したので、もう一度追加してください';

  @override
  String workerSessionPortAttachFailed(String error) {
    return '追加できませんでした：$error';
  }

  @override
  String workerSessionPortTakeFailed(String reason) {
    return '取得できませんでした：$reason';
  }

  @override
  String get workerSessionPortClipTooOld => '古すぎるため、接続先にもう残っていません';

  @override
  String workerSessionPortDownloading(String name, String percent) {
    return '$name をダウンロード中 $percent%';
  }

  @override
  String workerSessionPortUploading(String name, String percent) {
    return '$name をアップロード中 $percent%';
  }

  @override
  String workerSessionPortTransferFailed(String error) {
    return '転送できませんでした：$error';
  }

  @override
  String workerSessionPortDecodeFailed(String error) {
    return '画面をデコードできませんでした：$error';
  }

  @override
  String get workerSessionPortBadInput => '入力内容が無効です';

  @override
  String get workerSessionPortAttachmentRemoved => '添付ファイルは削除されました';

  @override
  String get workerSessionPortHostGoneNotSent => '接続先との接続が切れました。送信していません';

  @override
  String get workerSessionPortReconnectToSend => '再接続してから送信してください';

  @override
  String get workerSessionPortNotSent => '接続先との接続が切れました。送信していません';

  @override
  String get workerSessionPortNoConfirm => '接続先から確認が届きません。接続先の内容を確かめてから再試行してください';

  @override
  String workerSessionPortSendFailed(String error) {
    return '送信できませんでした：$error';
  }

  @override
  String get workerSessionPortImageName => '画像';

  @override
  String get workerSessionPortDataName => 'データ';

  @override
  String get workerSessionPortFolderOrGone => 'フォルダーには対応していないか、ファイルがもうありません';

  @override
  String workerSessionPortPastedTextChip(String n, int lines) {
    String _temp0 = intl.Intl.pluralLogic(
      lines,
      locale: localeName,
      other: '$lines 行',
    );
    return '[貼り付けたテキスト #$n +$_temp0]';
  }

  @override
  String workerSessionPortFileChip(String name) {
    return '[ファイル $name]';
  }

  @override
  String workerSessionPortImageChip(String n) {
    return '[画像 #$n]';
  }

  @override
  String workerSessionPortDataChip(String n, String uti) {
    return '[データ #$n $uti]';
  }

  @override
  String get workerSessionPortRemoteDisconnected => '接続先との接続が切れました';

  @override
  String get workerSessionPortNoAnswer => '接続先から応答がありません';

  @override
  String workerSessionPortConnectFailed(String error) {
    return '接続できませんでした：$error';
  }

  @override
  String get workerSessionPortSendUnconfirmed => '確認が届く前に接続先との接続が切れました。接続先の内容を確かめてから再試行してください';

  @override
  String workerSessionPortClipImage(String width, String height, String bytes) {
    return '画像 $width×$height · $bytes B';
  }

  @override
  String workerSessionPortClipFiles(int count, String name) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 個のファイル',
    );
    return '$_temp0 · $name';
  }

  @override
  String workerSessionPortClipData(String uti, String bytes) {
    return 'データ $uti · $bytes B';
  }

  @override
  String get workerSessionPortClipUnsupported => '対応していない内容';

  @override
  String get clipSyncPasteSecret => 'このデバイスでコピーしたのはパスワードなので、接続先には貼り付けていません';

  @override
  String get clipSyncPasteTooLong => 'このデバイスでコピーしたテキストが 1 MB を超えているため、接続先には貼り付けていません';

  @override
  String get clipSyncPasteNotText => 'このデバイスでコピーしたのはテキストではありません。今は接続先にテキストしか貼り付けられません';

  @override
  String get clipSyncCopyTooLong => '接続先でコピーしたテキストが 1 MB を超えているため、このデバイスには取り込んでいません';

  @override
  String clipSyncPasteFailed(String reason) {
    return '貼り付けできませんでした：$reason';
  }

  @override
  String get clipSyncTargetNotFrontmost => '接続先の対象ウィンドウが最前面にありません';

  @override
  String get clipSyncScreenLocked => '接続先の画面がロックされています。接続先でロックを解除してください';

  @override
  String get clipSyncNotUploaded => '接続先がこの項目をまだ受け取りきっていません';

  @override
  String get clipSyncNotSupported => '接続先は貼り付けに対応していません';

  @override
  String get linuxTransferCancelled => 'キャンセルしました';

  @override
  String get linuxTransferTooBig => 'この項目は 256 MB を超えています';

  @override
  String get linuxTransferUnsupported => 'この項目には対応していません';

  @override
  String get linuxTransferNoUploadStart => '接続先がアップロードを開始しませんでした';

  @override
  String get linuxTransferBadUploadOffset => 'アップロードの再開位置が無効です';

  @override
  String get linuxTransferFileChanged => 'ファイルが変わったため、アップロードを続けられません';

  @override
  String get linuxTransferNoUploadAck => '接続先からアップロード完了の確認がありません';

  @override
  String get linuxTransferNoDownloadStart => '接続先がダウンロードを開始しませんでした';

  @override
  String get linuxTransferRemoteKeepsChanging => '接続先のファイルが変わり続けています';

  @override
  String get linuxTransferRemoteChanged => '接続先のファイルが変わったため、ダウンロードし直します';

  @override
  String get linuxTransferBadDownloadData => 'ダウンロードしたデータが無効です';

  @override
  String get linuxTransferStringTooLong => '文字列が長すぎます';

  @override
  String get linuxTransferConnectionLost => '転送の接続が切れました';

  @override
  String get linuxTransferBadReply => '接続先からの転送の応答が無効です';

  @override
  String get linuxTransferBadErrorReply => '接続先からのエラー応答が無効です';

  @override
  String get linuxCandidatesNextPage => '次の候補';

  @override
  String get linuxCandidatesPreviousPage => '前の候補';

  @override
  String get phrasesDefaultContinue => '続けて';

  @override
  String get phrasesDefaultYourCall => 'おすすめで進めて';

  @override
  String get phrasesDefaultProgress => '進捗は？';

  @override
  String get phrasesDefaultFinishAll => '全部やって、確認はいらない';

  @override
  String get phrasesDefaultPlanFirst => 'まず計画を書いて、コードは変えないで';

  @override
  String get phrasesDefaultRunTests => 'テストを実行して';

  @override
  String get phrasesDefaultCommitPush => 'コミットしてプッシュして';

  @override
  String get stripCmdsNew => '新しい会話';

  @override
  String get stripCmdsMode => 'モード切替';

  @override
  String get stripCmdsModel => 'モデル変更';

  @override
  String get stripCmdsCompact => '圧縮';

  @override
  String get stripCmdsResume => '再開';

  @override
  String get stripCmdsUsage => '使用量';

  @override
  String get stripCmdsSearch => '履歴を検索';

  @override
  String get phraseSendOffline => '切断されました';

  @override
  String get phraseSendBusy => '前のメッセージを送信中です';

  @override
  String phraseSendMissing(String tool) {
    return '$tool にはこのコマンドがありません';
  }

  @override
  String get phraseStripNoTool => 'ここには対応している AI ツールがないので、コマンドを送れません';

  @override
  String get phraseStripCommands => 'コマンド';

  @override
  String get phraseStripPhrases => '定型文';

  @override
  String get phraseStripSettings => '設定…';

  @override
  String get phraseStripStar => 'スターを付ける';

  @override
  String get phraseStripUnstar => 'スターを外す';

  @override
  String get phraseStripPut => '入力欄に入れて編集';

  @override
  String get phraseStripEdit => '編集';

  @override
  String get phraseStripMoveFirst => '先頭に移動';

  @override
  String get phraseStripDelete => '削除';

  @override
  String phraseStripCommandSpoken(String label) {
    return 'コマンド：$label';
  }

  @override
  String get phraseStripCommandsMenu => 'コマンド▾';

  @override
  String get phraseStripPhrasesMenu => '定型文▾';

  @override
  String get keyBarKeysLeft => '左';

  @override
  String get keyBarKeysUp => '上';

  @override
  String get keyBarKeysDown => '下';

  @override
  String get keyBarKeysRight => '右';

  @override
  String get keyBarKeysReturn => 'リターン';

  @override
  String get keyBarKeysDelete => '削除';

  @override
  String get keyBarKeysPaste => 'ペースト';

  @override
  String get keyBarKeysMore => 'その他のキー';

  @override
  String get inlineBarLocalTag => 'このデバイス';

  @override
  String get inlineBarKeysHint => '⏎ 送信　⌃⏎ 展開　Esc 閉じる';

  @override
  String get inlineBarOfflineNote => '切断されました。文字は残っています。再接続したら ⏎ で送信';

  @override
  String get inlineBarImeDoubao => 'Doubao';

  @override
  String get inlineBarImeIflytek => 'iFlytek';

  @override
  String get inlineBarImeSogou => 'Sogou';

  @override
  String get inlineBarImeWechat => 'WeChat キーボード';

  @override
  String get inlineBarImeBaidu => 'Baidu';

  @override
  String get inlineBarImeSquirrel => 'Squirrel';

  @override
  String get inlineBarChoiceBar => 'その場の入力バー';

  @override
  String get inlineBarChoicePanel => '入力パネルを開く';

  @override
  String get inlineBarChoiceLive => '確定したらすぐ送信（LAN のみ）';

  @override
  String get composerModelAttachComing => '添付ファイルを準備中…';

  @override
  String get composerModelAttachNone => '添付ファイルを追加できませんでした';

  @override
  String composerModelNotSentWhy(String why) {
    return '$why。まだ送信していません';
  }

  @override
  String get composerModelWaitCutOff => '接続が切れたため、まだ送信していません。もう一度「送信」を押してください';

  @override
  String composerModelTooManyBlocks(String label) {
    return 'ブロックが多すぎて、$label を入れられませんでした';
  }

  @override
  String get composerModelNotSent => '送信できませんでした';

  @override
  String get composerModelRemoteCopiedNothing => '接続先で何もコピーされませんでした';

  @override
  String get composerPanelCutOff => '切断中か移動中のため、まだ送信していません';

  @override
  String composerPanelRemoteIme(String name) {
    return '接続先は入力方式 $name を使用中です。送信前に英字入力に切り替えます · タップで今すぐ切り替え';
  }

  @override
  String get composerPanelSending => '送信中…';

  @override
  String get composerPanelRetry => '再試行';

  @override
  String get composerPanelPutBack => '入力欄に戻す';

  @override
  String get composerPanelPutBackShort => '戻す';

  @override
  String composerPanelWriteTo(String to) {
    return '$to へ入力';
  }

  @override
  String composerPanelWriteToRecall(String to) {
    return '$to へ入力 · ↑ 前回の内容';
  }

  @override
  String get composerPanelSend => '送信';

  @override
  String get composerPanelRestore => 'ズームを戻す';

  @override
  String get composerPanelType => '入力';

  @override
  String get composerPanelHideKeyboard => 'キーボードを閉じる';

  @override
  String get composerPlusPhotos => '写真';

  @override
  String get composerPlusCamera => '写真を撮る';

  @override
  String get composerPlusFiles => 'ファイル';

  @override
  String get composerPlusTooOld => '相手の rApp が古すぎます';

  @override
  String get composerPlusAttach => '添付…';

  @override
  String get composerPlusOrPaste => '貼り付けでも OK';

  @override
  String get composerPlusReturnHide => 'Return を押して閉じる';

  @override
  String get composerPlusReturnHideNote => '貼り付けたら Return を押してから閉じる';

  @override
  String get composerPlusSize => 'サイズ';

  @override
  String get composerPlusQuick => 'クイックバー';

  @override
  String get composerPlusAutoHide => '入力したら自動で閉じる';

  @override
  String get composerPlusShowStrip => '定型文の列を表示';

  @override
  String get composerPlusEditPhrases => '定型文を編集…';

  @override
  String get composerPlusCopyRemote => '接続先でコピー';

  @override
  String get composerPlusHistory => '入力履歴';

  @override
  String get composerPlusMore => 'その他';

  @override
  String get voiceButtonNoResponse => 'この端末の音声認識が応答しません。キーボードの音声入力キーを使ってください';

  @override
  String get voiceButtonLinuxPreparing => '初回のため、端末内の音声モデルをダウンロードしています（約 142MB）。しばらくしてからもう一度お試しください';

  @override
  String get voiceButtonLinuxUnavailable => '端末内の音声入力を使えません。ネットワーク、マイク、libpulse を確認してからもう一度お試しください';

  @override
  String get voiceButtonLinuxLanguageHint => '音声はこのコンピュータ上で認識し、言語はシステムに従います。録音は保存もアップロードもしません';

  @override
  String get voiceButtonWindowsLanguageHint => '音声はこのコンピュータ上で認識します。WeChat のモデルのダウンロードが終わるまでは Windows の音声認識を使い、終わると自動で切り替えます';

  @override
  String get voiceButtonBlank => '聞き取れませんでした';

  @override
  String get voiceButtonNoMic => 'マイクを使えません。しばらくしてからもう一度お試しください';

  @override
  String get voiceButtonTooEarly => '「聞いています…」が出てから話してください';

  @override
  String get voiceButtonListening => '聞いています…';

  @override
  String get voiceButtonGettingReady => '準備中…';

  @override
  String get voiceButtonBlocked => '接続が切れているか移動中のため、まだ送信していません';

  @override
  String get voiceButtonBusy => '前の分を送信中のため、入力パネルに入れました';

  @override
  String get voiceButtonKept => '録音が止まりました。聞き取った言葉は入力パネルに入れました';

  @override
  String get voiceButtonOfflineMissed => 'オフラインのため、今の音声は記録できませんでした';

  @override
  String get voiceButtonWithAttachments => '入力パネルに入れました。添付と一緒に送信します';

  @override
  String get voiceButtonDenied => 'マイクと音声認識の許可が必要です';

  @override
  String get voiceButtonPreparing => '音声認識を準備中です。しばらくしてからもう一度お試しください';

  @override
  String get voiceButtonUnavailable => 'このシステム言語は音声認識にまだ対応していません。システム設定で別の言語に変えられます';

  @override
  String get voiceButtonLanguageHint => '認識言語はシステムに従います。変更するには：システム設定 → 一般 → 言語と地域';

  @override
  String get voiceButtonVoice => '音声';

  @override
  String get voiceButtonOpenSettings => '設定を開く';

  @override
  String get voiceDesktopHoldToTalk => '押して話す';

  @override
  String get voiceOverlayEdit => '編集';

  @override
  String get voiceOverlayReleaseSend => '離して送信';

  @override
  String get voiceOverlayReleaseCancel => '離してキャンセル';

  @override
  String get voiceOverlayReleaseEdit => '離して編集してから送信';

  @override
  String get voiceOverlayReleaseSendBelow => '離して送信。下へドラッグでキャンセルか編集';

  @override
  String get voiceInputMicAsked => 'マイクを許可してから、もう一度タップしてください';

  @override
  String get voiceInputMicDenied => 'マイクの許可が必要です。システム設定でオンにしてください';

  @override
  String get voiceInputMicUnavailable => '今はマイクを開けません。しばらくしてからもう一度お試しください';

  @override
  String get voiceTidyVocabularyHint => 'この言葉は正式な単語リストにあります。変えるには note.md を編集してください';

  @override
  String get voiceTidyCardRemembered => '覚えました';

  @override
  String get voiceTidyCardRememberAsk => 'この直し方を覚えますか？';

  @override
  String get voiceTidyCardIgnore => '無視';

  @override
  String get voiceTidyCardRemember => '覚える';

  @override
  String voiceTidyCardRememberKeep(String observed, String avoid) {
    return '覚えますか：「$observed」を「$avoid」に直さない';
  }

  @override
  String get voiceTidyCardSend => '送信';

  @override
  String get voiceTidyCardSendAsIs => 'そのまま送信';

  @override
  String get voiceTidyCardRestore => '元に戻す';

  @override
  String get voiceTidyCardTidying => 'AI が整えています…';

  @override
  String get voiceTidyCardTidied => '整えました';

  @override
  String get voiceTidyCardTidiedSending => '整えました。まもなく送信します';

  @override
  String get voiceTidyCardOriginal => '元の言葉 · ';

  @override
  String get tidyModeChat => '人向け';

  @override
  String get tidyModePrompt => 'プロンプト';

  @override
  String tidyDiffKeep(String word) {
    return '直さない：$word';
  }

  @override
  String voiceHotkeyRight(String key) {
    return '右 $key';
  }

  @override
  String voiceHotkeyLeft(String key) {
    return '左 $key';
  }

  @override
  String voiceHotkeyKeyCode(int code) {
    return 'キー $code';
  }

  @override
  String get voiceHotkeyOff => 'オフ';

  @override
  String voiceHotkeyLongPress(String name) {
    return '$name を長押し';
  }

  @override
  String voiceHotkeyHold(String combo) {
    return '$combo を押したまま';
  }

  @override
  String get endTermDialogTitle => 'ターミナルを終了しますか？';

  @override
  String get endTermDialogRunning => 'まだプログラムが動いています。終了するとそれも閉じます。';

  @override
  String endTermDialogRunningNamed(String program) {
    return 'まだ $program が動いています。終了するとそれも閉じます。';
  }

  @override
  String get endTermDialogEnd => '終了';

  @override
  String get termSessionPortOffline => '相手のデバイスにつながりません';

  @override
  String get termSessionPortOldService => 'このデバイスの rApp サービスが古すぎます。rApp を再起動してからもう一度お試しください';

  @override
  String get termSessionPortTermOver => 'そのターミナルはもう終了しています';

  @override
  String get folderPageOldVersion => '相手のデバイスの rApp が古すぎます';

  @override
  String get folderPageNotHanded => 'ターミナルにこのフォルダーが見当たらないため、開けません';

  @override
  String get folderPageNotListed => 'このフォルダーはもうリストにありません';

  @override
  String get folderPageGone => 'フォルダーはもうありません';

  @override
  String get folderPageDenied => 'この場所のフォルダーは見られません';

  @override
  String get folderPageCannotRead => 'このフォルダーは読み取れません';

  @override
  String get folderPageFailed => 'フォルダーの中身を表示できませんでした';

  @override
  String get folderPageNeverShown => 'このフォルダーは画面に出ていません';

  @override
  String get folderPageTryAgain => 'もう一度試す';

  @override
  String get folderPageEmpty => 'このフォルダーは空です';

  @override
  String folderPageMore(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'ほか $count 件は表示していません',
    );
    return '$_temp0';
  }

  @override
  String get folderPageBack => '戻る';

  @override
  String get leaseNotAllowed => '相手のデバイスは、このデバイスとのポート共有を許可していません';

  @override
  String leaseNotAllowedNamed(String device) {
    return '$device は、このデバイスとのポート共有を許可していません';
  }

  @override
  String get leaseNotForThis => 'このポートは共有されていますが、このデバイス向けではありません';

  @override
  String get leaseLimit => '相手のデバイスで共有できるポートの数が上限に達しています';

  @override
  String get leaseNoAnswer => '相手のデバイスから応答がありません';

  @override
  String get leaseFailed => 'ポートを借りられませんでした';

  @override
  String leaseSharedTemp(String port, String local) {
    return '一時的に共有しました: $port → $local';
  }

  @override
  String leaseShared(String port, String local) {
    return '共有しました: $port → $local';
  }

  @override
  String getProgressLeft(String far, String rate, String left) {
    return '$far · $rate/s · 残り $left';
  }

  @override
  String getProgressSeconds(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 秒',
    );
    return '$_temp0';
  }

  @override
  String getProgressMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 分',
    );
    return '$_temp0';
  }

  @override
  String getProgressHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 時間',
    );
    return '$_temp0';
  }

  @override
  String getProgressQueued(String name, int ahead) {
    String _temp0 = intl.Intl.pluralLogic(
      ahead,
      locale: localeName,
      other: '$name の圧縮待ち（前に $ahead 件）',
    );
    return '$_temp0';
  }

  @override
  String getProgressMaking(String name, int pct) {
    return '$name を圧縮中 $pct%';
  }

  @override
  String get attachStoreTooBig => '大きすぎます（最大 256 MB）';

  @override
  String get attachStoreDenied => 'この場所のファイルは送れません';

  @override
  String attachStoreNotAdded(String name) {
    return '追加できませんでした: $name';
  }

  @override
  String attachStoreGone(String name) {
    return 'ファイルがもうありません: $name';
  }

  @override
  String attachStoreFolder(String name) {
    return 'フォルダーは追加できません: $name';
  }

  @override
  String get attachStoreSep => '。';

  @override
  String get attachChannelNoCamera => 'rApp がカメラを使えません。システムの設定で許可してください';

  @override
  String attachChannelSomeFailed(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 件を追加できませんでした',
    );
    return '$_temp0';
  }

  @override
  String get termSessionPortTooLong => '長すぎます。ターミナルに一度に貼れるのは 1 MiB までです';

  @override
  String get termSessionPortNoAttach => 'ターミナルのセッションでは使えません';

  @override
  String get termSessionPortNoText => 'クリップボードに文字がありません。ターミナルのセッションには画像やファイルを貼れません';

  @override
  String get termSessionPortPasteFailed => '貼り付けられませんでした';

  @override
  String get termSessionPortLinkGone => '接続が切れました';

  @override
  String get termSessionPortNothingToPaste => 'クリップボードに貼れるものがありません';

  @override
  String get termSessionPortAttachFailed => '添付できませんでした';

  @override
  String get termSessionPortPickFailed => '追加できませんでした。もう一度お試しください';

  @override
  String get termSessionPortResetTooOld => 'このデバイスの rApp が古いため、ウィンドウをリセットできません。先にアップデートしてください';

  @override
  String get termSessionPortTabOver => 'そのタブはもう終了しています。貼り付けていません';

  @override
  String get termSessionPortCancelled => 'キャンセルしました';

  @override
  String get termSessionPortPutTooOld => '相手のデバイスの rApp が古いため、添付を受け取れません。先にアップデートしてください';

  @override
  String get termSessionPortNoSpace => '相手のデバイスの空き容量が足りません';

  @override
  String get termSessionPortBrokenOff => '転送が途中で切れました。再試行すると続きから送ります';

  @override
  String get termSessionPortNoAnswer => '相手のデバイスから応答がありません。添付は届いているかもしれません。再試行しても二重には送りません';

  @override
  String get termSessionPortPutFailed => '添付が届きませんでした';

  @override
  String termSessionPortTextBlock(int n, int lines) {
    String _temp0 = intl.Intl.pluralLogic(
      lines,
      locale: localeName,
      other: '$lines 行',
    );
    return '[貼り付けたテキスト #$n +$_temp0]';
  }

  @override
  String termSessionPortImageBlock(int n) {
    return '[画像 #$n]';
  }

  @override
  String termSessionPortSending(int index, int total, String name) {
    return '送信中 $index/$total $name';
  }

  @override
  String termWireExited(String command) {
    return '$command · 終了';
  }

  @override
  String termStageSelected(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 文字を選択中 · このデバイスにコピー',
    );
    return '$_temp0';
  }

  @override
  String get termStageKeptWhileDown => '接続が切れました。入力した文字は入力欄に入れておきます。つながったら送信してください';

  @override
  String get termStageAtEarliest => 'いちばん古い位置です · 最新に戻る';

  @override
  String get termStageNewOutput => '新しい出力があります · 最新に戻る';

  @override
  String get termStageHistory => '履歴を表示中 · 最新に戻る';

  @override
  String get termStageDrop => 'ドロップして添付';

  @override
  String get openFileNotHanded => 'ターミナルにこのパスが見当たらないため、取得できません';

  @override
  String get openFileNotListed => 'このファイルはもうリストにありません。少し待ってからもう一度タップしてください';

  @override
  String get openFileGone => 'ファイルはもうありません';

  @override
  String get openFileDenied => 'この場所のファイルは取得できません';

  @override
  String get openFileNoSpace => 'このデバイスの空き容量が足りません';

  @override
  String get openFileChanged => 'ファイルが書き換え中です。少し待ってからもう一度タップしてください';

  @override
  String get openFileBrokenOff => '転送が途中で切れました。もう一度タップすると続きから取得します';

  @override
  String get openFileFailed => '取得できませんでした';

  @override
  String get openFileRunnable => 'このファイルは実行できるため、接続先では開きませんでした';

  @override
  String get openFileNoApp => 'そのデバイスにはこれを開けるアプリがありません';

  @override
  String get openFileNotSupported => 'そのデバイスではファイルを開けません';

  @override
  String get openFileThereDenied => 'この場所のファイルは開けません';

  @override
  String get openFileThereFailed => 'そのデバイスのアプリで開けませんでした。もう一度お試しください';

  @override
  String get openFileThereNot => '接続先で開けませんでした';

  @override
  String openFileStale(String why, String when) {
    return '$why。$when';
  }

  @override
  String get openFileGotEarlier => 'これは以前に取得したものです';

  @override
  String openFileGotTapAgain(String name) {
    return '$name を取得しました。もう一度タップすると開きます';
  }

  @override
  String get openFileOpeningThereWait => 'そのデバイスで開いています…（ここをタップで待つのをやめる）';

  @override
  String get openFileOpeningThere => 'そのデバイスで開いています…';

  @override
  String openFileTapToCancel(String words) {
    return '$words（ここをタップで中止）';
  }

  @override
  String openFileGettingCancel(String name) {
    return '$name を取得中…（ここをタップで中止）';
  }

  @override
  String openFileGettingFarCancel(String far) {
    return '取得中 $far（ここをタップで中止）';
  }

  @override
  String openFileGetting(String name) {
    return '$name を取得中…';
  }

  @override
  String openFileBigTitle(String name, String size) {
    return '$name は $size あります';
  }

  @override
  String get openFileDownloadAnyway => 'それでもダウンロード';

  @override
  String get openFileOpenThere => '接続先で開く';
}
