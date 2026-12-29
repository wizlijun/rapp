// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'service_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class ServiceL10nJa extends ServiceL10n {
  ServiceL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get serviceBusy => '処理中です。少ししてからもう一度お試しください。';

  @override
  String get serviceJoin => '；';

  @override
  String get svcCompBadConfig => '設定に誤りがあります。いまはデフォルトで動いています。';

  @override
  String get svcCompHostBadConfig => '設定に誤りがあります。直るまでホストは動きません。';

  @override
  String get svcCompNoRules => 'ホストの設定ファイルが見つからず、自動で戻せませんでした。';

  @override
  String get svcCompFixNoRules => 'ホストのフォルダーがあるか、書き込めるかを確かめてください。または、ホストのフォルダーで rapp host init を実行してください。';

  @override
  String get svcCompPatrolFailed => 'パトロールでエラーが起きました。ホストには伝えてあります。';

  @override
  String get svcCompPatrolSlow => '今回のパトロールは終わりませんでした。ホストのファイルの読み込みが遅すぎます。';

  @override
  String get svcCompCronFailed => '定期タスクのファイル cron.json が読めないか、内容が正しくありません。定期タスクは止めています。';

  @override
  String svcCompUnknownPerms(String prog) {
    return 'rApp は $prog の権限設定を読み取れないため、確認なしで実行するかどうかを調べていません。';
  }

  @override
  String get svcCompAllowAll => '起動するプログラムが、何も確認せずに実行する設定になっています。元に戻してから起動してください。';

  @override
  String get svcCompClaudeNoSandbox => 'ホストの Claude Code はサンドボックスがオフで、自分のタスクを自分で承認できてしまいます。サンドボックスをオンにしてから起動してください';

  @override
  String svcCompFixClaudeSandbox(String file) {
    return '$file で sandbox.enabled を true にしてください（なければ追加）';
  }

  @override
  String svcCompFixClaudeSandboxOff(String file) {
    return '$file の sandbox.enabled を true にしてください';
  }

  @override
  String get svcCompFixClaudeSandboxInline => '起動コマンドの --settings で sandbox.enabled を true にしてください';

  @override
  String svcCompClaudeNoSandboxTools(String tools) {
    return 'この Linux には $tools が入っていないため、ホストの Claude Code はサンドボックスを使えず、自分のタスクを自分で承認できてしまいます。インストールしてから起動してください';
  }

  @override
  String svcCompFixInstallSandboxTools(String cmd) {
    return 'このマシンで $cmd を実行してください';
  }

  @override
  String svcCompFixDropFlag(String flag) {
    return '起動コマンドから $flag を外してください。';
  }

  @override
  String svcCompFixClaudeBypass(String file) {
    return '$file の permissions.defaultMode を bypassPermissions にしないでください。';
  }

  @override
  String svcCompFixCodexFull(String file) {
    return '$file の sandbox_mode を danger-full-access にしないでください。';
  }

  @override
  String svcCompFixDshFull(String file) {
    return '$file の defaultPreset を danger-full-access にしないでください（dsh-tui で /permission workspace-write と入力しても構いません）。';
  }

  @override
  String svcCompFixAgyUnreadable(String file) {
    return '起動コマンドの --settings が指すファイル（$file）が読めません。読めるファイルに変えてください。';
  }

  @override
  String svcCompFixAgyAlways(String file) {
    return '$file の toolPermission を always-proceed にしないでください。';
  }

  @override
  String get svcCompFixAgyInline => '起動コマンドの --settings の toolPermission を always-proceed にしないでください。';

  @override
  String get svcCompOsascript => 'ホストはキー操作であなたの代わりに「許可」を押せます。オフにすることをおすすめします。';

  @override
  String get svcCompFixOsascript => 'ホストの .claude/settings.json の permissions.deny に Bash(osascript *) を追加してください。';

  @override
  String svcCompCodexDefault(String model) {
    return 'ホストの codex ではデフォルトのモデル $model を使えません。';
  }

  @override
  String svcCompFixCodexDefault(String example) {
    return 'ホストの設定の起動コマンドでモデルを指定してください。例：codex -m $example';
  }

  @override
  String svcCompLoginAgain(String tool) {
    return 'ホストの $tool にもう一度ログインする必要があります。';
  }

  @override
  String svcCompLoginPage(String tool) {
    return 'ホストの $tool がログイン画面で止まっています。';
  }

  @override
  String get svcCompFixLoginPage => 'ホストのターミナルでログインしてください。';

  @override
  String svcCompFixLoginRun(String cmd) {
    return '$cmd を実行してください。';
  }

  @override
  String svcCompFixLoginRunOr(String cmd, String or) {
    return '$cmd を実行するか、ホストのターミナルで $or と入力してください。';
  }

  @override
  String svcCompFixLoginInside(String prog, String cmd) {
    return '$prog を起動し、その中で $cmd と入力してください。';
  }

  @override
  String get svcCompNoDir => 'ホストのフォルダーが見つかりません。';

  @override
  String get svcCompNoDesktop => 'デスクトップにログインしていないため、ターミナルのウィンドウを開けません。';

  @override
  String get svcCompAsking => 'ターミナルを操作してよいか、システムが確認しています。このコンピューターで「許可」を押してください。';

  @override
  String get svcCompNotOnScreen => 'このコンピューターの画面に出ているのは別のアカウントなので、システムが許可を確認できません。先にこのコンピューターでこのアカウントにログインしてください。';

  @override
  String get svcCompDialog => 'このコンピューターでシステムの確認が表示されています。見てください。';

  @override
  String get svcCompDenied => 'システムが rApp によるターミナルの操作を許可していません。「システム設定 › プライバシーとセキュリティ › オートメーション」でオンにしてください。';

  @override
  String get svcCompUnclear => '応答しないターミナルがあり、ホストがいるかどうか分かりません。いまは新しいターミナルを開きません。';

  @override
  String get svcCompOtherProgram => 'この名前のターミナルで別のプログラムが動いています。';

  @override
  String get svcCompSameName => 'この名前のターミナルが複数あります。';

  @override
  String get svcCompOtherHost => 'この名前のターミナルが複数あります。ホストは「ホスト」と印の付いたものだけを使い、ほかには触れていません。';

  @override
  String get svcCompLineNotEmpty => 'コマンドラインに実行されていない文字があるか、空かどうか分かりません。ホストは起動していません。';

  @override
  String get svcCompOldTerminal => 'このターミナルは古いバージョンで開かれました。閉じると新しく開き直します。';

  @override
  String get svcCompStartsFailed => '起動コマンドが 3 回続けて動きませんでした。10 分後にもう一度試します。';

  @override
  String get svcCompNoStatus => 'ホストの状態が見えません。定期タスクのメッセージはいまは送りません。';

  @override
  String get svcCompUnsentInput => 'ホストの入力欄に送られていない文字があります。定期タスクのメッセージは止めています。';

  @override
  String get svcCompTermOff => 'テキストターミナルがオンになっていません。';

  @override
  String svcCompOpenFailedMin(int n) {
    return 'ターミナルのウィンドウが開きませんでした。$n 分後にもう一度試します。';
  }

  @override
  String svcCompOpenFailedSec(int n) {
    return 'ターミナルのウィンドウが開きませんでした。$n 秒後にもう一度試します。';
  }

  @override
  String svcCompCronIgnored(int n) {
    return 'cron.json に書き方の正しくないタスクが $n 件あり、無視しました。rapp host cron かホストの設定で追加し直してください。';
  }

  @override
  String get svcHactNoAnswer => 'ホストのコンポーネントから応答がありません。';

  @override
  String get svcHactRunEnded => 'ホストのコンポーネントが再起動したため、再着任が終わりませんでした。もう一度試してください。';

  @override
  String get svcHactUnknownAct => '不明な操作です。';

  @override
  String get svcHactNewConvo => '前の会話を続けられなかったため、新しい会話を始めました。';

  @override
  String get svcHactRoundBusy => '別のパトロールが実行中です。少し待ってからもう一度試してください。';

  @override
  String get svcHactNoTerm => 'ターミナルが出てきませんでした。';

  @override
  String get svcHactNotBack => 'ターミナルが戻ってきませんでした。';

  @override
  String get svcHactEndFailed => 'ホストのターミナルを閉じられませんでした。もう一度試してください。';

  @override
  String get svcCronChanged => 'このタスクのコマンドが変更されたばかりです。もう一度確認してください。';

  @override
  String get svcCronNoRev => '承認には、確認したコマンド（rev）を付けてください。';

  @override
  String get svcCronNoId => 'タスクの id を指定してください。';

  @override
  String svcCronBadId(String id) {
    return 'id は小文字で始め、小文字・数字・- と _ だけで、40 文字までにしてください：$id';
  }

  @override
  String svcCronBadList(String err) {
    return 'タスクの一覧が正しくありません：$err';
  }

  @override
  String get svcCronNoDataDir => 'このデバイスにはデータフォルダーがないため、承認を記録できません。';

  @override
  String svcCronNoJob(String id) {
    return 'id が $id のタスクはありません。';
  }

  @override
  String get svcCronJobStopped => 'このタスクは止まっています。オンにしてから承認してください。';

  @override
  String get svcCronBusy => 'cron.json が変更されたばかりです。もう一度押してください。';

  @override
  String get svcCronBadAct => 'act には list、put、approve、reject、run のどれかを指定してください。';

  @override
  String svcNoticeRelogin(String why, String how) {
    return '$whyホストは自分ではログインできません。ホストのコンピューターで次の操作をしてください：$how';
  }

  @override
  String svcNoticeReloginOn(String device, String why, String how) {
    return '$device：$whyホストは自分ではログインできません。$device で次の操作をしてください：$how';
  }

  @override
  String svcNoticeShareAsk(String name, String rules) {
    return '$name はノートを共有する前にあなたに確認する必要があります。この設定が抜けていたので、戻しました（$rules）。';
  }

  @override
  String svcNoticeCronStopped(String name) {
    return '$name の定期タスクが止まりました。入力欄に送られていない文字があるかもしれません。見てください。';
  }

  @override
  String svcHostStuckTurn(String name, int mins, String cause) {
    return '$name はこのターンにもう $mins 分かかっています：$cause';
  }

  @override
  String svcHostStuckTurnBare(String name, int mins) {
    return '$name はこのターンにもう $mins 分かかっています';
  }

  @override
  String svcNoticeNotStarted(String name, String why) {
    return '$name は起動しませんでした：$why';
  }

  @override
  String svcCompWhyFix(String say, String fix) {
    return '$say（$fix）';
  }

  @override
  String get svcCompNameLoad => 'システムリソース';

  @override
  String get svcCompDescLoad => 'CPU・メモリ・ディスク・温度。上限に近づくと知らせます';

  @override
  String get svcCompNameAiUsage => 'AI 使用量';

  @override
  String get svcCompDescAiUsage => 'このマシンの AI サブスクリプションの残量、トークン、作業時間、コスト';

  @override
  String get svcCompNameHost => 'ホスト';

  @override
  String get svcCompDescHost => '起動後にこのコンピューターのホストを仕事に戻し、定期タスクを時間どおりに実行します';

  @override
  String get svcCompNameDocs => 'ライブドキュメント';

  @override
  String get svcCompDescDocs => 'スマートフォンで開いている文書を、このコンピューターで変更するとすぐに更新します';

  @override
  String get svcCompDocsFull => 'ディスクがいっぱいです。更新は届きますが、以前の版は残りません';

  @override
  String get svcCompDocsUnwritable => '以前の版を保存できません。更新は届きます';

  @override
  String get svcHsetSlow => 'ホストのフォルダーの読み込みに時間がかかりすぎました。少し待ってからもう一度お試しください。';

  @override
  String get svcHsetWriteSlow => '保存の確認に時間がかかりすぎました。保存されている可能性があります。更新して確認してください。';

  @override
  String get svcHsetKept => 'プロフィールがすでにあるため、変更していません。';

  @override
  String svcHsetFileBadJson(String file, String error) {
    return '$file は正しい JSON ではありません：$error';
  }

  @override
  String svcHsetFileUnreadable(String file, String error) {
    return '$file を読み込めません：$error';
  }

  @override
  String get svcHsetAvatarNotBase64 => 'アバターが base64 ではありません。';

  @override
  String get svcHsetSetNotObject => '変更内容は JSON オブジェクトにしてください。';

  @override
  String get svcHsetSoulAlone => 'ソウル・マトリクスは単独で保存してください。';

  @override
  String get svcHsetLevelsNotObject => 'levels はオブジェクトにしてください。';

  @override
  String svcHsetLevelRange(String key) {
    return '$key は 1 から 5 の整数にしてください。';
  }

  @override
  String get svcHsetNoDir => 'ホストのフォルダーがまだありません。';

  @override
  String get svcHsetModelsAlone => 'モデルの方針は単独で保存してください。';

  @override
  String get svcHsetRowsNotList => 'rows はリストにしてください。';

  @override
  String get svcHsetUsesNotText => 'uses はテキストにしてください。';

  @override
  String svcHsetFlagNotBool(String key) {
    return '$key は true か false にしてください。';
  }

  @override
  String get svcHsetScopeAlone => '担当範囲は単独で保存してください。';

  @override
  String get svcHsetScopeNotText => '担当範囲はテキストにしてください。';

  @override
  String get svcHsetProgramRule => 'プログラム名に使えるのは英字、数字、.、_、- だけです（例：gemini）。';

  @override
  String get svcHsetToolProgramRule => 'AI ツールのプログラム名に使えるのは英字、数字、.、_、- だけです（例：gemini）。';

  @override
  String get svcHsetDirNotFull => 'フォルダーはフルパスで入力してください。';

  @override
  String svcHsetNameRule(String max) {
    return '名前を $max 文字以内で入力してください。';
  }

  @override
  String get svcHsetSinceRequired => '入社日を入力してください。';

  @override
  String svcHsetMkdirFailed(String error) {
    return 'フォルダーを作成できません：$error';
  }

  @override
  String svcHsetFileChanged(String file) {
    return '$file が変更されたばかりです。もう一度着任してください。';
  }

  @override
  String get svcHsetNoComponent => 'このデバイスにはホストのコンポーネントがありません。';

  @override
  String get svcDiagNoData => 'このデバイスにはデータフォルダーがありません。';

  @override
  String get svcDiagBadAct => 'act は start、show、apply、log、prompt_get、prompt_set のどれかにしてください。';

  @override
  String svcDiagPromptTooLong(String kb) {
    return 'プロンプトが長すぎます（最大 $kb KB）。';
  }

  @override
  String svcDiagPromptNotWritten(String error) {
    return 'プロンプトを保存できませんでした：$error';
  }

  @override
  String get svcDiagNoFirstLine => 'dsh-tui は最初のメッセージ付きで起動できません。診断には別のツール（claude、codex、opencode、agy）を使ってください。';

  @override
  String svcDiagBadTool(String tool) {
    return 'ツール名が正しくありません：$tool。プログラム名に使えるのは英字、数字、.、_、- だけです（例：gemini）。';
  }

  @override
  String get svcDiagTooMany => '診断用のフォルダーを作成できませんでした：この 1 秒間の診断が多すぎます。';

  @override
  String svcDiagDirFailed(String error) {
    return '診断用のフォルダーを作成できませんでした：$error';
  }

  @override
  String get svcDiagTermFailed => 'ターミナルを開けませんでした。';

  @override
  String get svcDiagChanged => '対策案が変更されたばかりです。もう一度確認してください。';

  @override
  String get svcDiagDone => 'この対策案は実行済みです。';

  @override
  String get svcDiagNoHost => 'このコンピューターにはホストがないため、止められる定期タスクはありません。';

  @override
  String get svcDiagAdviceOnly => 'これは提案です。rApp が代わりに実行することはありません。';

  @override
  String get svcDiagNotOurs => 'rApp はこの種類の対策案を実行しません。';

  @override
  String get svcDiagAllStopped => 'これらはすべて停止済みです。';

  @override
  String get svcDiagBadRun => '診断番号が正しくありません。';

  @override
  String svcDiagNoJobs(String jobs) {
    return 'ホストにこの定期タスクはありません：$jobs';
  }

  @override
  String svcDiagNoRun(String run) {
    return 'この診断はありません：$run';
  }

  @override
  String svcDiagPlansBadJson(String error) {
    return 'plans.json は正しい JSON ではありません：$error';
  }

  @override
  String get svcDiagPlansNoList => 'plans.json に plans のリストがありません。';

  @override
  String svcDiagJobsCount(String max) {
    return '止めるタスクの id を 1〜$max 個書いてください。';
  }

  @override
  String svcDiagBadJobId(String id) {
    return 'タスクの id が正しくありません：$id';
  }

  @override
  String svcDiagJobsUnreadable(String error) {
    return 'ホストの定期タスクを読み込めません：$error';
  }

  @override
  String svcDiagSkipStopped(String jobs) {
    return '停止済みのものはスキップします：$jobs';
  }

  @override
  String svcDiagFileUnreadable(String file, String error) {
    return '$file を読み込めません：$error';
  }

  @override
  String svcDiagNotPlain(String file) {
    return '$file は通常のファイルではありません。';
  }

  @override
  String svcDiagFileTooBig(String file, String kb) {
    return '$file が大きすぎます（$kb KB 超）。';
  }

  @override
  String get svcDiagPlansNotWritten => '対策案はまだ書かれていません。';

  @override
  String svcDiagNoPlan(String n) {
    return '対策案 $n はありません。';
  }

  @override
  String get svcDiagCannotRun => 'この対策案は実行できません。';

  @override
  String get svcDiagCronChanged => 'cron.json が変更されたばかりです。もう一度お試しください。';

  @override
  String get svcLabelTitleOneLine => 'タイトルは 1 行にしてください。';

  @override
  String svcLabelTitleTooLong(String max) {
    return 'タイトルは $max 文字までです。';
  }

  @override
  String get svcLabelNoteControl => 'メモに表示できない文字が含まれています。';

  @override
  String svcLabelNoteTooLong(String max) {
    return 'メモは $max 文字までです。';
  }

  @override
  String svcLabelFull(String max) {
    return 'ラベルが上限の $max 件に達しています。先にいくつか元に戻してください。';
  }

  @override
  String svcLabelSaveFailed(String error) {
    return '保存できませんでした：$error';
  }

  @override
  String get svcShareSensitive => 'このポートを共有すると、このマシンからつながるネットワークも渡すことになります。';

  @override
  String get svcAiNoLinkNeeded => 'この CLI は接続不要です。';

  @override
  String svcAiSettingsUnwritable(String error) {
    return '設定ファイルに書き込めません：$error';
  }

  @override
  String get svcAiSettingsNotObject => '設定ファイルが JSON オブジェクトではありません。';

  @override
  String get svcAiSettingsBad => '設定ファイルにコメントがあるか形式が正しくないため、自動で接続できません。';

  @override
  String svcAiSettingsUnreadable(String error) {
    return '設定ファイルを読み込めません：$error';
  }

  @override
  String svcAiMkdirFailed(String error) {
    return 'フォルダーを作成できません：$error';
  }

  @override
  String get svcAiSettingsReadOnly => '設定ファイルは読み取り専用です。';

  @override
  String svcAiSettingsUndeletable(String error) {
    return '設定ファイルを削除できません：$error';
  }

  @override
  String get svcAiWaitLogin => 'ユーザーのログインを待っています。';

  @override
  String get svcAiNoHome => 'ホームフォルダーが見つかりません。';

  @override
  String get svcAiNoLoginHome => 'ログイン中のユーザーのホームフォルダーが見つかりません。';

  @override
  String get svcAiSystemNoUsage => 'サービスがシステムとして動いている間は、このデバイスでユーザーの AI 利用量をまだ読み取れません。';

  @override
  String get svcAiClaudeNoQuota => 'Claude の利用枠は未接続';

  @override
  String get svcAiAgyNoQuota => 'agy の利用枠は未接続';

  @override
  String svcCenterNotFound(String program) {
    return '$program が見つかりません。';
  }

  @override
  String get svcCenterNotStarted => '起動しませんでした。';

  @override
  String svcCenterPortTaken(String port) {
    return 'ポート $port は使用中です。';
  }

  @override
  String svcCenterPortsTaken(String from, String to) {
    return 'ポート $from–$to はすべて使用中です。';
  }

  @override
  String get svcLoadCpuBusy => 'CPU が 90% 以上のまま続いています';

  @override
  String get svcLoadGpuBusy => 'GPU が 90% 以上のまま続いています';

  @override
  String svcLoadMemLow(String pct) {
    return 'メモリの残りは $pct% です';
  }

  @override
  String get svcLoadMemPressure => 'メモリの負荷が高くなっています';

  @override
  String svcLoadMemEta(int min) {
    return '約 $min 分でメモリがなくなります';
  }

  @override
  String get svcLoadOverheat => '過熱しています。システムが速度を落としています';

  @override
  String svcLoadHotFor(int min) {
    return '高温の状態が $min 分続いています';
  }

  @override
  String svcLoadBatteryLow(String pct) {
    return 'バッテリー残り $pct%、電源につながっていません';
  }

  @override
  String svcLoadDiskEta(int min, String mount, String pct) {
    return '約 $min 分でディスクがいっぱいになります（$mount、残り $pct%）';
  }

  @override
  String svcLoadDiskEtaIn(int min, String mount, String pct, String path) {
    return '約 $min 分でディスクがいっぱいになります（$mount、残り $pct%、$path を含む）';
  }

  @override
  String svcLoadDiskLow(String gb, String mount, String pct) {
    return 'ディスクの残りは $gb GB です（$mount、残り $pct%）';
  }

  @override
  String svcLoadDiskLowIn(String gb, String mount, String pct, String path) {
    return 'ディスクの残りは $gb GB です（$mount、残り $pct%、$path を含む）';
  }

  @override
  String svcLoadInodeLow(String pct, String mount) {
    return 'inode の残りは $pct% です（$mount）';
  }

  @override
  String get svcUpdManifestNotJson => 'アップデート一覧が正しい JSON ではありません。';

  @override
  String get svcUpdManifestNoVersion => 'アップデート一覧にバージョン番号がありません。';

  @override
  String get svcUpdManifestBadVersion => 'アップデート一覧のバージョン番号を読み取れません。';

  @override
  String get svcUpdManifestBadAsset => 'アップデート一覧のパッケージ情報の形式が正しくありません。';

  @override
  String get svcUpdManifestNoUrl => 'アップデート一覧にダウンロード先がありません。';

  @override
  String get svcUpdManifestNoSha => 'アップデート一覧にチェックサムがありません。';

  @override
  String get svcUpdManifestNoSize => 'アップデート一覧にファイルサイズがありません。';

  @override
  String get svcUpdManifestNotHttps => 'ダウンロード先が https ではありません。';

  @override
  String get svcUpdManifestBadSha => 'アップデート一覧のチェックサムの形式が正しくありません。';

  @override
  String get svcUpdManifestZeroSize => 'アップデート一覧のファイルサイズが 0 です。';

  @override
  String svcUpdHttp(String status) {
    return 'アップデートサーバーが HTTP $status を返しました。';
  }

  @override
  String svcUpdCurlExit(String exit) {
    return 'ダウンロードが止まりました（curl の終了コード $exit）。';
  }

  @override
  String get svcUpdBadProxy => 'プロキシのアドレスが正しくありません。';

  @override
  String get svcUpdNoCacheDir => 'ダウンロード用のフォルダーを作れません。';

  @override
  String get svcUpdNoCurl => 'curl を実行できません。';

  @override
  String get svcUpdManifestUnreadable => 'ダウンロードしたアップデート一覧を読めません。';

  @override
  String get svcUpdNoLatestJson => '最新のリリースに latest.json がありません（404）。';

  @override
  String get svcUpdBadVersion => 'バージョン番号を読み取れません。';

  @override
  String get svcUpdNoFreeSpaceInfo => 'ディスクの空き容量を確認できません。';

  @override
  String get svcUpdNoSpace => 'ディスクの空き容量が足りません。';

  @override
  String get svcUpdOldPart => '古いダウンロードファイルを削除できません。';

  @override
  String get svcUpdWrongSize => 'ダウンロードしたファイルのサイズが違います。';

  @override
  String get svcUpdDownloadUnreadable => 'ダウンロードしたファイルを読めません。';

  @override
  String get svcUpdWrongSha => 'ダウンロードしたファイルのチェックサムが一致しません。';

  @override
  String get svcUpdRenameFailed => 'ダウンロードは完了しましたが、ファイル名を変更できませんでした。';

  @override
  String get svcUpdOldUnzipDir => '以前に展開したフォルダーを削除できません。';

  @override
  String get svcUpdNoDitto => 'ditto を実行できません。';

  @override
  String svcUpdUnzipFailed(String exit) {
    return '展開に失敗しました（ditto の終了コード $exit）。';
  }

  @override
  String get svcUpdNoAppInZip => 'パッケージに rapp.app がありません。';

  @override
  String get svcUpdNewVersionUnreadable => '新しいバージョンの番号を読めません。';

  @override
  String svcUpdZipVersion(String got, String want) {
    return 'パッケージのバージョンは $want ではなく $got です。';
  }

  @override
  String get svcUpdNoCodesign => 'codesign を実行できません。';

  @override
  String get svcUpdBadSignature => '署名の確認に失敗しました。';

  @override
  String get svcUpdBadLocation => 'rApp のインストール先が正しくありません。';

  @override
  String get svcUpdStagingStuck => '前回残った .rapp-new.app を削除できません。';

  @override
  String get svcUpdCannotMoveNew => '新しいバージョンを移動できません。';

  @override
  String get svcUpdLeftOldPrevious => '以前の旧バージョンは previous/.rapp-old.backup に残っています。';

  @override
  String get svcUpdLeftNew => 'インストールするバージョンは .rapp-new.app に残っています。';

  @override
  String get svcUpdPreviousStuck => 'previous の古いバージョンを削除できません。';

  @override
  String get svcUpdCurrentPartial => '現在のバージョンを最後まで移動できませんでした。完全なコピーは previous にあります。';

  @override
  String get svcUpdCannotMoveCurrent => '現在のバージョンを移動できません。';

  @override
  String get svcUpdSwapRestored => '新しいバージョンに切り替えられませんでした。元に戻しました。';

  @override
  String get svcUpdSwapLeftPrevious => '新しいバージョンに切り替えられませんでした。現在のバージョンは previous にあります。';

  @override
  String get svcUpdSwapCopiedBack => '新しいバージョンに切り替えられませんでした。previous からコピーして元に戻しました。';

  @override
  String get svcUpdVersionInvalid => 'バージョン番号が正しくありません。';

  @override
  String get svcUpdSameVersion => 'すでにこのバージョンです。';

  @override
  String svcUpdNoUnpackDir(String error) {
    return '展開用のフォルダーを作れません：$error';
  }

  @override
  String get svcUpdCannotUnpack => 'ダウンロードしたパッケージを展開できません。';

  @override
  String get svcUpdUnpackDirUnreadable => '展開用のフォルダーを読めません。';

  @override
  String get svcUpdPackageWrongDir => 'パッケージの中のフォルダーが違います。';

  @override
  String svcUpdPackageMissing(String name) {
    return 'パッケージに $name がありません。';
  }

  @override
  String get svcUpdNewServiceFails => '新しいバージョンのサービスが起動しません。';

  @override
  String get svcUpdNewServiceVersion => '新しいバージョンのサービスが違うバージョン番号を返しました。';

  @override
  String svcUpdCannotPlace(String path, String error) {
    return '$path に配置できません：$error';
  }

  @override
  String svcUpdNotUnpacked(String version) {
    return '$version はまだ展開されていません。';
  }

  @override
  String svcUpdCannotPoint(String link, String error) {
    return '$link を変更できません：$error';
  }

  @override
  String get svcNoPrevious => '前のバージョンがありません。';

  @override
  String get svcUpdPreviousGone => '前のバージョンのプログラムがなくなっています。';

  @override
  String get svcUpdNoTempDir => '一時フォルダーを作れません。';

  @override
  String get svcUpdNoTar => 'tar を実行できません。';

  @override
  String svcUpdUntarFailed(String exit) {
    return '展開に失敗しました（終了コード $exit）。';
  }

  @override
  String svcUpdPkgMissing(String name) {
    return 'アップデートパッケージに $name がありません。';
  }

  @override
  String get svcUpdPkgVersionMismatch => 'パッケージのバージョン番号が一致しません。';

  @override
  String get svcUpdSumsBadLine => 'FILES.sha256 の形式が正しくありません。';

  @override
  String get svcUpdSumsBadHash => 'FILES.sha256 のチェックサムの形式が正しくありません。';

  @override
  String get svcUpdSumsBadPath => 'FILES.sha256 に使えないパスがあります。';

  @override
  String get svcUpdSumsUnreadableFile => 'FILES.sha256 にあるファイルを読めません。';

  @override
  String get svcUpdPkgCheckFailed => 'アップデートパッケージのファイルのチェックサムが一致しません。';

  @override
  String get svcUpdSumsEmpty => 'FILES.sha256 が空です。';

  @override
  String svcUpdSumsMissing(String name) {
    return 'FILES.sha256 に $name が含まれていません。';
  }

  @override
  String get svcUpdMarkFailed => '展開完了の印を書き込めません。';

  @override
  String get svcUpdMoveVersionDir => 'バージョンのフォルダーを移動できません。';

  @override
  String get svcUpdNoPlatformPkg => 'latest.json にこのプラットフォーム用のパッケージがありません。';

  @override
  String get svcUpdManifestChanged => 'latest.json のバージョンが変わりました。次回もう一度試します。';

  @override
  String get svcManualInstall => '新しいバージョンは署名が今と違います。リリースページから手動でインストールしてください。';

  @override
  String svcUpdCmdFailed(String what) {
    return '$what に失敗しました。';
  }

  @override
  String get svcUpdNoPipe => 'rapp-svc のパイプが見つかりません。';

  @override
  String get svcUpdLeftover => '前回のアップデートでファイルが残っています。rapp.app と同じフォルダーの .rapp-new.app、または previous の .rapp-old.backup / .rapp-old.app を手動で削除してください。';

  @override
  String get svcStillOpen => 'rApp がまだ開いています。';

  @override
  String get svcNotLaunchd => 'サービスがシステムから起動されていません。リリースページから pkg を手動でインストールしてください。';

  @override
  String get svcNeedsAdmin => '今回は管理者パスワードが必要です。';

  @override
  String get svcUpdBadUrl => 'アップデートのアドレスが正しくありません。';

  @override
  String get svcNothingToInstall => 'インストールできる新しいバージョンはありません。';

  @override
  String get svcUpdTakeOverFailed => '新しいバージョンが起動しなかったため、前のバージョンに戻しました。';

  @override
  String get svcNotOwner => 'アップデートは rApp をインストールしたアカウントが行います。';

  @override
  String get svcUpdUpgrading => '接続先はアップデート中です。少ししてから接続し直してください。';

  @override
  String svcUpdRestartVersion(String now, String want) {
    return '再起動後のバージョンは $want ではなく $now です。';
  }

  @override
  String svcUpdRestartUnknown(String want) {
    return '再起動後のバージョンが $want ではなく不明です。';
  }

  @override
  String svcUpdTaskCrashed(String what) {
    return '$what の処理が異常終了しました。';
  }

  @override
  String svcUpdNotAnswering(String name) {
    return '$name が応答しません。';
  }

  @override
  String get svcUpdDownloadFailed => 'ダウンロードに失敗しました。';

  @override
  String get svcUpdDownloadTimeout => 'ダウンロードがタイムアウトしました。';

  @override
  String get svcUpdNoPs => '実行中のプログラムの一覧を読めません。';

  @override
  String get svcUpdPreviousVersionUnreadable => '前のバージョンの番号を読めません。';

  @override
  String get svcNeedsConfirm => '確認が必要です。';

  @override
  String get svcUpdDaemonUnreachable => 'rapp-daemon に接続できません。';

  @override
  String get svcUpdDaemonSend => 'rapp-daemon に要求を送れません。';

  @override
  String get svcUpdDaemonSilent => 'rapp-daemon から応答がありません。';

  @override
  String get svcUpdDaemonPartial => 'rapp-daemon の応答が途中で切れました。';

  @override
  String get svcUpdDaemonGarbled => 'rapp-daemon の応答を読み取れません。';

  @override
  String get svcUpdNotDownloaded => '新しいバージョンのダウンロードがまだ終わっていません。';

  @override
  String svcUpdCannotMakeDir(String path, String error) {
    return '$path を作れません：$error';
  }

  @override
  String get svcUpdNoMacPkg => 'アップデートサーバーにこの Mac 用のパッケージがありません。';

  @override
  String svcUpdFeedVersion(String got, String want) {
    return 'アップデートサーバーが今出しているのは $want ではなく $got です。';
  }

  @override
  String get svcUpdNewVersionMismatch => '新しいバージョンの番号が一致しません。';

  @override
  String get svcUpdNoPermissionApps => '/Applications の rapp.app を置き換える権限がありません。';

  @override
  String svcUpdDirNotDir(String path) {
    return '$path はフォルダーではない（シンボリックリンクの可能性があります）ため、使いません。';
  }

  @override
  String svcUpdDirOwner(String path, String uid) {
    return '$path の所有者は uid $uid のため、使いません。';
  }

  @override
  String svcUpdDirWritable(String path) {
    return '$path はほかのユーザーが書き込めるため、使いません。';
  }

  @override
  String get svcUpdSignatureMismatch => '署名が一致しません。';

  @override
  String get svcUpdNoWindowsPkg => 'アップデート一覧に Windows 版がありません。';

  @override
  String svcUpdHostFailed(String version, String why) {
    return 'このデバイスは $version にアップグレードできませんでした：$why';
  }

  @override
  String get svcUpdHostNotYet => '公開から 1 日たっても、まだインストールされていません';

  @override
  String get svcUpdHostNewSignature => '新しいバージョンの署名が以前と違うため、インストールしていません。インストールするには、rApp の「アップデート」で「それでもインストール」を押すか、rapp update --yes を実行してください';

  @override
  String svcUpdHostAutoOff(String version) {
    return '新しいバージョン $version があります。「自動アップデート」がオフです。アップデートするには rapp update を実行してください';
  }

  @override
  String svcUpdClockWrong(String dir, String amount, String os) {
    String _temp0 = intl.Intl.selectLogic(
      dir,
      {
        'slow': 'このコンピュータの時計が約 $amount遅れているため、新しいバージョンの署名が未来の日時に見えます',
        'fast': 'このコンピュータの時計が約 $amount進んでいるため、新しいバージョンの署名の日時が合いません',
        'other': 'このコンピュータの時計が正しくないため、新しいバージョンの署名が未来の日時に見えます',
      },
    );
    String _temp1 = intl.Intl.selectLogic(
      os,
      {
        'win': '設定 › 時刻と言語 › 日付と時刻',
        'linux': 'このマシンで sudo timedatectl set-ntp true を実行',
        'other': 'システム設定 › 一般 › 日付と時刻',
      },
    );
    return '$_temp0。そのためインストールしていません。時刻を自動で設定するようにしてください（$_temp1）。時刻が正しくなれば、rApp が自動でインストールします。';
  }

  @override
  String svcUpdClockHours(int n) {
    return '$n 時間';
  }

  @override
  String svcUpdClockMinutes(int n) {
    return '$n 分';
  }

  @override
  String svcGateSays(String who, String act) {
    return '$who が$actをしようとしています';
  }

  @override
  String svcGateSaysIn(String who, String project, String act) {
    return '$who が $project で$actをしようとしています';
  }

  @override
  String svcGateSaysWhy(String says, String why) {
    return '$says。$why';
  }

  @override
  String get svcGateWhoHost => 'ホスト';

  @override
  String get svcGateHalfJoin => '。';

  @override
  String svcGateObjsTwo(String a, String b) {
    return '$a、$b';
  }

  @override
  String svcGateObjsMany(String a, String b, String n) {
    return '$a、$b など $n 件';
  }

  @override
  String svcGateActDelete(String objs) {
    return '$objs の削除';
  }

  @override
  String get svcGateActDeleteFiles => 'ファイルの削除';

  @override
  String get svcGateActDeleteFolders => 'フォルダーの削除';

  @override
  String svcGateActPushTo(String to) {
    return '$to への変更のプッシュ';
  }

  @override
  String get svcGateActPush => '変更のプッシュ';

  @override
  String get svcGateActCommit => '変更のコミット';

  @override
  String get svcGateActClean => '追跡していないファイルの削除';

  @override
  String get svcGateActReset => '変更のリセット';

  @override
  String get svcGateActInstall => '依存関係のインストール';

  @override
  String get svcGateActPublish => 'パッケージの公開';

  @override
  String get svcGateActMergePr => 'PR のマージ';

  @override
  String get svcGateActRelease => 'リリースの公開';

  @override
  String svcGateActMove(String from, String to) {
    return '$from から $to への移動';
  }

  @override
  String svcGateActCopy(String from, String to) {
    return '$from から $to へのコピー';
  }

  @override
  String svcGateActMake(String objs) {
    return '$objs の作成';
  }

  @override
  String svcGateActChange(String objs) {
    return '$objs の変更';
  }

  @override
  String get svcGateActChangeFiles => 'ファイルの変更';

  @override
  String svcGateActOpen(String app) {
    return '$app の起動';
  }

  @override
  String svcGateActSendTo(String host) {
    return '$host へのリクエスト送信';
  }

  @override
  String get svcGateActSend => 'リクエストの送信';

  @override
  String svcGateActVisit(String host) {
    return '$host へのアクセス';
  }

  @override
  String get svcGateActVisitAny => 'Web サイトへのアクセス';

  @override
  String get svcGateActLook => 'ファイルと状態の確認';

  @override
  String get svcGateActUnknown => 'rApp が読み取れないコマンドの実行';

  @override
  String get svcGateActSeveral => 'いくつかの作業';

  @override
  String get svcGateActAsked => '常に確認が必要な操作';

  @override
  String svcGateActRun(String kind) {
    return '$kind の実行';
  }

  @override
  String get svcGateHalfGone => '削除すると元に戻せません';

  @override
  String get svcGateHalfMoney => 'お金がかかります';

  @override
  String get svcGateHalfPublish => 'あなたの名前で外部に送られます';

  @override
  String get svcGateHalfSecurity => 'セキュリティ設定が変わります';

  @override
  String get svcGateHalfPush => 'プッシュすると取り消せません';

  @override
  String get svcGateHalfPublishPkg => '公開すると取り消せません';

  @override
  String get svcGateHalfMerge => 'マージを取り消すには別の操作が必要です';

  @override
  String get svcGateHalfRelease => '公開するとすぐにほかの人に見えます';

  @override
  String get svcGateHalfRequest => '送ったリクエストは取り消せません';

  @override
  String get svcGateHalfReadFirst => 'コマンドを読んでから答えてください';

  @override
  String svcGateHeadAppUse(String who) {
    return '$who が別の場所のアプリを使おうとしています';
  }

  @override
  String svcGateHeadRiskOff(String name) {
    return '外部リスクを解除：$name';
  }

  @override
  String svcGateHeadAdopt(String name) {
    return 'ホストに任せる：$name';
  }

  @override
  String svcGateAskSend(String who, String device, String app, String chat) {
    return '$who が $device の $app（会話「$chat」）にメッセージを送ろうとしています';
  }

  @override
  String svcGateAskSendHost(String device, String app, String chat) {
    return 'ホストが $device の $app（会話「$chat」）にメッセージを送ろうとしています';
  }

  @override
  String svcGateAskSendSome(String device, String app, String chat) {
    return 'ターミナルが $device の $app（会話「$chat」）にメッセージを送ろうとしています';
  }

  @override
  String svcGateTextRiskOff(String who, String name) {
    return '$who が「$name」の外部リスクの印を外そうとしています';
  }

  @override
  String svcGateTextRiskOffSome(String name) {
    return 'rApp のターミナルの外のプログラムが「$name」の外部リスクの印を外そうとしています';
  }

  @override
  String svcGateTextAdoptHost(String name) {
    return 'ホストが「$name」を引き継ごうとしています';
  }

  @override
  String svcGateTextAdopt(String who, String name) {
    return '$who が「$name」をホストに任せようとしています';
  }

  @override
  String svcGateTextAdoptSome(String name) {
    return 'rApp のターミナルの外のプログラムが「$name」をホストに任せようとしています';
  }

  @override
  String get svcGateByNoTerm => 'rApp のターミナルの外のプログラム';

  @override
  String get svcGateByRestart => '自動で開き直し';

  @override
  String get svcGateNoteRestart => '常駐ターミナルが開き直されたので、元のコマンドをもう一度実行しようとしています';

  @override
  String get svcGateNoteRestartAdopted => 'ホストに任せたターミナルが開き直されたので、元のコマンドをもう一度実行しようとしています';

  @override
  String get svcGateAllowUse => '使用を許可';

  @override
  String get svcGateAllowSend => '送信を許可';

  @override
  String get svcGateAllowOff => '解除を許可';

  @override
  String get svcGateAllowOn => '任せることを許可';

  @override
  String get svcGateNeverDelete => '取り消せない削除や変更';

  @override
  String get svcGateNeverMoney => 'お金を使うこと';

  @override
  String get svcGateNeverPublish => 'あなたの名前で外部に出すこと';

  @override
  String get svcGateNeverSecurity => 'セキュリティ設定の変更';

  @override
  String get svcAdoptHost => 'これはホスト自身です';

  @override
  String get svcAdoptCrew => 'もともとホストが管理しています';

  @override
  String get svcAdoptRisk => '外部リスクの印があるターミナルはホストに任せられません';

  @override
  String get svcAdoptFar => '別のコンピューターから開かれたものです';

  @override
  String get svcAdoptOld => 'このターミナルは古いため、再起動すると戻せません';

  @override
  String get svcLockNoId => 'このデバイスにはまだデバイス ID がありません。';

  @override
  String get svcLockStaysPublic => 'このコンピュータは自分のものではない設定です。先にパスワードを設定してから、設定で変更してください。';

  @override
  String get svcLockAlreadySet => 'アプリロックはすでに設定されています。';

  @override
  String get svcLockPinLength => 'パスワードは 4〜20 文字にしてください。';

  @override
  String get svcLockNeedsPin => 'パスワードが必要です。';

  @override
  String get svcLockShortPin => 'この短さのパスワードは推測されやすいです。';

  @override
  String svcWipeNoMarker(String error) {
    return '消去の記録を書けませんでした。中断されると続きから消去できません：$error';
  }

  @override
  String svcWipeNotDeleted(String path, String error) {
    return '$path を削除できませんでした：$error';
  }

  @override
  String svcWipeMarkerUnreadable(String path, String error) {
    return '消去の記録 $path を読めません：$error';
  }

  @override
  String svcWipeMarkerBroken(String path) {
    return '消去の記録 $path が壊れているため、続きから消去できません。';
  }

  @override
  String get svcAiBothNoQuota => 'Claude と agy の利用枠は未接続';

  @override
  String svcMazeAwakeLoad(int n) {
    return 'コンピューターの余力が $n しかありません';
  }

  @override
  String svcMazeAwakeSub(int pct) {
    return 'サブスクの残りが $pct% だけです';
  }

  @override
  String get svcMazeAwakeQuota => '今日の枠を使い切りました';

  @override
  String svcMazeAwakeTerms(int n) {
    return '$n 個のターミナルが作業中です';
  }

  @override
  String get svcMazeAwakeCenter => 'センターサービスを読めません';

  @override
  String get svcCompDocsKeptFull => '古いバージョンが 500 MB に達しました。新しい変更は受け付けません。';
}
