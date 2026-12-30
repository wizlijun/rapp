// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_m_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class UiML10nJa extends UiML10n {
  UiML10nJa([String locale = 'ja']) : super(locale);

  @override
  String msKeptStop(String name, String device, int count) {
    return '「$name」@ $device：10 分間に $count 回切れたため、しばらく自動では開き直しません。原因を確かめてから「復元」を押してください';
  }

  @override
  String msModelTier(String title, String mark, String tier, String project, String least) {
    return '「$title」は $mark（$tierランク）を使っています。プロジェクト「$project」は$leastランク以上が必要です';
  }

  @override
  String msHostCronPending(String name, String when) {
    return 'ホストが定期コマンド「$name」（$when）を追加しました。内容を確認してから承認してください';
  }

  @override
  String msPairedNew(String name, String when) {
    return '「$name」がデバイスのパスワードでこのコンピュータに接続しました（$when）。追加した覚えがなければ、パスワードを変更してください';
  }

  @override
  String get msComponentsUnreadable => 'コンポーネントの設定を読めないため、既定の設定で動いています';

  @override
  String get msEnded => '終了';

  @override
  String get msDeviceOffline => 'デバイスがオフライン';

  @override
  String get msReconnect => '再接続';

  @override
  String get msNoTermPort => 'このデバイスではまだターミナルのセッションを表示できません';

  @override
  String msCovered(String name) {
    return 'A で「$name」のポップアップがクリックをふさいでいます';
  }

  @override
  String msCoveredDesktop(String name) {
    return 'A で「$name」のポップアップがクリックをふさいでいます。デスクトップのセッションを開いて対応してください';
  }

  @override
  String msOpenedOnA(String name) {
    return 'A で「$name」が開きました';
  }

  @override
  String get msDesktopLock => '接続先はロックされています。システムのパスワードを入力して解除してください';

  @override
  String get msChildLock => '接続先はロックされています。メインウインドウでシステムのパスワードを入力して解除してください';

  @override
  String get msUserModeLock => 'このコンピューターにはシステムサービスがないため、その場でロックを解除してください';

  @override
  String get msPreloginCard => 'ログインしていないため、デスクトップしか開けません';

  @override
  String get msElevatedBlocked => 'このウインドウは管理者として動いていて、このコンピューターにはシステムサービスがないため、リモートで操作できません';

  @override
  String get msSasBlocked => 'このコンピューターは今 Ctrl+Alt+Del を受け取れません';

  @override
  String get msOtherUserViewOnly => '別のユーザーがこのコンピューターの画面を使っているため、今は見るだけです';

  @override
  String get msOtherUserCard => '別のユーザーが画面を使用中のため、見るだけ';

  @override
  String get msScreenAdded => 'A に画面が 1 つ増えました。上のバーの画面メニューから切り替えてください';

  @override
  String msQuickNotSaved(String why) {
    return 'クイックバーの設定を保存できませんでした：$why';
  }

  @override
  String msOpenedWith(String device, String app) {
    return '$device で $app を使って開きました';
  }

  @override
  String msAppSays(String app, String what) {
    return '$app：$what';
  }

  @override
  String msAtSays(String title, String device, String what) {
    return '$title @ $device：$what';
  }

  @override
  String msAtSaysGuessed(String title, String device, String what) {
    return '$title @ $device：$what（推定）';
  }

  @override
  String get msTidiedSent => 'AI で整えて送信しました';

  @override
  String get msTidiedKept => 'AI が整えました。入力パネルにあります';

  @override
  String msSaidKept(String app) {
    return 'いま話した内容を $app の入力欄に入れました';
  }

  @override
  String get msSaidKeptEnded => 'セッションは終了しています。いま話した内容は、次に開いたときに入力欄に入っています';

  @override
  String get msHintSep => '。';

  @override
  String get msCenterUnreachable => 'センターサービスに接続できません。いまはこのデバイスのデータを使います';

  @override
  String msCenterBig(String size) {
    return 'センターサービスのデータが $size あり、多めです。「同期」で整理できます';
  }

  @override
  String msStateGap(String name) {
    return '$name の状態の一部が届きませんでした';
  }

  @override
  String get msDisconnected => '切断';

  @override
  String get msHostNoTerm => 'コンポーネントはオンですが、ターミナルが出てきません';

  @override
  String msHostNotUp(String name, String why) {
    return '$name を起動できませんでした：$why';
  }

  @override
  String get msCantReachDevice => 'このデバイスに接続できません';

  @override
  String get msComponentChanged => 'コンポーネントが変更されたばかりです。もう一度お試しください';

  @override
  String msHostStarting(String name) {
    return '$name を起動しています';
  }

  @override
  String msHostRestarting(String name) {
    return '$name を再起動しています';
  }

  @override
  String get msNoAnswerLong => '長く待っても返事がありません';

  @override
  String get msThisDevice => 'このデバイス';

  @override
  String msIgnoreNotSaved(String why) {
    return '無視したお知らせを保存できませんでした：$why';
  }

  @override
  String msTermHistoryNotChanged(String why) {
    return '「ターミナルの履歴を記録」を変更できませんでした：$why';
  }

  @override
  String get msTermSettingsDiskFull => '設定ファイルに書き込めません。ディスクがいっぱいでないか確認してください';

  @override
  String get msTermSettingsBroken => 'ターミナルの設定ファイル term.json が壊れています。直してからもう一度お試しください';

  @override
  String get msCronNoApproval => 'このタスクは承認不要です';

  @override
  String msCronApproveFailed(String error) {
    return '承認できませんでした：$error';
  }

  @override
  String get msCronNotConnected => '接続していません。つながってから承認してください';

  @override
  String get msUnknownError => '不明なエラー';

  @override
  String msCronStopFailed(String error) {
    return '止められませんでした：$error';
  }

  @override
  String msHostSuggest(String device, int count) {
    return '$device で $count 個のターミナルが作業中 · ホストに見張ってもらいますか？';
  }

  @override
  String get msFolded => '全体ビューで折りたたんでいるため、接続していません';

  @override
  String msDetachFailed(String error) {
    return '切り離せませんでした：$error';
  }

  @override
  String get msHubUnavailable => 'rapp-hub を使えません';

  @override
  String get msHubExited => 'rapp-hub が終了しました。rApp を再起動してください';

  @override
  String get msHubRestarting => 'rapp-hub が終了しました。自動で再起動しています…';

  @override
  String get msAnotherDevice => '別のデバイス';

  @override
  String msNeedRappRun(String by, String title, String what) {
    return '$by が $title で $what を実行しようとしています · 許可が必要です';
  }

  @override
  String msNeedSessionDropped(String app, String device, String why) {
    return '$app @ $device が切断されました：$why';
  }

  @override
  String msNeedDevicePassword(String device) {
    return '$device のパスワードが必要です';
  }

  @override
  String msNeedDeviceOffline(String device) {
    return '$device はオフライン';
  }

  @override
  String get msOnline => 'オンライン';

  @override
  String get msOffline => 'オフライン';

  @override
  String get msHubNotRunning => 'rapp-hub が動いていません';

  @override
  String msInUseOn(String device) {
    return '$device で使用中';
  }

  @override
  String msOpenOn(String devices) {
    return '$devices で開いています';
  }

  @override
  String get msListSep => '、';

  @override
  String msClearedEnded(int count) {
    return '終了したターミナルを $count 個片付けました';
  }

  @override
  String get msNewingTerm => '新しいターミナルを開いています…';

  @override
  String get msReopeningTerm => 'ターミナルを開き直しています…';

  @override
  String get msNoDirHome => '元のフォルダーが記録されていなかったため、ホームフォルダーで開きました';

  @override
  String get msSendLinkLost => '接続が切れたため、まだ送信していません';

  @override
  String get msNoticeCloseIt => '閉じる';

  @override
  String get msNoticeInDesktop => 'デスクトップのセッションで対応';

  @override
  String get msOpen => '開く';

  @override
  String get msNoticeDismiss => '通知を閉じる';

  @override
  String get msDesktop => 'デスクトップ';

  @override
  String msUnlockFailed(String why) {
    return 'ロックを解除できません：$why';
  }

  @override
  String msSessionDropped(String app, String why) {
    return '$app が切断されました：$why';
  }

  @override
  String msEndedApp(String app) {
    return '$app を終了しました';
  }

  @override
  String msEndingApp(String app) {
    return '$app を終了しています';
  }

  @override
  String get msHubNoPort => 'rapp-hub が表示用のポートを返しませんでした';

  @override
  String msOpenedAppOn(String app, String device) {
    return '$app @ $device を開きました';
  }

  @override
  String msPrefsNotSaved(String why) {
    return '設定を保存できませんでした：$why';
  }

  @override
  String get msNew => '新規';

  @override
  String get msRestore => '復元';

  @override
  String get msNoTermWindow => 'このデバイスで使えるターミナルのウインドウがありません';

  @override
  String get msRestoringTerm => 'ターミナルを復元しています…';

  @override
  String msRestored(int count) {
    return 'ターミナルを $count 個復元しました';
  }

  @override
  String get msLatestWhy => 'このフォルダーで最後の会話につなぎました。元の会話とは限りません';

  @override
  String msSomeLatestWhy(int count) {
    return 'うち $count 個は、このフォルダーで最後の会話につなぎました。元の会話とは限りません';
  }

  @override
  String get msTooOldPark => 'このデバイスの rApp が古いため、ターミナルを折りたためません';

  @override
  String msParked(String name) {
    return '$name を折りたたみました';
  }

  @override
  String get msResumingTerm => 'ターミナルを呼び戻しています…';

  @override
  String msResumed(String name) {
    return '$name を呼び戻しました';
  }

  @override
  String get msTermStillOpen => 'このターミナルはまだ開いています';

  @override
  String get msTooOldResume => 'このデバイスの rApp が古いため、ターミナルを呼び戻せません';

  @override
  String get msNoTermWindowInstall => 'このデバイスで使えるターミナルのウインドウがありません。ターミナルのアプリを入れてデスクトップにログインしてから、もう一度お試しください';

  @override
  String get msNewingTermWait => '新しいターミナルを開いています。少しお待ちください';

  @override
  String get msTerminalApp => 'ターミナル';

  @override
  String msDialogNamed(String text) {
    return 'システムのダイアログ「$text」';
  }

  @override
  String get msDialogAccessibility => 'アクセシビリティの許可ダイアログ';

  @override
  String get msDialogOpenCheck => '開く前のセキュリティ確認';

  @override
  String get msDialogPassword => 'パスワード入力のダイアログ';

  @override
  String get msDialogSystem => 'システムのダイアログ';

  @override
  String get msRetry => '再試行';

  @override
  String get msTryOtherTermApp => '別のターミナルのアプリで試す';

  @override
  String get msSeeDiag => '診断を見る';

  @override
  String msSwitchedTermApp(String app) {
    return '「$app」に切り替えてもう一度試します';
  }

  @override
  String get msOtherScreenTip => 'この画面になければ、別の画面を見てください';

  @override
  String get msSwitchedDesktopTip => 'デスクトップに切り替えました。この画面になければ、別の画面を見てください';

  @override
  String get msSwitchedDesktop => 'デスクトップに切り替えました';

  @override
  String msInsteadLocal(String app) {
    return '「$app」を操作できないため、今回は「ターミナル」で開きました。$app を使うには、「システム設定 › プライバシーとセキュリティ › オートメーション」で rApp の下の「$app」をオンにしてください';
  }

  @override
  String msInsteadRemote(String app) {
    return '「$app」を操作できないため、今回は「ターミナル」で開きました。$app を使うには、接続先の Mac の「システム設定 › プライバシーとセキュリティ › オートメーション」で rApp の下の「$app」をオンにしてください';
  }

  @override
  String msWaitedSecs(int secs) {
    return '（$secs 秒待ちました）';
  }

  @override
  String get msNewTermStuck => '新しいターミナルがまだ開きません。どこで止まっているかは分かりません';

  @override
  String msNewTermStuckSecs(int secs) {
    return '$secs 秒待っても新しいターミナルが開きません。どこで止まっているかは分かりません';
  }

  @override
  String get msThisMac => 'この Mac';

  @override
  String get msThatMac => '接続先の Mac';

  @override
  String msAutomationIn(String mac) {
    return '$mac の「システム設定 › プライバシーとセキュリティ › オートメーション」で';
  }

  @override
  String msDialogLocalAllow(String what) {
    return '画面に$whatが出て、新しいターミナルを止めています。「許可」を押してからもう一度お試しください';
  }

  @override
  String msDialogLocalHandle(String what) {
    return '画面に$whatが出て、新しいターミナルを止めています。対応してからもう一度お試しください';
  }

  @override
  String msDialogRemoteAllow(String what) {
    return '接続先の Mac に$whatが出て、新しいターミナルを止めています。その Mac のデスクトップで「許可」を押してから、新規で開いてください';
  }

  @override
  String msDialogRemoteHandle(String what) {
    return '接続先の Mac に$whatが出て、新しいターミナルを止めています。その Mac のデスクトップで対応してから、新規で開いてください';
  }

  @override
  String get msOffScreenLocal => 'この Mac の画面は今ほかのアカウントなので、システムの許可ダイアログを出せません。先にこのアカウントにログインしてから、新規で開いてください';

  @override
  String get msOffScreenRemote => '接続先の Mac の画面は今ほかのアカウントなので、システムの許可ダイアログを出せません。先にその Mac でこのアカウントにログインしてから、新規で開いてください';

  @override
  String msConsentRemote(String app, String two) {
    return '接続先の Mac に許可ダイアログ「“rApp”が“$app”を制御しようとしています」が出ています。その Mac で「許可」を押してください$two。押したら新規で開いてください';
  }

  @override
  String get msTwoPrompts => '（2 つ続けて出ることがあります）';

  @override
  String msNotAsked(String app, String mac, String settings) {
    return 'rApp にはまだ「$app」を操作する許可がなく、$mac の画面にも確認が出ていません。$settings rApp の下の「$app」をオンにしてください';
  }

  @override
  String msSlowApp(String app, String waited, String mac) {
    return '「$app」の応答が間に合わず、ウインドウが開きませんでした$waited。$mac が混んでいます。少し待ってからもう一度お試しください';
  }

  @override
  String msNoAnswerPerm(String app, String waited, String mac, String settings, String also) {
    return '「$app」が応答せず、ウインドウが開きませんでした$waited。$mac で rApp にそれを操作する許可がまだありません。$settings rApp の下の「$app」$alsoをオンにしてください';
  }

  @override
  String get msAlsoSystemEvents => 'と「System Events」';

  @override
  String msMayNotControl(String mac, String app, String settings) {
    return '$mac は rApp に「$app」の操作を許可していません。$settings rApp の下の「$app」をオンにしてください';
  }

  @override
  String get msTermNoStart => 'ターミナルのアプリは受け取りましたが、10 秒たっても新しいターミナルが起動しません';

  @override
  String get msLauncherNoAnswer => 'ターミナルを開くプログラムが 5 秒応答せず、ウインドウが開きませんでした';

  @override
  String get msTermNoWindow => 'ターミナルのアプリがウインドウを開きませんでした';

  @override
  String get msNoDesktopLocal => 'このデバイスはデスクトップにログインしていないため、ターミナルのウインドウを開けません。ログインしてから新規で開いてください';

  @override
  String get msNoDesktopRemote => '接続先のデバイスはデスクトップにログインしていないため、ターミナルのウインドウを開けません。ログインしてから新規で開いてください';

  @override
  String get msTermBusy => 'このデバイスのターミナルが応答しません。少し待ってからもう一度お試しください';

  @override
  String get msClearPartly => 'うまくいきませんでした。一部だけ片付いたかもしれません。もう一度お試しください';

  @override
  String msServiceUnreachableLocal(String waited) {
    return 'この Mac の rApp サービスに接続できず$waited、ターミナルを開けませんでした';
  }

  @override
  String msDeviceUnreachable(String waited) {
    return '接続先のデバイスに接続できず$waited、ターミナルを開けませんでした';
  }

  @override
  String msConsentLocal(String app, String two) {
    return 'macOS が許可ダイアログ「“rApp”が“$app”を制御しようとしています」を出しています。「許可」を押してください$two。押したらもう一度お試しください';
  }

  @override
  String msConsentLocalEither(String two) {
    return 'macOS が許可ダイアログ「“rApp”が“ターミナル”または“Ghostty”を制御しようとしています」を出しています。「許可」を押してください$two。押したらもう一度お試しください';
  }

  @override
  String get msTermWindowNotFound => 'このターミナルのウインドウが見つかりません';

  @override
  String get msNoTermControl => 'ターミナルのアプリを操作する許可がありません。「システム設定 › プライバシーとセキュリティ › オートメーション」で rApp の下の「ターミナル」か「Ghostty」をオンにしてください';

  @override
  String msBeside(String name) {
    return '「$name」の隣';
  }

  @override
  String get msTooOldEnd => 'このデバイスの rApp が古いため、ターミナルを終了できません';

  @override
  String msQuitRunning(String name, String doing) {
    return '$name はまだ動いています（$doing）。終了すると止まります。';
  }

  @override
  String msDoingSaid(String doing, String msg) {
    return '$doing：$msg';
  }

  @override
  String msQuitStream(String device, String name) {
    return '終了すると、ここでの表示を止めてこのカードを閉じるだけです。$device の $name は終了せず、保存していない内容もそのまま残ります。';
  }

  @override
  String msQuitDone(String name) {
    return '$name を終了しました';
  }

  @override
  String get msLocalServiceDown => '本機サービスが動いていません';

  @override
  String msQuitFailed(String why) {
    return '終了できませんでした：$why';
  }

  @override
  String get msNotConnectedRetry => 'デバイスに接続していません。つながってからもう一度お試しください';

  @override
  String get msRiskOn => '外部リスクにしました';

  @override
  String get msRiskOff => '外部リスクを外しました';

  @override
  String get msRiskTooOld => 'このデバイスの rApp が古いため、外部リスクを使えません。先にアップデートしてください';

  @override
  String msRiskOnFailed(String why) {
    return '外部リスクにできませんでした：$why';
  }

  @override
  String msRiskOffFailed(String why) {
    return '外部リスクを外せませんでした：$why';
  }

  @override
  String get msAdoptClose => 'ウインドウを閉じても戻ってきます。終わらせるには「終了」を押してください';

  @override
  String msCellRemoved(String n) {
    return 'マス $n を削除しました';
  }

  @override
  String msHandedTo(String name) {
    return '$name に任せました';
  }

  @override
  String get msTakenBack => 'ホストから取り戻しました';

  @override
  String get msAdoptTooOld => '先にこのデバイスをアップデートしてください';

  @override
  String get msAdoptNoHost => 'このデバイスのホストは今いません';

  @override
  String get msAdoptFull => 'そのデバイスの rApp は古い版です。ホストが見られる任されたターミナルは 8 個までです。そのデバイスを更新するか、1 つ取り戻してください';

  @override
  String get msAdoptCrew => 'このターミナルはホストのものなので、その中からは取り戻せません';

  @override
  String get msAdoptGone => 'このターミナルはもうありません';

  @override
  String msAdoptFailed(String why) {
    return 'ホストに任せられませんでした：$why';
  }

  @override
  String msTakeBackFailed(String why) {
    return '取り戻せませんでした：$why';
  }

  @override
  String get msBadTermName => '名前は空にできず、制御文字も使えません。最大 64 文字です';

  @override
  String msSwitchedTo(String app) {
    return '$app に切り替えました';
  }

  @override
  String msMarkInputTap(String app) {
    return '$app のメインウインドウの入力欄をクリックしてください（画面の外をクリックすると取り消し）';
  }

  @override
  String get msInputMarked => '入力欄を記録しました。送信の前にここをクリックします';

  @override
  String get msInputMarkCleared => '入力欄の記録を消しました';

  @override
  String get msUnhideWindows => 'この種類のウインドウはもう隠しません';

  @override
  String msSavedDefaultFor(String app) {
    return '$app の既定にしました';
  }

  @override
  String msSecretUnreadable(String store) {
    return '$storeを読めません。システムのパスワードを手で入力してください';
  }

  @override
  String get msOpenAppFirst => '先にこのコンピューターのアプリかデスクトップを開いてください';

  @override
  String get msNotLocked => 'A はロックされていないため、パスワードを入力しませんでした';

  @override
  String get msCheckingLock => '接続先がロックされているか確認しています';

  @override
  String get msPasswordTooLong => 'パスワードが長すぎます（最大 1024 バイト）';

  @override
  String msPasswordSentNotSaved(String store) {
    return 'パスワードを送りましたが、$storeに保存できませんでした';
  }

  @override
  String msPasswordSentNotRemoved(String store) {
    return 'パスワードを送りましたが、$storeから元のパスワードを削除できませんでした';
  }

  @override
  String get msUnlockUnconfirmed => 'ロック解除をまだ確認できません。接続先のロック画面かシステムのパスワードを確認してください';

  @override
  String msDesktopScreens(int count) {
    return 'デスクトップ（$count 画面）';
  }

  @override
  String msDesktopScreenN(int n) {
    return 'デスクトップ · 画面 $n';
  }

  @override
  String get msEnterSystemPassword => 'システムのパスワードを入力';

  @override
  String get msDeviceOwner => '持ち主';

  @override
  String get msSeeScreen => '画面を見る';

  @override
  String msSeeDesktopOf(String owner) {
    return '$owner のデスクトップを見る';
  }

  @override
  String msScreenNeedsComponent(String label) {
    return '画面には$labelが出ています。見るにはシステムコンポーネントを入れてください';
  }

  @override
  String msScreenIs(String label) {
    return '画面：$label';
  }

  @override
  String get msNeedScreenInstall => '先にシステムコンポーネントを入れてください：sudo rapp screen install';

  @override
  String msLoginWindowFailed(String why) {
    return 'ログイン画面に入れません：$why';
  }

  @override
  String msNoPicture(String owner) {
    return '画面の映像を取得できませんでした。$owner はまだ動いています';
  }

  @override
  String get msLoginWindowNoRecord => 'ログイン画面ではまだ rApp の画面収録が許可されていません';

  @override
  String msAccountNoRecord(String account) {
    return '$account ではまだ rApp の画面収録が許可されていません。そのアカウントで一度許可してください';
  }

  @override
  String get msAnotherAccount => '別のアカウント';

  @override
  String msReconnecting(String name) {
    return '$name に再接続しています…';
  }

  @override
  String msReconnectFailed(String name, String why) {
    return '$name に接続できませんでした：$why';
  }

  @override
  String msReconnected(String name) {
    return '$name に再接続しました';
  }

  @override
  String msReconnectedVia(String name, String path) {
    return '$name に再接続しました · $path';
  }

  @override
  String get msOpenAtHome => 'このコンピューターのホームフォルダーで開きます';

  @override
  String get msOpenTermHere => 'このコンピューターでターミナルを開きます';

  @override
  String get msDoubaoPasteDenied => 'Doubao の内容を送れませんでした。設定の「プライバシーとセキュリティ → ほかのAppからペースト」で rApp を許可してください';

  @override
  String get msPasteAskTip => '毎回聞かれないようにするには、設定の「プライバシーとセキュリティ → ほかのAppからペースト」で rApp を許可してください';

  @override
  String msLlmNotSaved(String why) {
    return 'LLM の接続先を保存できませんでした：$why';
  }

  @override
  String get msOpening => '開いています…';

  @override
  String msLayoutCopy(String name) {
    return '$name のコピー';
  }

  @override
  String get msFreeZone => 'フリーゾーン';

  @override
  String get msAll => 'すべて';

  @override
  String get msNotOpenedOffline => '未オープン、デバイスがオフライン';

  @override
  String msNotOpenedHere(String why) {
    return 'このデバイスでは開いていません、$why';
  }

  @override
  String msDisconnectedWhy(String why) {
    return '切断：$why';
  }

  @override
  String msWorkspaceNotSaved(String why) {
    return 'プロジェクトとお気に入りを保存できませんでした：$why';
  }

  @override
  String get msUnsupported => '非対応';

  @override
  String get msRemoteGoneNoCopy => '接続先が切断されたため、コピーできません';

  @override
  String get msBeforeReconnectNoCopy => '再接続前のものなので、コピーできません';

  @override
  String get msLocalCopyGone => 'このデバイスのコピーがありません';

  @override
  String get msClipTooOld => '古すぎるため、接続先にもう残っていません';

  @override
  String msPinFailed(String why) {
    return '固定できませんでした：$why';
  }

  @override
  String msFileGone(String name) {
    return 'ファイルがありません：$name';
  }

  @override
  String get msNoAppToOpen => '開けるアプリがありません';

  @override
  String get msNotOpened => '開けませんでした';

  @override
  String get msRemoteInUse => '接続先は別のデバイスが操作中です';

  @override
  String msRemoteInUseBy(String by) {
    return '接続先は $by が操作中です';
  }

  @override
  String msEndedRemoteQuit(String app) {
    return '$app が終了しました：接続先がアプリを閉じました';
  }

  @override
  String msEndedLinkLost(String app) {
    return '$app が予期せず終了しました：接続が切れました';
  }

  @override
  String msEndedNoGui(String app) {
    return '$app が予期せず終了しました：このデバイスがセッションにつながりませんでした';
  }

  @override
  String msEndedWhy(String app, String why) {
    return '$app が予期せず終了しました：$why';
  }

  @override
  String get msTermResetDone => 'ウインドウを元に戻しました';

  @override
  String get msParkNoAnswer => 'ターミナルが応答しません。あとでもう一度お試しください';

  @override
  String get wsLoadProblem => 'プロジェクトとお気に入りを読めなかったため、空の状態から始めます';

  @override
  String get wsLoadOldProblem => 'プロジェクトとお気に入りを読めなかったため、アップデート前に保存したものを使います';

  @override
  String get sidePanelTabSessions => 'セッション';

  @override
  String get sidePanelTabDevices => 'デバイス';

  @override
  String get sidePanelTabProjects => 'プロジェクト';

  @override
  String get sidePanelTabResources => 'リソース';

  @override
  String get sidePanelClosePanel => 'パネルを閉じる';

  @override
  String get sidePanelDevicesFirst => 'デバイスを先に';

  @override
  String get sidePanelProjectsFirst => 'プロジェクトを先に';

  @override
  String get sidePanelStartFullscreen => '起動時にフルスクリーン';

  @override
  String get sidePanelAutoSaveTraffic => '回線が悪いときは通信量を節約';

  @override
  String get sidePanelInputHistory => '入力パネルから送った内容を記録';

  @override
  String get sidePanelInputHistoryNote => 'データフォルダーの inputs/ に保存し、すべてのデバイスに同期します';

  @override
  String get sidePanelNeedsLog => '通知と自分の対応を記録';

  @override
  String get sidePanelNeedsLogNote => '「要対応」に出たものと、その対応。データフォルダーの needs-log/ に保存し、このデバイスにだけ残ります';

  @override
  String get sidePanelTermHistory => 'ターミナルの履歴を記録';

  @override
  String get sidePanelTermHistoryNote => 'このコンピューターのターミナル：あなたが送った言葉と、プログラムが止まるたびの画面。このコンピューターにだけ保存します';

  @override
  String get sidePanelImeIntent => '入力パネルを開くと中国語入力に、画面に戻ると英語入力に切り替える';

  @override
  String get sidePanelRime => '物理キーボードでは内蔵の入力方式を使う';

  @override
  String get sidePanelRimeNote => 'Rime 霧凇ピンイン。候補は文字の下の行に出ます';

  @override
  String get sidePanelPhrases => '定型文';

  @override
  String sidePanelPhraseCount(int count) {
    return '$count 件';
  }

  @override
  String get sidePanelOff => 'オフ';

  @override
  String get sidePanelCommands => 'コマンド';

  @override
  String sidePanelCmdCount(int count) {
    return '$count 個';
  }

  @override
  String get sidePanelKeyboardLayout => 'キーボード配列';

  @override
  String get sidePanelComponents => 'コンポーネント';

  @override
  String get sidePanelDictationDirect => '豆包の音声入力をそのまま接続先に送る';

  @override
  String get sidePanelDictationDirectNote => 'リモート画面を見ながら豆包入力で話すと、文字がそのまま送られます。Return は「そのまま改行して隠す」として動きます';

  @override
  String get sidePanelBuiltinVoice => '内蔵の音声入力';

  @override
  String get sidePanelBuiltinVoiceNoteIme => 'このコンピューターには音声入力があるので、最初はオフです。オンにすると「押して話す」と音声のショートカットが使えます';

  @override
  String get sidePanelBuiltinVoiceNote => '「押して話す」と音声のショートカット';

  @override
  String get sidePanelVoiceAiTidy => '長い音声入力は先に AI で整える';

  @override
  String get sidePanelVoiceAiTidyNote => '10 文字を超えたら、LLM の接続先で整えてから送ります';

  @override
  String get sidePanelVoiceTidyModeNote => 'チャットアプリへの文は『人向け』（口調はそのまま、箇条書きにしない）、それ以外は『プロンプト』で整えます。整えた吹き出しの用途をタップすると変えられます';

  @override
  String get sidePanelResetDefault => 'デフォルトに戻す';

  @override
  String get sidePanelVoiceAiThink => 'AI が整える前に考える';

  @override
  String get sidePanelVoiceAiThinkNote => '新しい言葉に強くなります。文字が出るのは 1～2 秒遅くなります';

  @override
  String get sidePanelTrust => '自動許可';

  @override
  String get sidePanelLicenses => 'オープンソースライセンス';

  @override
  String get sidePanelVoiceHotkey => '音声のショートカット';

  @override
  String get sidePanelPressHotkey => 'ショートカットを押してください…（Esc でキャンセル）';

  @override
  String get sidePanelChange => '変更';

  @override
  String get sidePanelTurnOff => 'オフにする';

  @override
  String get sidePanelLinuxVoiceNote => 'このデバイスで認識 · 初回に約 142MB のモデルをダウンロード';

  @override
  String get sidePanelKeyNotAllowed => 'このキーは使えません';

  @override
  String get sidePanelSameAsVoiceHotkey => '音声のショートカットと重なっています';

  @override
  String get sidePanelComposerHotkey => '入力パネルのショートカット';

  @override
  String get sidePanelComposerHotkeyNote => '入力パネルを開き、カーソルをパネルと画面の間で切り替えます';

  @override
  String get voiceLearnedTitle => '音声で覚えた言葉';

  @override
  String get voiceLearnedNone => 'まだありません';

  @override
  String get voiceEngineXasr => 'X-ASR オフライン認識';

  @override
  String get voiceEngineWx => 'WeChat オフライン認識';

  @override
  String get voiceEngineSystem => 'システムの認識';

  @override
  String get voiceEngineWhisper => 'Whisper（デバイス上）';

  @override
  String get voiceEngineUnavailable => '利用できません';

  @override
  String get voiceEngineModelWhisper => 'Whisper モデル';

  @override
  String get voiceEngineModelXasr => 'X-ASR モデル';

  @override
  String get voiceEngineModelWx => 'WeChat モデル';

  @override
  String voiceEngineSize(String mb) {
    return '（約 $mb MB）';
  }

  @override
  String voiceEngineReady(String model) {
    return '$modelの準備ができました';
  }

  @override
  String voiceEngineXasrMissing(String size) {
    return 'X-ASR オフラインモデルをダウンロードできます$size。このデバイスで認識し、録音はアップロードしません';
  }

  @override
  String voiceEngineWhisperMissing(String model, String size) {
    return '$modelはまだダウンロードしていません$size。初めて押して話すときにも自動でダウンロードします';
  }

  @override
  String voiceEngineWxMissing(String model, String size) {
    return '$modelはまだダウンロードしていません$size。ダウンロードが済むと WeChat オフライン認識に切り替わります';
  }

  @override
  String voiceEngineProgressOf(String received, String total) {
    return '（$received / $total MB）';
  }

  @override
  String voiceEngineDownloading(String model, int pct, String of) {
    return '$modelをダウンロード中 $pct%$of';
  }

  @override
  String voiceEngineUnpacking(String model) {
    return '$modelのダウンロードが終わりました。展開しています';
  }

  @override
  String voiceEngineLoading(String model) {
    return '$modelを読み込んでいます';
  }

  @override
  String voiceEngineUnsupported(String model) {
    return 'このデバイスでは$modelを動かせません';
  }

  @override
  String voiceEngineDiskShortSize(String model, String mb) {
    return '空き容量が足りません。$modelには約 $mb MB 必要です';
  }

  @override
  String voiceEngineDiskShort(String model) {
    return '空き容量が足りず、$modelをダウンロードできません';
  }

  @override
  String voiceEngineFailedLoad(String model) {
    return '$modelを読み込めませんでした。「再試行」でダウンロードし直します';
  }

  @override
  String voiceEngineFailedWifi(String model) {
    return '$modelは Wi-Fi でだけダウンロードします。Wi-Fi につないでから「再試行」を押してください';
  }

  @override
  String voiceEngineFailedNetwork(String model) {
    return '$modelをダウンロードできませんでした：ネットワークにつながりません';
  }

  @override
  String voiceEngineFailedStopped(String model) {
    return '$modelのダウンロードが途中で止まりました。「再試行」で続きから再開します';
  }

  @override
  String voiceEngineFailedCheck(String model) {
    return '$modelをダウンロードできませんでした：ファイルが不完全です';
  }

  @override
  String voiceEngineFailedUnpack(String model) {
    return '$modelをダウンロードできませんでした：展開できません';
  }

  @override
  String voiceEngineFailedDisk(String model) {
    return '$modelをダウンロードできませんでした：保存する空きがありません';
  }

  @override
  String voiceEngineFailed(String model) {
    return '$modelをダウンロードできませんでした';
  }

  @override
  String get voiceEngineIsolationOn => '「声を分離」がオンです。周りの声を小さくします';

  @override
  String get voiceEngineIsolationHint => '周りで人が話していますか？マイクモードで「声を分離」を選んでください';

  @override
  String get voiceEngineDownloadTitle => 'オフライン音声モデルをダウンロードしますか？';

  @override
  String voiceEngineDownloadBody(String mb) {
    return 'X-ASR の中国語・英語音声モデル、約 $mb MB です。ダウンロード後はこのデバイスで認識し、録音はアップロードしません。\n\nモデルは X-ASR プロジェクトが作り、sherpa-onnx プロジェクトが変換したもので、Apache-2.0 ライセンスで使います。rApp のインストーラーには入っていません。\n\nrapphub.com が地域に合わせて GitHub か ModelScope に案内し、ダウンロード後に元のファイルかどうかを確かめます。';
  }

  @override
  String get voiceEngineDownloadIos => '画面をロックしたり別のアプリに切り替えたりしても、ダウンロードは続きます。終わったら rApp に戻ると展開します。';

  @override
  String get voiceEngineDownload => 'ダウンロード';

  @override
  String get voiceEngineRetry => '再試行';

  @override
  String get voiceEngineDelete => '削除';

  @override
  String get voiceEngineDeleteTitle => 'オフライン音声モデルを削除しますか？';

  @override
  String get voiceEngineDeleteBody => '削除後はシステムの認識を使います。もう一度使うには、ダウンロードし直す必要があります。';

  @override
  String get voiceEngineMicMode => 'マイクモード';

  @override
  String get voiceEngineTitle => '音声認識';

  @override
  String get voiceEngineNone => 'このデバイスには使える中国語の音声認識がありません';

  @override
  String get noLockLabel => 'ロックしない';

  @override
  String get noLockOffHint => '誰も接続していないときは、システム設定どおりに画面が消えてロックされます';

  @override
  String get noLockHeld => '画面をつけたままにし、自動でロックしません';

  @override
  String get noLockLid => 'ノートパソコンのふたを閉じるとスリープします';

  @override
  String get noLockRetrying => 'スリープを止められませんでした。再試行しています';

  @override
  String get noLockNotSupported => 'このデバイスの設定は変えられません';

  @override
  String get serviceBarRetry => '再試行';

  @override
  String serviceBarMarkTip(String service) {
    return '$serviceに接続できません。タップで詳細';
  }

  @override
  String serviceBarTrayLine(String services) {
    return '⚠ $servicesに接続できません';
  }

  @override
  String get serviceBarListSeparator => '、';

  @override
  String get serviceFeedRelayOutEffect => 'ポート転送と、ほかのデバイスのポートの読み取りは一時的に使えません。リモートデスクトップとターミナルはいつもどおり使えます';

  @override
  String get netMarkerStrong => '強い';

  @override
  String get netMarkerOk => '普通';

  @override
  String get netMarkerWeak => '弱い';

  @override
  String get netMarkerDown => '切断';

  @override
  String get netMarkerThisNetwork => 'このデバイスのネットワーク';

  @override
  String netMarkerRelay(int ms) {
    return '中継サーバー ${ms}ms';
  }

  @override
  String netMarkerLoss(int percent) {
    return 'パケットロス $percent%';
  }

  @override
  String netMarkerNotRelayed(String route) {
    return 'このセッションは$route経由で、中継サーバーを通りません';
  }

  @override
  String get offlineBarStop => '停止';

  @override
  String get offlineBarReconnect => '再接続';

  @override
  String get topBarPanel => 'パネル';

  @override
  String get topBarBack => '戻る';

  @override
  String get topBarForward => '進む';

  @override
  String get topBarPhoneLayout => 'スマホ表示';

  @override
  String get topBarExitFullscreen => 'フルスクリーンを終了';

  @override
  String get topBarEnterFullscreen => 'フルスクリーン';

  @override
  String get topBarDetachInLayout => 'レイアウトの中では切り離せません';

  @override
  String get topBarNoSession => 'セッションが選ばれていません';

  @override
  String get topBarOverview => '全体ビュー';

  @override
  String topBarSessionLabel(String title, String status, String sub) {
    return '$title、$status、$sub';
  }

  @override
  String get unlockTitle => 'システムパスワードを入力';

  @override
  String unlockPrompt(String name) {
    return '接続先 $name のシステムパスワードを入力してください';
  }

  @override
  String get unlockPasswordOrPin => 'パスワードまたは PIN';

  @override
  String get unlockSystemPassword => 'システムパスワード';

  @override
  String get unlockRememberThisRun => 'rApp を終了するまでパスワードを記憶';

  @override
  String get unlockRemember => 'パスワードを記憶';

  @override
  String get unlockAutoEnter => '接続したら自動で入力';

  @override
  String get unlockForget => 'パスワードを削除';

  @override
  String unlockReadFailed(String store) {
    return '$storeを読み取れませんでした。パスワードは手で入力できます';
  }

  @override
  String unlockForgetFailed(String store) {
    return '$storeからパスワードを削除できませんでした。もう一度お試しください';
  }

  @override
  String get unlockTooLong => 'パスワードが長すぎます（最大 1024 バイト）';

  @override
  String passwordTitle(String device) {
    return '$device のパスワードを入力';
  }

  @override
  String get passwordLabel => 'パスワード';

  @override
  String get passwordOk => 'OK';

  @override
  String get stateServiceLabel => 'センターサービス';

  @override
  String get stateServiceThisDevice => 'このデバイス';

  @override
  String get stateServiceSecondTitle => 'センターサービスはすでにあります';

  @override
  String stateServiceSecondBody(String where) {
    return '$where ではすでにセンターサービスが動いています。もう一つ動かすと、デバイスごとに別のサービスにつながり、設定や同期が合わなくなることがあります。\n\nふつうは一つで十分です。';
  }

  @override
  String get stateServiceTurnOnAnyway => 'それでもオンにする';

  @override
  String stateServiceOnFailed(String error) {
    return 'オンにできませんでした：$error';
  }

  @override
  String stateServiceOffFailed(String error) {
    return 'オフにできませんでした：$error';
  }

  @override
  String stateServiceRunning(String port) {
    return '動作中、ポート $port';
  }

  @override
  String get stateServiceStarting => '起動中';

  @override
  String stateServiceElsewhere(String where) {
    return '$where ですでに動いています';
  }

  @override
  String get qrScanHint => 'コンピューターの rApp に出ている QR コードに向けてください';

  @override
  String get qrScanCameraDenied => 'rApp はカメラを使えません。設定でオンにしてください。接続文字列を貼り付けるか、ID とパスワードを入力することもできます';

  @override
  String get qrScanNoCamera => 'カメラを開けません。接続文字列を貼り付けるか、ID とパスワードを入力してください';

  @override
  String otherFoldCount(int count) {
    return 'その他 $count';
  }

  @override
  String waitCardSeconds(int seconds) {
    return '$seconds 秒';
  }

  @override
  String get waitCardUnderMinute => '1 分未満';

  @override
  String waitCardMinutes(int minutes) {
    return '$minutes 分';
  }

  @override
  String waitCardCancelCount(int count) {
    return '$count 件をキャンセル';
  }

  @override
  String get waitsCancelled => 'キャンセルしました';

  @override
  String waitsQueued(int count) {
    return 'あと $count 件が順番待ち';
  }

  @override
  String waitsOthers(int count) {
    return 'ほかに $count 件待機中';
  }

  @override
  String cardFolder(String path) {
    return 'フォルダー：$path';
  }

  @override
  String cardAlwaysAsk(String rule) {
    return '常に確認：$rule';
  }

  @override
  String cardKinds(String kinds) {
    return '種類：$kinds';
  }

  @override
  String get cardKindSeparator => '、';

  @override
  String get cardUnknownCommand => '認識できないコマンド';

  @override
  String cardSays(String who, String note) {
    return '$who のコメント：$note';
  }

  @override
  String cardSaysQuoted(String who, String note) {
    return '$who のコメント：「$note」';
  }

  @override
  String cardNoReason(String who) {
    return '$who は理由を書いていません';
  }

  @override
  String cardOpinion(String who, String text) {
    return '$who の意見：$text';
  }

  @override
  String cardRappAsks(String question) {
    return 'rapp の確認：$question';
  }

  @override
  String get riskWord => '外部リスク';

  @override
  String get riskRoundWord => '外部のメッセージを処理中';

  @override
  String get riskCardLine => 'ここのプログラムはホストへの伝言しかできません。ほかの rapp コマンドは使えません';

  @override
  String get riskRoundLine => 'この回は、ターミナルを開くのも送るのも、あなたの許可が必要です';

  @override
  String riskBarLabel(String mark, String line) {
    return '$mark、$line';
  }

  @override
  String get riskOffQuestion => '外部リスクを外しますか？\n外すと、このターミナルのプログラムがまた rapp コマンドを使えるようになります。';

  @override
  String get riskOff => '外部リスクを外す';

  @override
  String get riskOn => '外部リスクにする';

  @override
  String get riskKeep => '残す';

  @override
  String get ruleSnackUndo => '元に戻す';

  @override
  String get starRemove => 'スターを外す';

  @override
  String get starAdd => 'スターを付ける';

  @override
  String tabChipClose(String label) {
    return '$label を閉じる';
  }

  @override
  String get modelMarkPricey => '高';

  @override
  String get stageCopyCommand => 'コマンドをコピー';

  @override
  String get stageHandleOnDesktop => 'デスクトップのセッションで対応';

  @override
  String get stageDismissIt => '閉じる';

  @override
  String get stageOpen => '開く';

  @override
  String get stageCloseNotice => 'お知らせを閉じる';

  @override
  String get needsYouCountNone => '要対応：なし';

  @override
  String needsYouCount(int count) {
    return '要対応：$count 件';
  }

  @override
  String needsYouIgnoredCount(int count) {
    return '無視中 $count';
  }

  @override
  String get needsYouNothing => '対応が必要なものはありません';

  @override
  String get needsYouShowDevice => 'このデバイスを表示';

  @override
  String get needsYouOpenComponents => 'このデバイスのコンポーネントを開く';

  @override
  String get needsYouSeeOverview => '全体ビューで見る';

  @override
  String get needsYouOpenHostSettings => 'ホストの設定を開く';

  @override
  String get needsYouChangePassword => 'パスワードを変更';

  @override
  String get needsYouGoToSession => 'このセッションに切り替える';

  @override
  String needsYouRowLabel(String text, String where) {
    return '$text、$where';
  }

  @override
  String get needsYouShowOriginal => '原文を見る';

  @override
  String get needsYouNoThanks => '結構です';

  @override
  String get needsYouReject => '断る';

  @override
  String get needsYouTakeLook => '見に行く';

  @override
  String get needsYouOpen => '開く';

  @override
  String get needsYouLook => '見る';

  @override
  String get needsYouReopen => 'もう一度開く';

  @override
  String get needsYouView => '表示';

  @override
  String get needsYouFindCause => '原因を調べる';

  @override
  String get needsYouAllowed => '許可しました';

  @override
  String get needsYouAllow => '許可';

  @override
  String get needsYouDenied => '拒否しました';

  @override
  String get needsYouIgnore => '無視';

  @override
  String get needsYouMuted => 'この種類は通知しない';

  @override
  String get needsYouMute => 'この種類は今後通知しない';

  @override
  String get needsYouRestore => '元に戻す';

  @override
  String needsYouRiskLine(String word, String why) {
    return '$word：$why';
  }

  @override
  String get ovModelFilterWaiting => 'あなた待ちと切断';

  @override
  String get ovModelFilterBusy => '作業中';

  @override
  String get ovModelFilterStreaming => '画面を送信中';

  @override
  String get ovModelRelayCut => '中継サーバーにつながりません';

  @override
  String get ovModelRevoked => '失効済み';

  @override
  String get ovModelFolded => '未接続';

  @override
  String get ovModelThisDevice => 'このデバイス';

  @override
  String get ovModelOnline => 'オンライン';

  @override
  String get ovModelThisDeviceOnline => 'このデバイス · オンライン';

  @override
  String get ovModelConnecting => '接続処理中';

  @override
  String get ovModelOffline => 'オフライン';

  @override
  String ovModelWindows(int count) {
    return 'ウィンドウ $count 個';
  }

  @override
  String get overviewFreeZone => 'フリーゾーン';

  @override
  String overviewOtherProjects(int count) {
    return 'ほかのプロジェクト $count 件';
  }

  @override
  String get overviewCanvas => 'キャンバス';

  @override
  String overviewSessions(int count) {
    return 'セッション $count 件';
  }

  @override
  String get overviewWaiting => 'あなた待ち';

  @override
  String overviewDisconnected(int count) {
    return '切断 $count';
  }

  @override
  String get overviewBusyIdle => '作業中/待機中';

  @override
  String overviewConnecting(int count) {
    return '接続処理中 $count';
  }

  @override
  String get overviewDevicesBusyOnline => 'デバイス 作業中/オンライン';

  @override
  String overviewDeviceTotal(int count) {
    return '全 $count 台';
  }

  @override
  String overviewHeadroom(String headroom) {
    return '余力 $headroom';
  }

  @override
  String get overviewAlertSeparator => '；';

  @override
  String get overviewComputeToday => '今日の AI 作業量';

  @override
  String get overviewTraffic => '通信量';

  @override
  String overviewFilterLine(String filter, int count) {
    return '$filterのみ · セッション $count 件';
  }

  @override
  String overviewFilterEmpty(String filter) {
    return 'いま$filterのセッションはありません';
  }

  @override
  String get overviewClearFilter => '✕ クリア';

  @override
  String overviewMoreCount(int count) {
    return 'あと $count 件';
  }

  @override
  String get overviewThisDeviceBadge => '本機';

  @override
  String overviewExpandLabel(String name, String state) {
    return '$name を展開、$state';
  }

  @override
  String overviewFoldName(String name) {
    return '$name をたたむ';
  }

  @override
  String get overviewNoApps => '開いているアプリはありません';

  @override
  String get overviewReconnect => '再接続';

  @override
  String get overviewRename => '名前を変更…';

  @override
  String get overviewComponents => 'コンポーネント…';

  @override
  String get overviewTermApps => 'ターミナルアプリ…';

  @override
  String get overviewFold => 'たたむ';

  @override
  String get overviewExpand => '展開';

  @override
  String overviewWakeHost(String name) {
    return '$name を起こす';
  }

  @override
  String overviewHostStarting(String name) {
    return '$name を起動中 · すぐに着任';
  }

  @override
  String overviewHostFailed(String name) {
    return '$name が起動しませんでした · 設定を開く';
  }

  @override
  String overviewColumnMenu(String name) {
    return '$name のメニュー';
  }

  @override
  String overviewOpenAppsLabel(String name) {
    return 'アプリを開く、$name';
  }

  @override
  String get overviewOpenApps => 'アプリを開く';

  @override
  String get whoTitle => '能力ディレクトリ';

  @override
  String whoRunsInTerm(String name) {
    return 'ターミナル「$name」';
  }

  @override
  String whoRunsInApp(String name) {
    return 'アプリ「$name」';
  }

  @override
  String get whoCenterTooOld => 'センターサービスが古く、能力ディレクトリがありません。先にセンターサービスのデバイスをアップデートしてください。';

  @override
  String get whoNoCenter => 'センターサービスを使っていません';

  @override
  String get whoCenterUnreachable => 'センターサービスに接続できません';

  @override
  String get whoLoading => 'ディレクトリを読み込み中…';

  @override
  String whoAsOf(String time) {
    return '$time 時点のディレクトリ';
  }

  @override
  String get whoEmpty => 'ディレクトリは空です。まだどのホストも書き込んでいません。';

  @override
  String whoDeviceTitle(String device) {
    return 'デバイス $device';
  }

  @override
  String get whoNoHost => 'このデバイスにはホストがいません';

  @override
  String whoScope(String scope) {
    return '担当範囲：$scope';
  }

  @override
  String whoNote(String note) {
    return 'メモ：$note';
  }

  @override
  String get whoDutiesNone => '職責：まだありません';

  @override
  String get whoDuties => '職責：';

  @override
  String get whoServicesNone => 'サービス：まだありません';

  @override
  String get whoServices => 'サービス：';

  @override
  String get whoUp => '稼働中';

  @override
  String get whoDown => '停止';

  @override
  String get whoNeverChecked => '未確認';

  @override
  String whoUncheckedHours(String state, int hours) {
    return '$state · $hours 時間未確認';
  }

  @override
  String whoUncheckedDays(String state, int days) {
    return '$state · $days 日間未確認';
  }

  @override
  String whoCheckedAt(String state, String time) {
    return '$state · $time に確認';
  }

  @override
  String whoDoes(String text) {
    return 'できること：$text';
  }

  @override
  String whoInput(String text) {
    return '渡すもの：$text';
  }

  @override
  String whoOutput(String text) {
    return '返すもの：$text';
  }

  @override
  String get whoAsksOwner => '毎回先にあなたに確認します';

  @override
  String projectsNoMembers(String name) {
    return '$name：メンバーがいません';
  }

  @override
  String projectsOpening(int count) {
    return '$count 件を開きます';
  }

  @override
  String projectsSkippedOffline(String device, int count) {
    return '$device はオフラインのため $count 件スキップ';
  }

  @override
  String projectsSkippedFolded(String device, int count) {
    return '$device は折りたたみ中のため $count 件スキップ';
  }

  @override
  String get projectsAllOpen => 'すべて開いています';

  @override
  String projectsHint(String name, String parts) {
    return '$name：$parts';
  }

  @override
  String get projectsHintSep => '、';

  @override
  String projectsEndNone(String name) {
    return '$name：終了するセッションはありません';
  }

  @override
  String projectsEnding(String name, int count) {
    return '$name：$count 件のセッションを終了';
  }

  @override
  String projectsEndingShared(String name, int count, int shared) {
    return '$name：$count 件のセッションを終了（うち $shared 件はほかのプロジェクトにも入っています）';
  }

  @override
  String projectsAndOthers(String name) {
    return '$name など';
  }

  @override
  String projectsLeftMinutes(int minutes) {
    return '$minutes 分前に離れました';
  }

  @override
  String projectsLeftHours(int hours) {
    return '$hours 時間前に離れました';
  }

  @override
  String projectsLeftDays(int days) {
    return '$days 日前に離れました';
  }

  @override
  String projectsCueNeeds(int count) {
    return '$count 件が要対応';
  }

  @override
  String projectsCueDisconnected(int count) {
    return '$count 件が切断';
  }

  @override
  String projectsCueSince(String time, String changes) {
    return '$time · その間に $changes';
  }

  @override
  String get projectsListSep => '、';

  @override
  String projectsTabDeleted(String name) {
    return '「$name」を削除しました';
  }

  @override
  String get projectsTabUndo => '元に戻す';

  @override
  String get projectsTabSaveAsProject => 'プロジェクトとして保存';

  @override
  String get projectsTabNewProject => '新規プロジェクト';

  @override
  String get projectsTabMinTierTitle => '最低のモデルランク';

  @override
  String get projectsTabAnyTier => '制限なし';

  @override
  String projectsTabTier(String tier) {
    return '$tierランク';
  }

  @override
  String projectsTabNameLabel(String name) {
    return 'プロジェクト名 $name';
  }

  @override
  String get projectsTabSwitch => '切り替え';

  @override
  String projectsTabSwitchTo(String name) {
    return '$name に切り替え';
  }

  @override
  String get projectsTabPin => '固定';

  @override
  String get projectsTabUnpin => '固定を解除';

  @override
  String projectsTabPinName(String name) {
    return '$name を固定';
  }

  @override
  String projectsTabUnpinName(String name) {
    return '$name の固定を解除';
  }

  @override
  String get projectsTabOpenAll => 'すべて開く';

  @override
  String get projectsTabEndAll => 'すべて終了';

  @override
  String projectsTabMinTierIs(String tier) {
    return '$tierランク以上…';
  }

  @override
  String get projectsTabMinTierPick => '最低ランク…';

  @override
  String get projectsTabDeleteProject => 'プロジェクトを削除';

  @override
  String get projectsTabAddApp => 'アプリを追加';

  @override
  String get projectsTabNote => 'メモ';

  @override
  String projectsTabNoteFor(String name) {
    return '$name のメモ';
  }

  @override
  String get projectsTabRemove => '外す';

  @override
  String projectsTabRemoveName(String name) {
    return '$name を外す';
  }

  @override
  String projectsTabMemberLabel(String title, String status) {
    return '$title、$status';
  }

  @override
  String get projectsTabNothingToAdd => '追加できるアプリがありません。先に「デバイス」でデバイスに接続するか、よく使うアプリを設定してください。';

  @override
  String get projectPmNone => 'プロジェクトマネージャーはまだいません';

  @override
  String get projectPmNoCenter => 'センターサービス未使用';

  @override
  String get projectPmUnreachable => 'センターサービスに接続できません';

  @override
  String projectPmLine(String who) {
    return 'プロジェクトマネージャー：$who';
  }

  @override
  String projectPmNameHere(String name) {
    return '$name（このデバイス）';
  }

  @override
  String get projectPmNoHost => '勤務中のホストなし';

  @override
  String get projectPmOnline => 'オンライン';

  @override
  String get projectPmOffline => 'オフライン';

  @override
  String get projectPmSep => '、';

  @override
  String get projectPmSet => 'プロジェクトマネージャーを設定';

  @override
  String get projectPmTitle => 'プロジェクトマネージャー';

  @override
  String projectPmDialogTitle(String project) {
    return '$project のプロジェクトマネージャー';
  }

  @override
  String get projectPmPickHint => 'デバイスを選んでください。そのデバイスのホストがこのプロジェクトを担当します。';

  @override
  String get projectPmNoDevices => 'この鍵を使うほかのデバイスはまだありません。';

  @override
  String get projectPmRemove => '外す';

  @override
  String get gardenerTitle => 'ガーデナー';

  @override
  String get gardenerSet => 'ガーデナーを設定';

  @override
  String get gardenerDialogTitle => 'フリーゾーンのガーデナー';

  @override
  String get gardenerPickHint => 'デバイスを選んでください。そのデバイスのホストがフリーゾーンを見守ります。ガーデナーは一度に 1 人だけです。';

  @override
  String gardenerLine(String who) {
    return 'ガーデナー：$who';
  }

  @override
  String get gardenerNone => 'ガーデナーはまだいません';

  @override
  String gardenerSwitchConfirm(String next, String now) {
    return '$next をガーデナーにしますか？$now はガーデナーでなくなります。';
  }

  @override
  String projectTagsMovedOut(String name, String where) {
    return '$name を $where から外しました';
  }

  @override
  String get projectTagsAll => 'すべてのプロジェクト';

  @override
  String get projectTagsNone => 'プロジェクト未選択';

  @override
  String projectTagsCount(int count) {
    return '$count 件のプロジェクト';
  }

  @override
  String get projectTagsNewName => '新しいプロジェクトの名前';

  @override
  String get projectTagsCreate => '作成';

  @override
  String get projectTagsShowInMore => '表示先 ▸';

  @override
  String get projectTagsShowIn => '表示先';

  @override
  String get projectTagsChosen => '選んだプロジェクト';

  @override
  String get projectTagsNew => '新しいプロジェクト…';

  @override
  String get projectTagsUndo => '元に戻す';

  @override
  String projectEndedCount(int count) {
    return '終了 $count 件';
  }

  @override
  String projectEndedTitle(String scope, String device) {
    return 'ターミナルを復元 · $scope · $device';
  }

  @override
  String get projectEndedClearAll => 'すべて消去';

  @override
  String get projectEndedClear => '消去';

  @override
  String get projectEndedResume => '戻す';

  @override
  String projectMenuTip(String scope) {
    return '全体ビュー：$scope';
  }

  @override
  String projectMenuTipOutside(String scope) {
    return '全体ビュー：$scope、ほかに要対応あり';
  }

  @override
  String get projectMenuSwitch => 'プロジェクトを切り替え';

  @override
  String get pinFilesHint => '固定した項目はすべてのデバイスに同期されます。固定を解除すると、すべてのデバイスから削除されます。';

  @override
  String get pinFilesRestored => '以前に固定';

  @override
  String get sharesBadPort => 'ポート番号は 1〜65535 の数字です';

  @override
  String get sharesTitle => 'ポート';

  @override
  String get sharesRefresh => '更新';

  @override
  String get sharesLoading => '読み込み中…';

  @override
  String get sharesNone => '共有中のポートはありません';

  @override
  String get sharesPortHint => 'ポート番号';

  @override
  String get sharesNoteHint => 'メモ（任意）';

  @override
  String get sharesShare => '共有';

  @override
  String sharesHereIs(String local, String wanted) {
    return 'このデバイスでは $local（$wanted は使用中）';
  }

  @override
  String sharesTakenHere(String local, String port) {
    return 'このデバイスでは $local をほかのプログラムが使っています。localhost:$port を使ってください。';
  }

  @override
  String get sharesProtocol => 'プロトコル';

  @override
  String get sharesAllDevices => 'すべてのデバイス';

  @override
  String sharesOnly(String names) {
    return '$names のみ';
  }

  @override
  String sharesOnlyNotHere(String names) {
    return '$names のみ（このデバイスを除く）';
  }

  @override
  String get sharesNamesSep => '、';

  @override
  String get sharesNoFreeNumber => '空いている番号がありません';

  @override
  String get sharesNoLocalPort => 'このデバイスで使えるポートがありません';

  @override
  String get sharesTemp => '一時的';

  @override
  String get sharesNote => 'メモ';

  @override
  String get sharesAuto => '自動';

  @override
  String get sharesOpen => '開く';

  @override
  String get sharesUnshare => '共有を停止';

  @override
  String sharesRenumbered(String from, String clash, String to) {
    return '$from が $clash と重なったため $to に変更しました';
  }

  @override
  String get sharesGotIt => '了解';

  @override
  String projectsTabNoteIs(String note) {
    return 'メモ：$note';
  }

  @override
  String get termStatusExited => '終了';

  @override
  String get termStatusUnread => '未読';

  @override
  String get termStatusJustNow => 'たった今出力あり';

  @override
  String get termStatusQuietUnderMinute => '1 分未満、動きなし';

  @override
  String termStatusQuietMinutes(int count) {
    return '$count 分間動きなし';
  }

  @override
  String termStatusQuietHours(int count) {
    return '$count 時間動きなし';
  }

  @override
  String get termStatusWorking => '作業中';

  @override
  String termStatusWorkingProgress(int progress) {
    return '作業中 · $progress%';
  }

  @override
  String get termStatusError => 'エラー';

  @override
  String termStatusErrorMsg(String message) {
    return 'エラー · $message';
  }

  @override
  String get termStatusDone => '完了';

  @override
  String termStatusDoneMsg(String message) {
    return '完了 · $message';
  }

  @override
  String get termStatusIdle => '待機中';

  @override
  String get termStatusAskPermission => '承認待ち';

  @override
  String get termStatusAskQuestion => '質問中';

  @override
  String get termStatusAskAuth => 'ログインが必要';

  @override
  String get termStatusAskWaiting => '応答待ち';

  @override
  String get sessionModelLan => 'LAN';

  @override
  String get sessionModelDirect => '直接接続';

  @override
  String get sessionModelRelay => '中継サーバー';

  @override
  String get sessionModelRelayForced => '中継サーバー（強制）';

  @override
  String get sessionModelTakeBack => '取り戻す';

  @override
  String get sessionModelOpen => '開く';

  @override
  String get sessionModelReconnect => '再接続';

  @override
  String get sessionModelSwitchTo => '切り替え';

  @override
  String get sessionModelNoSessions => '開いているセッションはありません。「デバイス」からアプリを開いてください。';

  @override
  String get sessionModelByDevice => 'デバイス別';

  @override
  String get sessionModelByApp => 'アプリ別';

  @override
  String get sessionModelByProject => 'プロジェクト別';

  @override
  String get sessionModelNoProject => 'プロジェクト外';

  @override
  String stepSliderCustom(String word) {
    return '$word（カスタム）';
  }

  @override
  String get stepSliderUnset => '未設定';

  @override
  String get termsEntryName => 'ターミナル';

  @override
  String termTreeWhoOnDevice(String device, String name) {
    return '$device の $name';
  }

  @override
  String termTreeOpenedBy(String who) {
    return '$who が開いた';
  }

  @override
  String termTreeOpenedByGone(String who) {
    return '$who が開いた（今は終了）';
  }

  @override
  String get termRestoreJustNow => 'たった今';

  @override
  String termRestoreMinutesAgo(int count) {
    return '$count 分前';
  }

  @override
  String termRestoreHoursAgo(int count) {
    return '$count 時間前';
  }

  @override
  String termRestoreDaysAgo(int count) {
    return '$count 日前';
  }

  @override
  String termRestoreTitle(String device) {
    return '前回のターミナルを復元 · $device';
  }

  @override
  String get termRestoreForgetAll => 'すべて消去';

  @override
  String get termRestoreNew => '新規';

  @override
  String get termRestorePicked => '選択したものを復元';

  @override
  String get termRecordLive => '開いています';

  @override
  String get termRecordTitle => '記録';

  @override
  String get termRecordMore => '続きを見る';

  @override
  String get tokensLoading => '読み込み中';

  @override
  String get sessionBlockEditLabel => 'タイトルとメモを編集';

  @override
  String get sessionBlockTitle => 'タイトル';

  @override
  String get sessionBlockNote => 'メモ';

  @override
  String sessionBlockDefaultHint(String title) {
    return '空欄ならデフォルト：$title';
  }

  @override
  String get sessionBlockSave => '保存';

  @override
  String get sessionBlockStopped => '停止済み';

  @override
  String get sessionBlockNotOpen => '開いていません';

  @override
  String get sessionBlockNotOpenHere => 'このデバイスでは開いていません';

  @override
  String get sessionBlockDisconnected => '切断';

  @override
  String sessionBlockDisconnectedWhy(String reason) {
    return '切断：$reason';
  }

  @override
  String get sessionBlockInferred => '推定';

  @override
  String get sessionBlockProgramTitle => 'プログラムのタイトル';

  @override
  String get sessionBlockWindowTitle => 'ウィンドウのタイトル';

  @override
  String get sessionBlockName => '名前';

  @override
  String get sessionBlockDevice => 'デバイス';

  @override
  String get sessionBlockModel => 'モデル';

  @override
  String get sessionBlockSpeed => '通信速度';

  @override
  String get sessionBlockStart => '起動';

  @override
  String sessionBlockTapTo(String verb) {
    return 'タップで$verb';
  }

  @override
  String get sessionBlockCantOpenNow => '今は開けません';

  @override
  String get sessionBlockFavorite => 'よく使う';

  @override
  String get sessionBlockListSep => '、';

  @override
  String get sessionsTabInventory => '棚卸し';

  @override
  String get sessionsTabElsewhere => 'ほかで開いています';

  @override
  String get sessionsTabTermFavorites => 'ターミナル · よく使う';

  @override
  String get sessionsTabDeskFavorites => 'デスクトップ · よく使う';

  @override
  String get sessionSwitcherRecent => '最近';

  @override
  String get resourcesNotFinished => '未完了';

  @override
  String get resourcesKindText => 'テキスト';

  @override
  String get resourcesKindImage => '画像';

  @override
  String get resourcesKindFiles => 'ファイル';

  @override
  String get resourcesKindData => 'データ';

  @override
  String get resourcesKindOther => 'その他';

  @override
  String get resourcesTabClipboard => 'クリップボード';

  @override
  String get resourcesTabNoClips => 'クリップボードの項目はまだありません';

  @override
  String get resourcesTabFiles => 'ファイル';

  @override
  String get resourcesTabRunning => '進行中';

  @override
  String get resourcesTabNoRunning => '進行中の転送はありません';

  @override
  String get resourcesTabEnded => '転送済み';

  @override
  String get resourcesTabNoEnded => '起動してからまだファイルを転送していません';

  @override
  String get resourcesTabInputHistory => '入力履歴';

  @override
  String get resourcesTabUnpin => '固定を解除';

  @override
  String get resourcesTabPin => '固定';

  @override
  String get resourcesTabCopyHere => 'このデバイスにコピー';

  @override
  String get resourcesTabFromRemote => '↓ リモートから';

  @override
  String get resourcesTabToRemote => '↑ リモートへ';

  @override
  String get resourcesTabCancelled => 'キャンセル済み';

  @override
  String get resourcesTabShare => '共有';

  @override
  String get resourcesTabShareFile => 'ファイルを共有';

  @override
  String get resourcesTabShowLocation => '場所を表示';

  @override
  String termAppsNeedsVersion(String version) {
    return '$version 以降が必要';
  }

  @override
  String termAppsOrderFailed(String error) {
    return '変更できませんでした：$error';
  }

  @override
  String get termAppsTitle => 'ターミナルアプリ';

  @override
  String get termAppsDragHint => 'ドラッグで並べ替え。新規作成では一番上を使います';

  @override
  String get termAppsMore => 'ほかにインストールできるもの';

  @override
  String termAppsMoreOn(String device) {
    return 'ほかにインストールできるもの（「$device」に）';
  }

  @override
  String get termAppsUsedForNew => '新規作成で使用';

  @override
  String get termAppsWebsite => '公式サイト ↗';

  @override
  String termAppsInstallFrom(String name) {
    return '公式サイトで $name をインストール';
  }

  @override
  String get termAppsShowsUp => 'インストールすると約 30 秒でリストの最後に出ます。一番上にドラッグすると使えます。';

  @override
  String get termAppsLocalTitle => 'このデバイスのターミナルアプリ';

  @override
  String get termAppsNoneHere => 'このデバイスで今使えるテキストターミナルはありません';

  @override
  String get openAppsLoading => '読み込み中…';

  @override
  String get openAppsNoScreens => 'このデバイスはテキストターミナルとポート共有に対応しています。アプリ画面はまだ使えません。';

  @override
  String get openAppsNoWindows => '相手側に共有できるウィンドウがありません';

  @override
  String openAppsTermError(String error) {
    return 'ターミナル：$error';
  }

  @override
  String get openAppsNoMatch => '一致するアプリはありません';

  @override
  String get openAppsEnterPassword => 'パスワードを入力';

  @override
  String get openAppsFilterHint => '入力して絞り込み…';

  @override
  String get openAppsDeviceDetails => 'デバイスの詳細 ›';

  @override
  String get openAppsConnecting => '接続しています';

  @override
  String get openAppsAlreadyOpen => '開いています';

  @override
  String get openAppsUnfavorite => 'よく使うから外す';

  @override
  String get openAppsFavorite => 'よく使うに追加';

  @override
  String get openAppsNotOpen => '開いていません';

  @override
  String windowMenuHiddenCount(int count) {
    return '$count 個を非表示中';
  }

  @override
  String windowMenuTip(String label, int windows) {
    return '$label（ウィンドウ $windows 個）';
  }

  @override
  String windowMenuTipHidden(String label, int windows, int hidden) {
    return '$label（ウィンドウ $windows 個、非表示 $hidden 個）';
  }

  @override
  String windowMenuClose(String title) {
    return '$title を閉じる';
  }

  @override
  String get windowMenuShowOnce => '今回だけ表示';

  @override
  String get windowMenuUnhide => '非表示をやめる';

  @override
  String get windowMenuDesktop => 'デスクトップ';

  @override
  String get windowMenuDesktopShort => 'デスク';

  @override
  String get windowMenuScreen => '画面';

  @override
  String windowMenuScreenN(int n) {
    return '画面 $n';
  }

  @override
  String windowMenuScreenMain(int n) {
    return '画面 $n（メイン）';
  }

  @override
  String windowMenuScreensTip(String label, int count) {
    return '$label（画面 $count 枚）';
  }

  @override
  String get windowMenuSendCad => 'Ctrl+Alt+Del を送信';

  @override
  String get windowMenuHideLike => 'この種類のウィンドウを隠す';

  @override
  String get windowMenuNoComposer => 'このウィンドウでは入力欄を使わない';

  @override
  String get windowMenuHiddenSnack => '非表示にしました。アプリ別の設定で変更できます。';

  @override
  String get windowMenuNoComposerSnack => 'このウィンドウの入力欄をオフにしました。アプリ別の設定で変更できます。';

  @override
  String get mainWindowCantOpenFolder => 'このフォルダーを開けません';

  @override
  String get overviewDocuments => 'ドキュメント';

  @override
  String docsSettingsTitle(String device) {
    return '$device のライブドキュメント';
  }

  @override
  String get docsSettingsWrite => '自分のデバイスからの編集を許可';

  @override
  String get docsSettingsWriteNote => '注釈と変更はこのコンピューターのファイルに書き込まれます。書き込む前に、必ず古いバージョンを残します。';

  @override
  String get cleanButton => '片付ける';

  @override
  String get cleanMenu => '空のターミナルを片付ける';

  @override
  String get cleanNone => '空のターミナルはありません';

  @override
  String cleanAsk(int n) {
    return '空のターミナルを $n 個閉じますか？';
  }

  @override
  String get cleanOk => '閉じる';

  @override
  String cleanDone(int n) {
    return '空のターミナルを $n 個閉じました';
  }

  @override
  String cleanSkipped(int n) {
    return '$n 個は動きがあったので残しました';
  }

  @override
  String get cleanUndo => '元に戻す';

  @override
  String cleanUndone(int n) {
    return '$n 個を戻しました';
  }

  @override
  String get cleanWhyIdle => 'シェルだけで、プログラムは一度も動いていません';

  @override
  String get cleanWhyDone => 'プログラムは終了し、シェルだけが残っています';

  @override
  String get cleanWhySaved => '接続が切れ、復元リストで待っています';

  @override
  String get cleanOld => 'このデバイスの rApp は古いため、片付けられません';
}
