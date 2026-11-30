<#
.SYNOPSIS
    Runs Windows Phase F SYSTEM-level integration tests under an elevated administrator session.
.DESCRIPTION
    WARNING: Only run on a test machine or VM (Plan F Global Constraints).
    This script:
      1. Builds rapp-svc, rapp-service, rapp-host-windows, and ignored test binaries.
      2. Stages a scratch version directory under %ProgramFiles%\rapp-test\app-test\.
      3. Saves and updates HKLM\Software\rapp and SoftwareSASGeneration policy.
      4. Creates a temporary standard local user account (rapp-test-u).
      5. Registers and starts the temporary Windows service `rapp-test`.
      6. Executes the `--ignored` SYSTEM tests from Tasks 1-7.
      7. Always restores everything (service, registry, SAS policy, user, directory) in `finally`.
#>
#Requires -RunAsAdministrator
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$RustDir = Join-Path $RepoRoot 'rust'
$ServiceName = 'rapp-test'
$ScratchRoot = Join-Path $env:ProgramFiles 'rapp-test'
$VersionDir = Join-Path $ScratchRoot 'app-test'
$TempUser = 'rapp-test-u'
$TempPass = 'RappTest!2026#Sys'
$SasKey = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
$RappKey = 'HKLM:\Software\rapp'

$HadSasVal = $false
$PrevSasVal = $null
$RappBackupFile = Join-Path $env:TEMP "rapp-reg-backup-$PID.reg"
$HadRappKey = Test-Path $RappKey
$CreatedUser = $false
$CreatedService = $false

try {
    Write-Host "[1/6] Building binaries and test suites..."
    Push-Location $RustDir
    try {
        cargo build --bin rapp-svc --bin rapp-service --bin rapp-host-windows
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
        cargo test --no-run -p rapp-svc-windows -p rapp-host-windows -p rapp-service
        if ($LASTEXITCODE -ne 0) { throw "cargo test --no-run failed" }
    } finally {
        Pop-Location
    }

    $TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RustDir 'target' }
    $DebugDir = Join-Path $TargetDir 'debug'

    Write-Host "[2/6] Staging scratch version directory $VersionDir..."
    if (Test-Path $ScratchRoot) { Remove-Item -Recurse -Force $ScratchRoot }
    New-Item -ItemType Directory -Path $VersionDir -Force | Out-Null
    Copy-Item (Join-Path $DebugDir 'rapp-svc.exe') (Join-Path $VersionDir 'rapp-svc.exe')
    Copy-Item (Join-Path $DebugDir 'rapp-service.exe') (Join-Path $VersionDir 'rapp-service.exe')
    Copy-Item (Join-Path $DebugDir 'rapp-host-windows.exe') (Join-Path $VersionDir 'rapp-host.exe')

    Write-Host "[3/6] Backing up HKLM\Software\rapp and SoftwareSASGeneration..."
    if ($HadRappKey) {
        & reg.exe export 'HKLM\Software\rapp' $RappBackupFile /y | Out-Null
    }
    if (Test-Path $SasKey) {
        $prop = Get-ItemProperty -Path $SasKey -Name 'SoftwareSASGeneration' -ErrorAction SilentlyContinue
        if ($null -ne $prop) {
            $HadSasVal = $true
            $PrevSasVal = $prop.SoftwareSASGeneration
        }
    } else {
        New-Item -Path $SasKey -Force | Out-Null
    }
    Set-ItemProperty -Path $SasKey -Name 'SoftwareSASGeneration' -Type DWord -Value 1

    Write-Host "[4/6] Creating temporary standard user $TempUser..."
    $secPass = ConvertTo-SecureString $TempPass -AsPlainText -Force
    New-LocalUser -Name $TempUser -Password $secPass -FullName 'rApp SYSTEM Test' -PasswordNeverExpires | Out-Null
    Add-LocalGroupMember -Group 'Users' -Member $TempUser -ErrorAction SilentlyContinue
    $CreatedUser = $true

    Write-Host "[5/6] Registering and starting temporary service $ServiceName..."
    $binPath = "`"$(Join-Path $VersionDir 'rapp-svc.exe')`" service"
    & sc.exe create $ServiceName binPath= $binPath start= demand obj= LocalSystem | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "sc create failed" }
    $CreatedService = $true
    & sc.exe start $ServiceName | Out-Null
    Start-Sleep -Seconds 2

    Write-Host "[6/6] Running --ignored SYSTEM integration tests..."
    Push-Location $RustDir
    try {
        cargo test -p rapp-svc-windows -p rapp-host-windows -p rapp-service -- --ignored --nocapture
        if ($LASTEXITCODE -ne 0) { throw "SYSTEM tests failed" }
    } finally {
        Pop-Location
    }

    Write-Host "ALL SYSTEM TESTS PASSED."
}
finally {
    Write-Host "[cleanup] Restoring service, registry, SAS policy, temporary user, and directory..."
    if ($CreatedService) {
        & sc.exe stop $ServiceName 2>$null | Out-Null
        Start-Sleep -Seconds 2
        & sc.exe delete $ServiceName 2>$null | Out-Null
    }
    if ($HadSasVal) {
        Set-ItemProperty -Path $SasKey -Name 'SoftwareSASGeneration' -Type DWord -Value $PrevSasVal -ErrorAction SilentlyContinue
    } else {
        Remove-ItemProperty -Path $SasKey -Name 'SoftwareSASGeneration' -ErrorAction SilentlyContinue
    }
    if ($HadRappKey -and (Test-Path $RappBackupFile)) {
        & reg.exe delete 'HKLM\Software\rapp' /f 2>$null | Out-Null
        & reg.exe import $RappBackupFile 2>$null | Out-Null
        Remove-Item $RappBackupFile -Force -ErrorAction SilentlyContinue
    } elseif (-not $HadRappKey -and (Test-Path $RappKey)) {
        Remove-Item -Path $RappKey -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($CreatedUser) {
        Remove-LocalUser -Name $TempUser -ErrorAction SilentlyContinue
    }
    if (Test-Path $ScratchRoot) {
        Remove-Item -Recurse -Force $ScratchRoot -ErrorAction SilentlyContinue
    }
}
