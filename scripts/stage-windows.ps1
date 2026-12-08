# Builds the Windows programs and lays them out the way an installed copy looks (spec 5.1):
#
#   <Out>\current            one line: app-<workspace version>
#   <Out>\bin\rapp.exe       the command (a copy of rapp-cli.exe)
#   <Out>\app-<version>\...  the programs of this version
#
# Usage: scripts\stage-windows.ps1 [-Release] [-Gui] [-Out <dir>]
#   -Release  cargo build --release (default: debug)
#   -Gui      also copy the Flutter Release folder (run `flutter build windows --release` in gui\ first)
#   -Out      default .build\windows-stage
#
# A program that is not staged is not found by bins::find, so the service reports that capability
# as absent. That is how a phase-A machine is honestly "controller only". Phase G's packaging
# starts from this script. Windows PowerShell 5.1; ASCII only.
[CmdletBinding()]
param(
    [switch]$Release,
    [switch]$Gui,
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$rust = Join-Path $repo 'rust'
if ($Out -eq '') { $Out = Join-Path $repo '.build\windows-stage' }
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

function Get-WorkspaceVersion {
    $inPackage = $false
    foreach ($line in Get-Content -LiteralPath (Join-Path $rust 'Cargo.toml')) {
        if ($line -match '^\s*\[') { $inPackage = ($line.Trim() -eq '[workspace.package]'); continue }
        if ($inPackage -and $line -match '^\s*version\s*=\s*"([^"]+)"') { return $Matches[1] }
    }
    throw 'no version under [workspace.package] in rust\Cargo.toml'
}

function Invoke-Native([string]$exe, [string[]]$arguments, [string]$dir) {
    Push-Location -LiteralPath $dir
    try {
        & $exe @arguments
        if ($LASTEXITCODE -ne 0) { throw "$exe $($arguments -join ' ') exited with $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

# Package -> built file -> staged name. Flip a commented row when its phase is done.
$programs = @(
    @{ Package = 'rapp-service';     Built = 'rapp-service.exe';  Staged = 'rapp-service.exe' },
    @{ Package = 'rapp-hub';         Built = 'rapp-hub.exe';      Staged = 'rapp-hub.exe' },
    @{ Package = 'rapp-client-core'; Built = 'rapp-session.exe';  Staged = 'rapp-session.exe' },
    @{ Package = 'rapp-cli';         Built = 'rapp-cli.exe';      Staged = 'rapp-cli.exe' },
    @{ Package = 'rapp-term';        Built = 'rapp-term.exe';     Staged = 'rapp-term.exe' },
    @{ Package = 'rapp-center';      Built = 'rapp-center.exe';   Staged = 'rapp-center.exe' },
    @{ Package = 'rapp-svc-windows';  Built = 'rapp-svc.exe';          Staged = 'rapp-svc.exe' },
    @{ Package = 'rapp-host-windows'; Built = 'rapp-host-windows.exe'; Staged = 'rapp-host.exe' },
    @{ Package = 'rapp-speech-linux'; Built = 'rapp-speech.exe';       Staged = 'rapp-speech.exe' }
)

$conptyHashes = @(
    @{ Name = 'conpty.dll';      Sha256 = 'e971856f89748dc3b458125e9afdd79b5e9574a7c937676116d3cbbd3b71f492' },
    @{ Name = 'OpenConsole.exe'; Sha256 = 'b17e48b07ef153b420f0a6e178bacd31fb4c3390e21ae746586213fc0719a775' }
)

$ortHashes = @(
    @{ Name = 'onnxruntime.dll'; Sha256 = '348c3d29d6995eee37e3451825eaddb7ea7400be3afda6ca2286b12bc775f042' }
)

$vcRedistDlls = @('msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll')

function Find-VcRedistDir {
    $roots = @(
        'C:\Program Files\Microsoft Visual Studio',
        'C:\Program Files (x86)\Microsoft Visual Studio'
    )
    $found = @()
    foreach ($root in $roots) {
        if (-not (Test-Path -LiteralPath $root)) { continue }
        $dirs = Get-ChildItem -Path $root -Directory -Recurse -ErrorAction SilentlyContinue | Where-Object {
            $_.FullName -match 'VC\\Redist\\MSVC\\[^\\]+\\x64\\Microsoft\.VC\d+\.CRT$'
        }
        foreach ($d in $dirs) { $found += $d }
    }
    if ($found.Count -gt 0) {
        return ($found | Sort-Object FullName -Descending | Select-Object -First 1).FullName
    }
    return [Environment]::GetFolderPath('System')
}

$version = Get-WorkspaceVersion
$appName = "app-$version"
$buildProfile = if ($Release) { 'release' } else { 'debug' }

# Build: explicit packages, like scripts/build-linux.sh.
$cargoArgs = @('build')
if ($Release) { $cargoArgs += '--release' }
foreach ($p in $programs) { $cargoArgs += @('-p', $p.Package) }
Invoke-Native 'cargo' $cargoArgs $rust

# Copy from the target directory cargo really used (CARGO_TARGET_DIR, config), never a guess.
Push-Location -LiteralPath $rust
try {
    $metadata = (& cargo metadata --no-deps --format-version 1) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata exited with $LASTEXITCODE" }
} finally {
    Pop-Location
}
$targetDir = (ConvertFrom-Json $metadata).target_directory
$builtDir = Join-Path $targetDir $buildProfile
$conptyDir = Join-Path $targetDir 'conpty'
$ortDir = Join-Path $targetDir 'onnxruntime'

# Fetch and verify the pinned ConPTY runtime (conpty.dll + OpenConsole.exe) and ONNX Runtime (onnxruntime.dll).
Invoke-Native 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'fetch-conpty.ps1'), '-Out', $conptyDir) $repo
Invoke-Native 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'fetch-onnxruntime.ps1'), '-Out', $ortDir) $repo

# Lay out. The version directory is rebuilt from scratch so nothing stale stays in it.
$appDir = Join-Path $Out $appName
$binDir = Join-Path $Out 'bin'
if (Test-Path -LiteralPath $appDir) { Remove-Item -LiteralPath $appDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $appDir | Out-Null
New-Item -ItemType Directory -Force -Path $binDir | Out-Null

if ($Gui) {
    $flutterOut = Join-Path $repo 'gui\build\windows\x64\runner\Release'
    $hasGuiExe = Test-Path -LiteralPath (Join-Path $flutterOut 'rapp-gui.exe')
    $hasOldExe = Test-Path -LiteralPath (Join-Path $flutterOut 'rapp.exe')
    if (-not $hasGuiExe -and -not $hasOldExe) {
        throw "no Flutter build at $flutterOut (run: flutter build windows --release, in gui\)"
    }
    Copy-Item -Path (Join-Path $flutterOut '*') -Destination $appDir -Recurse -Force
    if (-not $hasGuiExe -and $hasOldExe) {
        Move-Item -LiteralPath (Join-Path $appDir 'rapp.exe') -Destination (Join-Path $appDir 'rapp-gui.exe') -Force
    }
}

foreach ($p in $programs) {
    $from = Join-Path $builtDir $p.Built
    if (-not (Test-Path -LiteralPath $from)) { throw "cargo did not leave $from" }
    Copy-Item -LiteralPath $from -Destination (Join-Path $appDir $p.Staged) -Force
}
foreach ($c in $conptyHashes) {
    $from = Join-Path $conptyDir $c.Name
    if (-not (Test-Path -LiteralPath $from)) { throw "fetch-conpty did not leave $from" }
    Copy-Item -LiteralPath $from -Destination (Join-Path $appDir $c.Name) -Force
}
$conptyLicense = Join-Path $conptyDir 'LICENSE.ConPTY.txt'
if (Test-Path -LiteralPath $conptyLicense) {
    Copy-Item -LiteralPath $conptyLicense -Destination (Join-Path $appDir 'LICENSE.ConPTY.txt') -Force
}
foreach ($o in $ortHashes) {
    $from = Join-Path $ortDir $o.Name
    if (-not (Test-Path -LiteralPath $from)) { throw "fetch-onnxruntime did not leave $from" }
    Copy-Item -LiteralPath $from -Destination (Join-Path $appDir $o.Name) -Force
}
$ortLicense = Join-Path $ortDir 'LICENSE.ONNXRuntime.txt'
if (Test-Path -LiteralPath $ortLicense) {
    Copy-Item -LiteralPath $ortLicense -Destination (Join-Path $appDir 'LICENSE.ONNXRuntime.txt') -Force
}
$vcDir = Find-VcRedistDir
foreach ($dll in $vcRedistDlls) {
    $from = Join-Path $vcDir $dll
    if (-not (Test-Path -LiteralPath $from)) {
        $from = Join-Path ([Environment]::GetFolderPath('System')) $dll
    }
    if (-not (Test-Path -LiteralPath $from)) { throw "missing VC++ runtime DLL $dll" }
    Copy-Item -LiteralPath $from -Destination (Join-Path $appDir $dll) -Force
}
Copy-Item -LiteralPath (Join-Path $appDir 'rapp-cli.exe') -Destination (Join-Path $binDir 'rapp.exe') -Force

# One line, no BOM, no trailing newline: readers take the whole file as the directory name.
[System.IO.File]::WriteAllText((Join-Path $Out 'current'), $appName, (New-Object System.Text.UTF8Encoding $false))

# Self-check.
$bad = @()
$expected = @($programs | ForEach-Object { $_.Staged })
if ($Gui) { $expected += 'rapp-gui.exe' }
foreach ($name in $expected) {
    if (-not (Test-Path -LiteralPath (Join-Path $appDir $name))) { $bad += "missing $appName\$name" }
}
if (-not (Test-Path -LiteralPath (Join-Path $binDir 'rapp.exe'))) { $bad += 'missing bin\rapp.exe' }
foreach ($c in ($conptyHashes + $ortHashes)) {
    $staged = Join-Path $appDir $c.Name
    if (-not (Test-Path -LiteralPath $staged)) {
        $bad += "missing $appName\$($c.Name)"
    } else {
        $got = (Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($got -ne $c.Sha256) {
            $bad += "SHA-256 mismatch for $appName\$($c.Name): got $got, expected $($c.Sha256)"
        }
    }
}
$said = (& (Join-Path $appDir 'rapp-cli.exe') --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $said -ne "rapp $version") { $bad += "rapp-cli.exe --version said '$said', expected 'rapp $version'" }
$termSaid = (& (Join-Path $appDir 'rapp-term.exe') version --json | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or ($termSaid -notmatch "`"version`":`"$([regex]::Escape($version))`"")) {
    $bad += "rapp-term.exe version --json said '$termSaid', expected version $version"
}
$hostSaid = (& (Join-Path $appDir 'rapp-host.exe') version --json | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or ($hostSaid -notmatch "`"version`":`"$([regex]::Escape($version))`"") -or ($hostSaid -notmatch "`"platform`":`"windows`"")) {
    $bad += "rapp-host.exe version --json said '$hostSaid', expected version $version and platform windows"
}
$current = [System.IO.File]::ReadAllText((Join-Path $Out 'current'))
if ($current -ne $appName) { $bad += "current holds '$current', expected '$appName'" }

if ($bad.Count -gt 0) {
    foreach ($b in $bad) { Write-Host "stage: $b" }
    exit 1
}
Write-Host "stage: ok $Out\$appName ($buildProfile)"
exit 0
