# VM acceptance harness for Windows Phase G install / upgrade / rollback / uninstall
# (Plan G Tasks 2, 3, 5, 7; spec 12.1-12.4, 15.7, 18.5).
#
# WARNING: Runs real installers and modifies Windows services, PATH, firewall, and registry.
# Run ONLY on a disposable clean Windows 11 / Server 2022 VM snapshot, NEVER on a daily machine.
#
# Usage:
#   scripts\test-windows-install.ps1 -ConfirmVM -Mode system|user -Dist <dir> [-Owner <account>]
#                                    [-UpgradeDist <dir>] [-BadDist <dir>]
# Windows PowerShell 5.1; ASCII only.
[CmdletBinding()]
param(
    [switch]$ConfirmVM,
    [ValidateSet('system', 'user')]
    [string]$Mode = 'system',
    [Parameter(Mandatory = $true)]
    [string]$Dist,
    [string]$Owner = '',
    [string]$UpgradeDist = '',
    [string]$BadDist = ''
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

if (-not $ConfirmVM) {
    Write-Error 'Refusing to run without -ConfirmVM. Run this script ONLY on a clean test VM snapshot.'
    exit 2
}

$work = Join-Path $env:TEMP "rapp-vm-test-$([Guid]::NewGuid().ToString('N').Substring(0, 8))"
New-Item -ItemType Directory -Force -Path $work | Out-Null

$exportScript = Join-Path $PSScriptRoot 'export-windows-state.ps1'
$sys32 = [Environment]::GetFolderPath('System')
$scExe = Join-Path $sys32 'sc.exe'

function Export-State([string]$name) {
    $file = Join-Path $work "$name.txt"
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $exportScript -Out $file
    if ($LASTEXITCODE -ne 0) { throw "export-windows-state failed ($name)" }
    return $file
}

function Find-Setup([string]$dir) {
    $f = Get-ChildItem -LiteralPath $dir -Filter 'rapp-*-windows-x64-setup.exe' | Select-Object -First 1
    if ($null -eq $f) { throw "no setup.exe in $dir" }
    return $f.FullName
}

function Get-DistVersion([string]$dir) {
    $bi = ConvertFrom-Json (Get-Content -LiteralPath (Join-Path $dir 'BUILD-INFO.json') -Raw)
    return $bi.version
}

function Assert-FilesEqual([string]$a, [string]$b, [string]$label) {
    $ca = Get-Content -LiteralPath $a -Raw
    $cb = Get-Content -LiteralPath $b -Raw
    if ($ca -ne $cb) {
        $diff = Compare-Object (Get-Content -LiteralPath $a) (Get-Content -LiteralPath $b)
        Write-Host "DIFF ($label):"
        $diff | ForEach-Object { Write-Host "  $($_.SideIndicator) $($_.InputObject)" }
        throw "state mismatch: $label"
    }
    Write-Host "ok      state equal ($label)"
}

$beforeFile = Export-State 'before'
$setup1 = Find-Setup $Dist
$ver1 = Get-DistVersion $Dist
$installRoot = if ($Mode -eq 'system') {
    Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'rapp'
} else {
    Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\rapp'
}

# 1. Decision 5: silent system install without /OWNER must exit 2 and change nothing.
if ($Mode -eq 'system') {
    $p = Start-Process -FilePath $setup1 -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/MODE=system') -Wait -PassThru
    if ($p.ExitCode -ne 2) {
        throw "expected exit 2 for silent system install without /OWNER, got $($p.ExitCode)"
    }
    $afterBadSilent = Export-State 'after-missing-owner'
    Assert-FilesEqual $beforeFile $afterBadSilent 'silent missing /OWNER leaves system unchanged'
    Write-Host 'ok      silent system install without /OWNER refused (exit 2)'
}

# 2. Fresh silent install.
$installArgs = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/MODE=$Mode")
if ($Mode -eq 'system') {
    if ($Owner -eq '') { $Owner = "$env:USERDOMAIN\$env:USERNAME" }
    $installArgs += @('/ALLUSERS', "/OWNER=$Owner")
} else {
    $installArgs += '/CURRENTUSER'
}
$p = Start-Process -FilePath $setup1 -ArgumentList $installArgs -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "install $ver1 failed with exit $($p.ExitCode)" }
Write-Host "ok      installed $ver1 ($Mode)"

# 3. Verify service / PATH in a fresh cmd.exe without reboot.
if ($Mode -eq 'system') {
    $qc = & $scExe qc rapp | Out-String
    if ($LASTEXITCODE -ne 0 -or $qc -notmatch 'AUTO_START' -or $qc -notmatch 'LocalSystem') {
        throw "unexpected sc qc rapp: $qc"
    }
    Write-Host 'ok      service rapp configured (AUTO_START, LocalSystem)'
}
$cmdVer = & (Join-Path $sys32 'cmd.exe') /c "rapp --version" 2>&1 | Out-String
if ($LASTEXITCODE -ne 0 -or $cmdVer.Trim() -ne "rapp $ver1") {
    Write-Host "warn    fresh cmd.exe PATH check: '$($cmdVer.Trim())' (may need new logon env refresh)"
} else {
    Write-Host "ok      rapp on PATH reports rapp $ver1"
}

$svcExe1 = Join-Path $installRoot "app-$ver1\rapp-svc.exe"
$status1 = ConvertFrom-Json (& $svcExe1 ctl status | Out-String)
if (-not $status1.ok -or -not $status1.running -or $status1.version -ne $ver1) {
    throw "unexpected status after install: $($status1 | ConvertTo-Json -Compress)"
}
Write-Host "ok      rapp-svc running version $ver1"

# 4. Optional upgrade + rollback + bad-version auto-rollback sequence.
if ($UpgradeDist -ne '') {
    $setup2 = Find-Setup $UpgradeDist
    $ver2 = Get-DistVersion $UpgradeDist
    $p2 = Start-Process -FilePath $setup2 -ArgumentList $installArgs -Wait -PassThru
    if ($p2.ExitCode -ne 0) { throw "upgrade to $ver2 failed with exit $($p2.ExitCode)" }
    $svcExe2 = Join-Path $installRoot "app-$ver2\rapp-svc.exe"
    $status2 = ConvertFrom-Json (& $svcExe2 ctl status | Out-String)
    if (-not $status2.ok -or $status2.version -ne $ver2 -or $status2.previous -ne $ver1) {
        throw "unexpected status after upgrade: $($status2 | ConvertTo-Json -Compress)"
    }
    Write-Host "ok      upgraded to $ver2 (previous=$ver1)"

    & $svcExe2 ctl rollback | Out-Null
    Start-Sleep -Seconds 5
    $statusBack = ConvertFrom-Json (& $svcExe1 ctl status | Out-String)
    if (-not $statusBack.ok -or $statusBack.version -ne $ver1) {
        throw "rollback failed: $($statusBack | ConvertTo-Json -Compress)"
    }
    Write-Host "ok      rolled back to $ver1"
}

if ($BadDist -ne '') {
    $setupBad = Find-Setup $BadDist
    $verBad = Get-DistVersion $BadDist
    $pBad = Start-Process -FilePath $setupBad -ArgumentList $installArgs -Wait -PassThru
    Write-Host "info    bad version $verBad setup exited $($pBad.ExitCode) (expecting auto-rollback)"
    Start-Sleep -Seconds 5
    $statusRecover = ConvertFrom-Json (& $svcExe1 ctl status | Out-String)
    if (-not $statusRecover.ok -or -not $statusRecover.running -or $statusRecover.version -ne $ver1) {
        throw "bad version did not recover to $ver1: $($statusRecover | ConvertTo-Json -Compress)"
    }
    $sw = ConvertFrom-Json (Get-Content -LiteralPath (Join-Path $installRoot 'switch.json') -Raw)
    if ($sw.failed -notcontains $verBad) {
        throw "switch.json failed list does not contain $verBad"
    }
    Write-Host "ok      bad version $verBad auto-rolled back and recorded as failed"
}

# 5. Uninstall and verify before/after export diff is empty (audit 18.5 #1-#2).
$unins = Join-Path $installRoot 'unins000.exe'
if (-not (Test-Path -LiteralPath $unins)) { throw "uninstaller missing at $unins" }
$pu = Start-Process -FilePath $unins -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') -Wait -PassThru
if ($pu.ExitCode -ne 0) { throw "uninstall exited $($pu.ExitCode)" }
Start-Sleep -Seconds 2

$afterFile = Export-State 'after'
Assert-FilesEqual $beforeFile $afterFile 'before install vs after uninstall'
Write-Host 'ALL OK'
exit 0
