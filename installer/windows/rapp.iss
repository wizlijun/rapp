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
DisableWelcomePage=no
UsePreviousAppDir=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
WelcomeLabel1=欢迎安装 rApp {#AppVersion}
#if Signed == "true"
WelcomeLabel2=安装程序将把 rApp {#AppVersion} 安装到此计算机。%n%n安装不会结束正在运行的文本终端，也不要求重启电脑。
#else
WelcomeLabel2=安装程序将把 rApp {#AppVersion} 安装到此计算机。%n%n提示：当前安装包未签名，下载和首次运行时系统可能弹出安全警告。%n%n安装不会结束正在运行的文本终端，也不要求重启电脑。
#endif

[Files]
Source: "{#StageAppDir}\rapp-svc.exe"; Flags: dontcopy
Source: "{#StageAppDir}\*"; DestDir: "{app}\app-{#AppVersion}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Run]
Filename: "{app}\app-{#AppVersion}\rapp-gui.exe"; Description: "打开 rApp"; Flags: nowait postinstall skipifsilent runasoriginaluser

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
    SuppressibleMsgBox('需要 Windows 11 或 Windows Server 2022 及以上。', mbCriticalError, MB_OK, IDOK);
    CustomExitCode := 1;
    Result := False;
    Exit;
  end;

  if not FileExists(ExpandConstant('{win}\explorer.exe')) then
  begin
    SuppressibleMsgBox('这台服务器没有桌面，rApp 不支持。', mbCriticalError, MB_OK, IDOK);
    CustomExitCode := 1;
    Result := False;
    Exit;
  end;

  if (SelectedMode = 'system') and (not IsAdminInstallMode) then
  begin
    SuppressibleMsgBox('带系统服务方式需要管理员权限。', mbCriticalError, MB_OK, IDOK);
    CustomExitCode := 1;
    Result := False;
    Exit;
  end;

  if WizardSilent and (SelectedMode = 'system') and (OwnerAccount = '') then
  begin
    Log('静默安装带系统服务时要用 /OWNER=<账户> 指定机主');
    SuppressibleMsgBox('静默安装带系统服务时要用 /OWNER=<账户> 指定机主', mbCriticalError, MB_OK, IDOK);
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
    '安装方式与系统改动说明',
    '请确认本次安装方式以及它会改动和还原的系统设置'
  );

  Heading := TNewStaticText.Create(ModePage);
  Heading.Parent := ModePage.Surface;
  Heading.Left := 0;
  Heading.Top := 0;
  Heading.Width := ModePage.SurfaceWidth;
  Heading.AutoSize := True;
  if SelectedMode = 'system' then
    Heading.Caption := '当前方式：为所有用户安装（带系统服务，推荐） — 安装目录固定为 ' + ExpandConstant('{autopf}\rapp')
  else
    Heading.Caption := '当前方式：只为我安装 — 安装目录固定为 ' + ExpandConstant('{autopf}\rapp');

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
      '【带系统服务（推荐）】' + #13#10 +
      '需要管理员权限；开机自动运行，支持登录前远程登录、锁屏解锁和 UAC 提示操作。' + #13#10 + #13#10 +
      '安全上的代价（明说）：' + #13#10 +
      '1. 多了一个常驻的系统权限进程（SYSTEM，用于登录前、锁屏和 UAC 能用）。' + #13#10 +
      '2. 装了系统服务以后，能以机主身份运行代码的程序，实际上也能操作 UAC 提示。' + #13#10 +
      '3. 登录前，对着网络的那个进程是 SYSTEM 身份（能力限制在整桌面一项）。' + #13#10 +
      '4. Ctrl+Alt+Del 的系统策略会被打开（卸载时还原为安装前的状态）。' + #13#10 +
      '5. 如需不装系统服务，可在命令行带 /CURRENTUSER 运行安装包（无需管理员；登录后才在，不能过锁屏、登录界面和 UAC）。' + #13#10 + #13#10 +
      '本次会改动的系统设置（卸载时全部还原）：' + #13#10 +
      '- 安装目录与程序文件（仅管理员和 SYSTEM 可写）' + #13#10 +
      '- Windows 服务 rapp（开机自动启动、SYSTEM 身份、失败自动重启）' + #13#10 +
      '- 机主、方式和可选升级地址设置' + #13#10 +
      '- 系统 PATH 追加安装目录下的 bin' + #13#10 +
      '- 所有用户的开始菜单快捷方式 rApp' + #13#10 +
      '- 防火墙入站规则（UDP 22028，仅限 rapp-service.exe）' + #13#10 +
      '- 系统 SAS 策略与 ProgramData\rapp 日志和升级缓存目录';
  end
  else
  begin
    Memo.Text :=
      '【只为我安装】' + #13#10 +
      '无需管理员权限；登录后自动启动，仅对当前用户生效。' + #13#10 +
      '不支持登录前远程连接、锁屏远程解锁和 UAC 安全桌面操作。' + #13#10 + #13#10 +
      '本次会改动的当前用户设置（卸载时全部还原）：' + #13#10 +
      '- 当前用户安装目录与程序文件' + #13#10 +
      '- 当前用户登录自启动项 rapp' + #13#10 +
      '- 当前用户 PATH 追加安装目录下的 bin' + #13#10 +
      '- 当前用户的开始菜单快捷方式 rApp' + #13#10 +
      '- 本地升级缓存目录（LOCALAPPDATA\rapp\update）';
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
        'rapp-svc install 失败（退出码 ' + IntToStr(ResultCode) + '）：' + #13#10 + OutText,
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
        '启动 rApp 失败（退出码 ' + IntToStr(ResultCode) + '）：' + #13#10 + OutText,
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
          '认领机主失败（退出码 ' + IntToStr(ResultCode) + '）：' + #13#10 + OutText,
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
            '以下文本终端仍在运行，卸载会结束它们：' + #13#10 + #13#10 +
            Trim(TermsText) + #13#10 + #13#10 +
            '点击「是」结束这些终端并卸载，点击「否」取消卸载。',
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
        'rApp 已卸载。' + #13#10 + #13#10 +
        '以下个人数据已保留，如需彻底清理请手动删除：' + #13#10 +
        '- 数据根目录：%USERPROFILE%\rapp' + #13#10 +
        '- 数据目录指针：%APPDATA%\rapp' + #13#10 +
        '- 用户日志：%LOCALAPPDATA%\rapp\logs' + #13#10 +
        '- 凭据管理器中保存的解锁密码（Windows 凭据管理器）',
        mbInformation,
        MB_OK
      );
    end;
  end;
end;
