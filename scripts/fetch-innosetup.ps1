# Fetches and verifies the pinned Inno Setup 6.4.3 compiler (ISCC.exe) into <Out>
# using portable extraction (/PORTABLE=1, zero admin or registry writes).
#
# Usage: scripts\fetch-innosetup.ps1 [-Out <dir>] [-Cache <exe path>] [-PrintPath]
#   -Out        default: <repo>\.build\tools\innosetup
#   -Cache      optional local path to innosetup-6.4.3.exe
#   -PrintPath  print only the resolved ISCC.exe path to stdout
#
# Windows PowerShell 5.1; ASCII only.
[CmdletBinding()]
param(
    [string]$Out = '',
    [string]$Cache = '',
    [switch]$PrintPath
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

$repo = Split-Path -Parent $PSScriptRoot
if ($Out -eq '') {
    $Out = Join-Path $repo '.build\tools\innosetup'
}

$version = '6.4.3'
$fileName = "innosetup-$version.exe"
$url = "https://github.com/jrsoftware/issrc/releases/download/is-6_4_3/$fileName"
$shaInstaller = 'f3c42116542c4cc57263c5ba6c4feabfc49fe771f2f98a79d2f7628b8762723b'

function Get-Sha256([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-Sha256([string]$path, [string]$expected, [string]$label) {
    if (-not (Test-Path -LiteralPath $path)) {
        throw "innosetup: missing $label at $path"
    }
    $got = Get-Sha256 $path
    if ($got -ne $expected) {
        throw "innosetup: SHA-256 mismatch for ${label}: got $got, expected $expected"
    }
}

# Fast path: reuse an already extracted portable ISCC.exe.
$isccCandidates = @(
    (Join-Path $Out 'ISCC.exe'),
    (Join-Path $repo '.build\tools\innosetup\ISCC.exe'),
    'E:\git\rapp\.build\tools\innosetup\ISCC.exe'
)
foreach ($c in $isccCandidates) {
    if (Test-Path -LiteralPath $c) {
        if ($PrintPath) {
            Write-Output $c
        } else {
            Write-Host "innosetup: ok (cached) $c"
        }
        exit 0
    }
}

# Locate cached installer or download from pinned release URL.
$cacheCandidates = @()
if ($Cache -ne '') { $cacheCandidates += $Cache }
$cacheCandidates += ([System.IO.Path]::Combine('E:\git\rapp\.build\cache', $fileName))
$cacheCandidates += (Join-Path $repo ".build\cache\$fileName")

$installer = ''
foreach ($c in $cacheCandidates) {
    if ($c -ne '' -and (Test-Path -LiteralPath $c)) {
        $installer = $c
        break
    }
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
if ($installer -eq '') {
    $cacheDir = Join-Path $repo '.build\cache'
    New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
    $part = Join-Path $cacheDir "$fileName.part"
    if (-not $PrintPath) {
        Write-Host "innosetup: downloading Inno Setup $version..."
    }
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $url -OutFile $part -UseBasicParsing
    Assert-Sha256 $part $shaInstaller $fileName
    $installer = Join-Path $cacheDir $fileName
    Move-Item -LiteralPath $part -Destination $installer -Force
} else {
    Assert-Sha256 $installer $shaInstaller $fileName
}

$args = @(
    '/VERYSILENT',
    '/SUPPRESSMSGBOXES',
    '/NORESTART',
    '/CURRENTUSER',
    '/PORTABLE=1',
    "/DIR=$Out"
)
$p = Start-Process -FilePath $installer -ArgumentList $args -Wait -PassThru
if ($p.ExitCode -ne 0) {
    throw "innosetup: portable unpack exited with $($p.ExitCode)"
}

$iscc = Join-Path $Out 'ISCC.exe'
if (-not (Test-Path -LiteralPath $iscc)) {
    throw "innosetup: ISCC.exe not found after unpack at $iscc"
}

if ($PrintPath) {
    Write-Output $iscc
} else {
    Write-Host "innosetup: ok $iscc"
}
exit 0
