; rApp Windows Installer (Inno Setup 6.4.3)
; Spec: docs/superpowers/specs/2026-11-26-rapp-windows-design.md §12.1, §12.4, §7.7
;
; Architectural boundary (§18.1 #6): this script ONLY unpacks app-<version>\,
; shows the wizard pages, and calls rapp-svc.exe (install / claim-owner / take-over / uninstall).
; It performs ZERO system configuration changes directly.

#ifndef AppVersion
  #define AppVersion "0.15.74"
#endif
#ifndef StageAppDir
  #define StageAppDir "..\..\.build\windows-stage\app-" + AppVersion
#endif
#ifndef OutDir
  #define OutDir "..\..\.build\windows-dist"
#endif
#ifndef Signed
  #define Signed "false"
#endif

[Setup]
AppId={{A9C5F7D2-8B1E-4E6A-9D3C-7F2E1A8B4C6D}}
AppName=rApp
AppVersion={#AppVersion}
AppPublisher=rApp
DefaultDirName={autopf}\rapp
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=no
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=commandline
UsePreviousPrivileges=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.20348
CloseApplications=no
RestartIfNeededByRun=no
Uninstallable=yes
Compression=lzma2
SolidCompression=yes
OutputDir={#OutDir}
OutputBaseFilename=rapp-{#AppVersion}-windows-x64-setup
WizardStyle=modern
LanguageDetectionMethod=uilanguage
ShowLanguageDialog=auto
DisableWelcomePage=no
UsePreviousAppDir=no

[Languages]
; English first: it is the default when the system UI language matches none of the three.
; Chinese has no official Inno .isl (ChineseSimplified.isl is only in Inno's "Unofficial" folder and is
; not shipped with Inno 6.4.3), so zh keeps Default.isl like before: the wizard's own buttons stay in
; English and our own text below is in Chinese. [LangOptions] gives it its own name and ID so the
; language dialog and system-language detection can tell it apart from English.
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "zh"; MessagesFile: "compiler:Default.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"

[LangOptions]
zh.LanguageName=简体中文
zh.LanguageID=$0804
zh.LanguageCodePage=0

[Messages]
en.WelcomeLabel1=Welcome to rApp {#AppVersion} Setup
zh.WelcomeLabel1=欢迎安装 rApp {#AppVersion}
ja.WelcomeLabel1=rApp {#AppVersion} のセットアップへようこそ
#if Signed == "true"
en.WelcomeLabel2=This will install rApp {#AppVersion} on this computer.%n%nInstalling won't close text terminals that are running, and you won't need to restart.
zh.WelcomeLabel2=安装程序将把 rApp {#AppVersion} 安装到此计算机。%n%n安装不会结束正在运行的文本终端，也不要求重启电脑。
ja.WelcomeLabel2=rApp {#AppVersion} をこのコンピューターにインストールします。%n%n実行中のテキストターミナルは終了しません。再起動も必要ありません。
#else
en.WelcomeLabel2=This will install rApp {#AppVersion} on this computer.%n%nNote: this installer isn't signed yet, so Windows may show a security warning when you download it or run it for the first time.%n%nInstalling won't close text terminals that are running, and you won't need to restart.
zh.WelcomeLabel2=安装程序将把 rApp {#AppVersion} 安装到此计算机。%n%n提示：当前安装包未签名，下载和首次运行时系统可能弹出安全警告。%n%n安装不会结束正在运行的文本终端，也不要求重启电脑。
ja.WelcomeLabel2=rApp {#AppVersion} をこのコンピューターにインストールします。%n%n注意：このインストーラーはまだ署名されていません。ダウンロード時や初回の実行時に、Windows がセキュリティの警告を出すことがあります。%n%n実行中のテキストターミナルは終了しません。再起動も必要ありません。
#endif

[CustomMessages]
; Japanese lines are a first translation, waiting for a native speaker's review.
; Each line of a multi-line box is its own key; code joins them with #13#10.
en.OpenRApp=Open rApp
zh.OpenRApp=打开 rApp
ja.OpenRApp=rApp を開く

en.ErrNeedWin11=rApp needs Windows 11 or Windows Server 2022 or later.
zh.ErrNeedWin11=需要 Windows 11 或 Windows Server 2022 及以上。
ja.ErrNeedWin11=Windows 11 または Windows Server 2022 以降が必要です。
en.ErrNoDesktop=This server has no desktop. rApp doesn't support it.
zh.ErrNoDesktop=这台服务器没有桌面，rApp 不支持。
ja.ErrNoDesktop=このサーバーにはデスクトップがありません。rApp は対応していません。
en.ErrSystemNeedsAdmin=Installing with the system service needs administrator rights.
zh.ErrSystemNeedsAdmin=带系统服务方式需要管理员权限。
ja.ErrSystemNeedsAdmin=システムサービス付きでインストールするには管理者権限が必要です。
en.ErrSilentNeedsOwner=A silent install with the system service needs /OWNER=<account> to name the device owner.
zh.ErrSilentNeedsOwner=静默安装带系统服务时要用 /OWNER=<账户> 指定机主
ja.ErrSilentNeedsOwner=システムサービス付きのサイレントインストールでは、/OWNER=<アカウント> で持ち主を指定してください。

en.ModePageTitle=Install type and system changes
zh.ModePageTitle=安装方式与系统改动说明
ja.ModePageTitle=インストール方法とシステムの変更
en.ModePageDesc=Check how rApp will be installed, and which system settings it changes and later restores.
zh.ModePageDesc=请确认本次安装方式以及它会改动和还原的系统设置
ja.ModePageDesc=インストール方法と、変更して後で元に戻すシステム設定を確認してください。
; %1 = install folder
en.ModeHeadingSystem=Install type: for all users (with system service, recommended). Install folder: %1
zh.ModeHeadingSystem=当前方式：为所有用户安装（带系统服务，推荐） — 安装目录固定为 %1
ja.ModeHeadingSystem=インストール方法：すべてのユーザー（システムサービス付き、推奨）。インストール先：%1
en.ModeHeadingUser=Install type: just for me. Install folder: %1
zh.ModeHeadingUser=当前方式：只为我安装 — 安装目录固定为 %1
ja.ModeHeadingUser=インストール方法：自分だけ。インストール先：%1

en.SysTitle=[With system service (recommended)]
zh.SysTitle=【带系统服务（推荐）】
ja.SysTitle=【システムサービス付き（推奨）】
en.SysIntro=Needs administrator rights. Starts when the computer starts. Lets you sign in remotely before login, unlock the lock screen, and answer UAC prompts.
zh.SysIntro=需要管理员权限；开机自动运行，支持登录前远程登录、锁屏解锁和 UAC 提示操作。
ja.SysIntro=管理者権限が必要です。PC の起動時に自動で動きます。ログイン前のリモートログイン、ロック画面の解除、UAC の確認への操作ができます。
en.SysCostTitle=What it costs in security, plainly:
zh.SysCostTitle=安全上的代价（明说）：
ja.SysCostTitle=セキュリティ上の代償（はっきり書きます）：
en.SysCost1=1. One more always-running process with system rights (SYSTEM), so login, the lock screen and UAC work.
zh.SysCost1=1. 多了一个常驻的系统权限进程（SYSTEM，用于登录前、锁屏和 UAC 能用）。
ja.SysCost1=1. システム権限（SYSTEM）で常に動くプロセスが 1 つ増えます。ログイン前、ロック画面、UAC で使うためです。
en.SysCost2=2. With the system service installed, any program that can run code as the device owner can in effect answer UAC prompts too.
zh.SysCost2=2. 装了系统服务以后，能以机主身份运行代码的程序，实际上也能操作 UAC 提示。
ja.SysCost2=2. システムサービスを入れると、持ち主としてコードを実行できるプログラムは、実質的に UAC の確認も操作できます。
en.SysCost3=3. Before login, the process facing the network runs as SYSTEM (it can only show the whole desktop).
zh.SysCost3=3. 登录前，对着网络的那个进程是 SYSTEM 身份（能力限制在整桌面一项）。
ja.SysCost3=3. ログイン前、ネットワークに面したプロセスは SYSTEM として動きます（できるのはデスクトップ全体の表示だけです）。
en.SysCost4=4. The Ctrl+Alt+Del system policy is turned on (uninstalling puts it back the way it was).
zh.SysCost4=4. Ctrl+Alt+Del 的系统策略会被打开（卸载时还原为安装前的状态）。
ja.SysCost4=4. Ctrl+Alt+Del のシステムポリシーが有効になります（アンインストールすると元に戻ります）。
en.SysCost5=5. To skip the system service, run the installer from the command line with /CURRENTUSER (no administrator rights needed; rApp only runs after login and can't get past the lock screen, the login screen or UAC).
zh.SysCost5=5. 如需不装系统服务，可在命令行带 /CURRENTUSER 运行安装包（无需管理员；登录后才在，不能过锁屏、登录界面和 UAC）。
ja.SysCost5=5. システムサービスを入れない場合は、コマンドラインで /CURRENTUSER を付けてインストーラーを実行してください（管理者権限は不要。ログイン後だけ動き、ロック画面、ログイン画面、UAC は越えられません）。
en.SysChangesTitle=System settings this install changes (uninstalling restores all of them):
zh.SysChangesTitle=本次会改动的系统设置（卸载时全部还原）：
ja.SysChangesTitle=今回変更するシステム設定（アンインストールですべて元に戻ります）：
en.SysChange1=- Install folder and program files (only administrators and SYSTEM can write to them)
zh.SysChange1=- 安装目录与程序文件（仅管理员和 SYSTEM 可写）
ja.SysChange1=- インストール先フォルダーとプログラムファイル（書き込めるのは管理者と SYSTEM だけ）
en.SysChange2=- Windows service rapp (starts with Windows, runs as SYSTEM, restarts if it fails)
zh.SysChange2=- Windows 服务 rapp（开机自动启动、SYSTEM 身份、失败自动重启）
ja.SysChange2=- Windows サービス rapp（起動時に自動開始、SYSTEM として実行、失敗時は自動で再起動）
en.SysChange3=- Settings for the device owner, the install type and an optional update address
zh.SysChange3=- 机主、方式和可选升级地址设置
ja.SysChange3=- 持ち主、インストール方法、任意のアップデート先の設定
en.SysChange4=- The bin folder in the install folder, added to the system PATH
zh.SysChange4=- 系统 PATH 追加安装目录下的 bin
ja.SysChange4=- システムの PATH にインストール先の bin を追加
en.SysChange5=- A Start menu shortcut rApp for all users
zh.SysChange5=- 所有用户的开始菜单快捷方式 rApp
ja.SysChange5=- すべてのユーザーのスタートメニューにショートカット rApp
en.SysChange6=- A firewall inbound rule (UDP 22028, rapp-service.exe only)
zh.SysChange6=- 防火墙入站规则（UDP 22028，仅限 rapp-service.exe）
ja.SysChange6=- ファイアウォールの受信の規則（UDP 22028、rapp-service.exe のみ）
en.SysChange7=- The system SAS policy, and the ProgramData\rapp folder for logs and the update cache
zh.SysChange7=- 系统 SAS 策略与 ProgramData\rapp 日志和升级缓存目录
ja.SysChange7=- システムの SAS ポリシーと、ログとアップデートのキャッシュ用の ProgramData\rapp フォルダー

en.UserTitle=[Just for me]
zh.UserTitle=【只为我安装】
ja.UserTitle=【自分だけにインストール】
en.UserIntro1=No administrator rights needed. Starts after you log in, for your account only.
zh.UserIntro1=无需管理员权限；登录后自动启动，仅对当前用户生效。
ja.UserIntro1=管理者権限は不要です。ログイン後に自動で起動し、今のユーザーにだけ効きます。
en.UserIntro2=You can't connect remotely before login, unlock the lock screen remotely, or use the UAC secure desktop.
zh.UserIntro2=不支持登录前远程连接、锁屏远程解锁和 UAC 安全桌面操作。
ja.UserIntro2=ログイン前のリモート接続、ロック画面のリモート解除、UAC のセキュリティで保護されたデスクトップの操作はできません。
en.UserChangesTitle=Settings for your account this install changes (uninstalling restores all of them):
zh.UserChangesTitle=本次会改动的当前用户设置（卸载时全部还原）：
ja.UserChangesTitle=今回変更する今のユーザーの設定（アンインストールですべて元に戻ります）：
en.UserChange1=- Install folder and program files for your account
zh.UserChange1=- 当前用户安装目录与程序文件
ja.UserChange1=- 今のユーザーのインストール先フォルダーとプログラムファイル
en.UserChange2=- A startup item rapp that runs when you log in
zh.UserChange2=- 当前用户登录自启动项 rapp
ja.UserChange2=- ログイン時に起動するスタートアップ項目 rapp
en.UserChange3=- The bin folder in the install folder, added to your PATH
zh.UserChange3=- 当前用户 PATH 追加安装目录下的 bin
ja.UserChange3=- 今のユーザーの PATH にインストール先の bin を追加
en.UserChange4=- A Start menu shortcut rApp for your account
zh.UserChange4=- 当前用户的开始菜单快捷方式 rApp
ja.UserChange4=- 今のユーザーのスタートメニューにショートカット rApp
en.UserChange5=- A local update cache folder (LOCALAPPDATA\rapp\update)
zh.UserChange5=- 本地升级缓存目录（LOCALAPPDATA\rapp\update）
ja.UserChange5=- ローカルのアップデート用キャッシュフォルダー（LOCALAPPDATA\rapp\update）

; %1 = exit code; the command's own output follows on the next lines.
en.ErrSvcInstall=rapp-svc install failed (exit code %1):
zh.ErrSvcInstall=rapp-svc install 失败（退出码 %1）：
ja.ErrSvcInstall=rapp-svc install に失敗しました（終了コード %1）：
en.ErrStart=Couldn't start rApp (exit code %1):
zh.ErrStart=启动 rApp 失败（退出码 %1）：
ja.ErrStart=rApp を起動できませんでした（終了コード %1）：
en.ErrClaimOwner=Couldn't set the device owner (exit code %1):
zh.ErrClaimOwner=认领机主失败（退出码 %1）：
ja.ErrClaimOwner=持ち主を設定できませんでした（終了コード %1）：

en.UninstTermsRunning=These text terminals are still running. Uninstalling will close them:
zh.UninstTermsRunning=以下文本终端仍在运行，卸载会结束它们：
ja.UninstTermsRunning=次のテキストターミナルはまだ動いています。アンインストールすると終了します：
en.UninstTermsAsk=Click Yes to close these terminals and uninstall. Click No to cancel.
zh.UninstTermsAsk=点击「是」结束这些终端并卸载，点击「否」取消卸载。
ja.UninstTermsAsk=「はい」でこれらのターミナルを終了してアンインストールします。「いいえ」で取り消します。
en.UninstDone=rApp is uninstalled.
zh.UninstDone=rApp 已卸载。
ja.UninstDone=rApp をアンインストールしました。
en.UninstKeptTitle=Your personal data below is kept. To remove it all, delete it yourself:
zh.UninstKeptTitle=以下个人数据已保留，如需彻底清理请手动删除：
ja.UninstKeptTitle=次の個人データは残してあります。すべて消すには手動で削除してください：
en.UninstKept1=- Data folder: %USERPROFILE%\rapp
zh.UninstKept1=- 数据根目录：%USERPROFILE%\rapp
ja.UninstKept1=- データフォルダー：%USERPROFILE%\rapp
en.UninstKept2=- Pointer to the data folder: %APPDATA%\rapp
zh.UninstKept2=- 数据目录指针：%APPDATA%\rapp
ja.UninstKept2=- データフォルダーの場所の記録：%APPDATA%\rapp
en.UninstKept3=- Your logs: %LOCALAPPDATA%\rapp\logs
zh.UninstKept3=- 用户日志：%LOCALAPPDATA%\rapp\logs
ja.UninstKept3=- ユーザーのログ：%LOCALAPPDATA%\rapp\logs
en.UninstKept4=- The unlock password saved in Windows Credential Manager
zh.UninstKept4=- 凭据管理器中保存的解锁密码（Windows 凭据管理器）
ja.UninstKept4=- Windows 資格情報マネージャーに保存したロック解除のパスワード

[Files]
Source: "{#StageAppDir}\rapp-svc.exe"; Flags: dontcopy
Source: "{#StageAppDir}\*"; DestDir: "{app}\app-{#AppVersion}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Run]
Filename: "{app}\app-{#AppVersion}\rapp-gui.exe"; Description: "{cm:OpenRApp}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
var
  ModePage: TWizardPage;
  CustomExitCode: Integer;
  SelectedMode: String;
  OwnerAccount: String;
  InstallSucceeded: Boolean;

function GetCustomSetupExitCode: Integer;
begin
  Result := CustomExitCode;
end;

function ResolveMode: String;
var
  ParamMode: String;
begin
  ParamMode := Lowercase(Trim(ExpandConstant('{param:MODE|}')));
  if (ParamMode = 'system') or (ParamMode = 'user') then
    Result := ParamMode
  else if IsAdminInstallMode then
    Result := 'system'
  else
    Result := 'user';
end;

function InitializeSetup(): Boolean;
var
  Ver: TWindowsVersion;
  EffectiveBuild: Cardinal;
#ifdef EnableTestBuild
  TestBuildStr: String;
  TestBuildInt: Integer;
#endif
begin
  CustomExitCode := 0;
  InstallSucceeded := False;
  SelectedMode := ResolveMode();
  OwnerAccount := Trim(ExpandConstant('{param:OWNER|}'));

  GetWindowsVersionEx(Ver);
  EffectiveBuild := Ver.Build;
#ifdef EnableTestBuild
  TestBuildStr := Trim(ExpandConstant('{param:TESTBUILD|}'));
  if TestBuildStr <> '' then
  begin
    TestBuildInt := StrToIntDef(TestBuildStr, Integer(EffectiveBuild));
    if TestBuildInt >= 0 then
      EffectiveBuild := Cardinal(TestBuildInt);
  end;
#endif

  if EffectiveBuild < 20348 then
  begin
    SuppressibleMsgBox(CustomMessage('ErrNeedWin11'), mbCriticalError, MB_OK, IDOK);
    CustomExitCode := 1;
    Result := False;
    Exit;
  end;

  if not FileExists(ExpandConstant('{win}\explorer.exe')) then
  begin
    SuppressibleMsgBox(CustomMessage('ErrNoDesktop'), mbCriticalError, MB_OK, IDOK);
    CustomExitCode := 1;
    Result := False;
    Exit;
  end;

  if (SelectedMode = 'system') and (not IsAdminInstallMode) then
  begin
    SuppressibleMsgBox(CustomMessage('ErrSystemNeedsAdmin'), mbCriticalError, MB_OK, IDOK);
    CustomExitCode := 1;
    Result := False;
    Exit;
  end;

  if WizardSilent and (SelectedMode = 'system') and (OwnerAccount = '') then
  begin
    Log('Silent install with the system service needs /OWNER=<account> to name the device owner');
    SuppressibleMsgBox(CustomMessage('ErrSilentNeedsOwner'), mbCriticalError, MB_OK, IDOK);
    CustomExitCode := 2;
    Result := False;
    Exit;
  end;

  Result := True;
end;

procedure InitializeWizard();
var
  Memo: TNewMemo;
  Heading: TNewStaticText;
begin
  ModePage := CreateCustomPage(
    wpWelcome,
    CustomMessage('ModePageTitle'),
    CustomMessage('ModePageDesc')
  );

  Heading := TNewStaticText.Create(ModePage);
  Heading.Parent := ModePage.Surface;
  Heading.Left := 0;
  Heading.Top := 0;
  Heading.Width := ModePage.SurfaceWidth;
  Heading.AutoSize := True;
  if SelectedMode = 'system' then
    Heading.Caption := FmtMessage(CustomMessage('ModeHeadingSystem'), [ExpandConstant('{autopf}\rapp')])
  else
    Heading.Caption := FmtMessage(CustomMessage('ModeHeadingUser'), [ExpandConstant('{autopf}\rapp')]);

  Memo := TNewMemo.Create(ModePage);
  Memo.Parent := ModePage.Surface;
  Memo.Left := 0;
  Memo.Top := Heading.Top + Heading.Height + ScaleY(8);
  Memo.Width := ModePage.SurfaceWidth;
  Memo.Height := ModePage.SurfaceHeight - Memo.Top;
  Memo.ReadOnly := True;
  Memo.ScrollBars := ssVertical;

  if SelectedMode = 'system' then
  begin
    Memo.Text :=
      CustomMessage('SysTitle') + #13#10 +
      CustomMessage('SysIntro') + #13#10 + #13#10 +
      CustomMessage('SysCostTitle') + #13#10 +
      CustomMessage('SysCost1') + #13#10 +
      CustomMessage('SysCost2') + #13#10 +
      CustomMessage('SysCost3') + #13#10 +
      CustomMessage('SysCost4') + #13#10 +
      CustomMessage('SysCost5') + #13#10 + #13#10 +
      CustomMessage('SysChangesTitle') + #13#10 +
      CustomMessage('SysChange1') + #13#10 +
      CustomMessage('SysChange2') + #13#10 +
      CustomMessage('SysChange3') + #13#10 +
      CustomMessage('SysChange4') + #13#10 +
      CustomMessage('SysChange5') + #13#10 +
      CustomMessage('SysChange6') + #13#10 +
      CustomMessage('SysChange7');
  end
  else
  begin
    Memo.Text :=
      CustomMessage('UserTitle') + #13#10 +
      CustomMessage('UserIntro1') + #13#10 +
      CustomMessage('UserIntro2') + #13#10 + #13#10 +
      CustomMessage('UserChangesTitle') + #13#10 +
      CustomMessage('UserChange1') + #13#10 +
      CustomMessage('UserChange2') + #13#10 +
      CustomMessage('UserChange3') + #13#10 +
      CustomMessage('UserChange4') + #13#10 +
      CustomMessage('UserChange5');
  end;
end;

function RunCaptured(const Exe, Params: String; var OutputText: String; var ResultCode: Integer): Boolean;
var
  TmpOut: String;
  CmdLine: String;
  AnsiOut: AnsiString;
begin
  OutputText := '';
  TmpOut := ExpandConstant('{tmp}\rapp-svc-out.txt');
  DeleteFile(TmpOut);
  CmdLine := '/C ""' + Exe + '" ' + Params + ' > "' + TmpOut + '" 2>&1"';
  Result := Exec(ExpandConstant('{cmd}'), CmdLine, ExtractFileDir(Exe), SW_HIDE, ewWaitUntilTerminated, ResultCode);
  if LoadStringFromFile(TmpOut, AnsiOut) then
    OutputText := String(AnsiOut);
  DeleteFile(TmpOut);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  AppVerDir: String;
  TmpSvc: String;
  Params: String;
  OutText: String;
  ResultCode: Integer;
begin
  Result := '';
  AppVerDir := ExpandConstant('{app}\app-{#AppVersion}');
  if DirExists(AppVerDir) then
  begin
    ExtractTemporaryFile('rapp-svc.exe');
    TmpSvc := ExpandConstant('{tmp}\rapp-svc.exe');
    Params := 'stop-for-reinstall --mode ' + SelectedMode + ' --dir "' + AppVerDir + '"';
    if not RunCaptured(TmpSvc, Params, OutText, ResultCode) then
      Log('rapp-svc stop-for-reinstall could not run: ' + OutText)
    else
      Log('rapp-svc stop-for-reinstall exited ' + IntToStr(ResultCode) + ': ' + OutText);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  AppVerDir: String;
  SvcExe: String;
  Params: String;
  OutText: String;
  ResultCode: Integer;
  ClaimedOk: Boolean;
begin
  if CurStep = ssPostInstall then
  begin
    AppVerDir := ExpandConstant('{app}\app-{#AppVersion}');
    SvcExe := AppVerDir + '\rapp-svc.exe';

    SaveStringToFile(AppVerDir + '\.complete', '{#AppVersion}' + #10, False);

    Params := 'install --mode ' + SelectedMode;
    if OwnerAccount <> '' then
      Params := Params + ' --owner "' + OwnerAccount + '"';

    if (not RunCaptured(SvcExe, Params, OutText, ResultCode)) or (ResultCode <> 0) then
    begin
      CustomExitCode := 1;
      SuppressibleMsgBox(
        FmtMessage(CustomMessage('ErrSvcInstall'), [IntToStr(ResultCode)]) + #13#10 + OutText,
        mbCriticalError,
        MB_OK,
        IDOK
      );
      Abort;
    end;

    Params := 'take-over --install --mode ' + SelectedMode;
    if (not RunCaptured(SvcExe, Params, OutText, ResultCode)) or (ResultCode <> 0) then
    begin
      CustomExitCode := 1;
      SuppressibleMsgBox(
        FmtMessage(CustomMessage('ErrStart'), [IntToStr(ResultCode)]) + #13#10 + OutText,
        mbCriticalError,
        MB_OK,
        IDOK
      );
      Abort;
    end;

    if (SelectedMode = 'system') and (OwnerAccount = '') then
    begin
      OutText := '';
      ClaimedOk := ExecAsOriginalUser(SvcExe, 'claim-owner', AppVerDir, SW_HIDE, ewWaitUntilTerminated, ResultCode);
      if not ClaimedOk then
      begin
        Log('ExecAsOriginalUser claim-owner failed to launch; falling back to current interactive user');
        ClaimedOk := RunCaptured(SvcExe, 'claim-owner', OutText, ResultCode);
      end;
      if (not ClaimedOk) or (ResultCode <> 0) then
      begin
        CustomExitCode := 1;
        SuppressibleMsgBox(
          FmtMessage(CustomMessage('ErrClaimOwner'), [IntToStr(ResultCode)]) + #13#10 + OutText,
          mbCriticalError,
          MB_OK,
          IDOK
        );
        Abort;
      end;
    end;

    InstallSucceeded := True;
  end;
end;

function FindInstalledSvcExe: String;
var
  CurrentAnsi: AnsiString;
  CurrentDir: String;
  Candidate: String;
begin
  if LoadStringFromFile(ExpandConstant('{app}\current'), CurrentAnsi) then
  begin
    CurrentDir := Trim(String(CurrentAnsi));
    Candidate := ExpandConstant('{app}\') + CurrentDir + '\rapp-svc.exe';
    if FileExists(Candidate) then
    begin
      Result := Candidate;
      Exit;
    end;
  end;
  Result := ExpandConstant('{app}\app-{#AppVersion}\rapp-svc.exe');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  SvcExe: String;
  TermsText: String;
  OutText: String;
  ResultCode: Integer;
  Params: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    SvcExe := FindInstalledSvcExe();
    if FileExists(SvcExe) then
    begin
      Params := 'uninstall';
      if RunCaptured(SvcExe, 'uninstall --list-terminals', TermsText, ResultCode) and (Trim(TermsText) <> '') then
      begin
        if UninstallSilent then
        begin
          Params := 'uninstall --end-terminals';
        end
        else
        begin
          if MsgBox(
            CustomMessage('UninstTermsRunning') + #13#10 + #13#10 +
            Trim(TermsText) + #13#10 + #13#10 +
            CustomMessage('UninstTermsAsk'),
            mbConfirmation,
            MB_YESNO
          ) = IDYES then
            Params := 'uninstall --end-terminals'
          else
            Abort;
        end;
      end;

      RunCaptured(SvcExe, Params, OutText, ResultCode);
    end;
  end
  else if CurUninstallStep = usPostUninstall then
  begin
    if not UninstallSilent then
    begin
      MsgBox(
        CustomMessage('UninstDone') + #13#10 + #13#10 +
        CustomMessage('UninstKeptTitle') + #13#10 +
        CustomMessage('UninstKept1') + #13#10 +
        CustomMessage('UninstKept2') + #13#10 +
        CustomMessage('UninstKept3') + #13#10 +
        CustomMessage('UninstKept4'),
        mbInformation,
        MB_OK
      );
    end;
  end;
end;
