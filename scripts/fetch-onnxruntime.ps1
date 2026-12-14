# Fetches and verifies the pinned official Microsoft ONNX Runtime CPU x64 release
# and extracts onnxruntime.dll + MIT license notice into <Out>.
#
# Usage: scripts\fetch-onnxruntime.ps1 [-Out <dir>] [-Cache <zip path>]
#   -Out    default: $env:CARGO_TARGET_DIR\onnxruntime if CARGO_TARGET_DIR is set, else rust\target\onnxruntime
#   -Cache  optional local path to onnxruntime-win-x64-1.32.0.zip
#
# Windows PowerShell 5.1; ASCII only.
[CmdletBinding()]
param(
    [string]$Out = '',
    [string]$Cache = ''
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

$repo = Split-Path -Parent $PSScriptRoot
if ($Out -eq '') {
    if ($env:CARGO_TARGET_DIR) {
        $Out = Join-Path $env:CARGO_TARGET_DIR 'onnxruntime'
    } else {
        $Out = Join-Path $repo 'rust\target\onnxruntime'
    }
}

$version = '1.32.0'
$fileName = "onnxruntime-win-x64-$version.zip"
$url = "https://github.com/microsoft/onnxruntime/releases/download/v$version/$fileName"

$shaZip = 'aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127'
$shaDll = '348c3d29d6995eee37e3451825eaddb7ea7400be3afda6ca2286b12bc775f042'

$entryDll = "onnxruntime-win-x64-$version/lib/onnxruntime.dll"

$dllOut = Join-Path $Out 'onnxruntime.dll'
$licOut = Join-Path $Out 'LICENSE.ONNXRuntime.txt'

function Get-Sha256([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-Sha256([string]$path, [string]$expected, [string]$label) {
    if (-not (Test-Path -LiteralPath $path)) {
        throw "onnxruntime: missing $label at $path"
    }
    $got = Get-Sha256 $path
    if ($got -ne $expected) {
        throw "onnxruntime: SHA-256 mismatch for ${label}: got $got, expected $expected"
    }
}

$licenseText = @"
Microsoft ONNX Runtime $version
Copyright (c) Microsoft Corporation

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED *AS IS*, WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
"@

New-Item -ItemType Directory -Force -Path $Out | Out-Null

# Fast path: already extracted and hash matches.
if (Test-Path -LiteralPath $dllOut) {
    if ((Get-Sha256 $dllOut) -eq $shaDll) {
        if (-not (Test-Path -LiteralPath $licOut)) {
            [System.IO.File]::WriteAllText($licOut, $licenseText, (New-Object System.Text.UTF8Encoding $false))
        }
        Write-Host "onnxruntime: ok (cached) $Out"
        exit 0
    }
}

# Locate or download the zip.
$candidates = @()
if ($Cache -ne '') { $candidates += $Cache }
$candidates += ([System.IO.Path]::Combine('E:\git\rapp\.build\cache', $fileName))
$candidates += (Join-Path $repo ".build\cache\$fileName")
$candidates += (Join-Path $Out $fileName)

$zipPath = ''
foreach ($c in $candidates) {
    if ($c -ne '' -and (Test-Path -LiteralPath $c)) {
        $zipPath = $c
        break
    }
}

if ($zipPath -eq '') {
    $downloadedTmp = Join-Path $Out "$fileName.part"
    Write-Host "onnxruntime: downloading ONNX Runtime $version (win-x64)..."
    $curl = Get-Command 'curl.exe' -ErrorAction SilentlyContinue
    if ($null -ne $curl) {
        & $curl.Source -fSL -o $downloadedTmp $url
        if ($LASTEXITCODE -ne 0) { throw "onnxruntime: curl exited $LASTEXITCODE" }
    } else {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -Uri $url -OutFile $downloadedTmp -UseBasicParsing
    }
    Assert-Sha256 $downloadedTmp $shaZip $fileName
    $zipPath = Join-Path $Out $fileName
    Move-Item -LiteralPath $downloadedTmp -Destination $zipPath -Force
} else {
    Assert-Sha256 $zipPath $shaZip $fileName
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
try {
    $entry = $zip.GetEntry($entryDll)
    if ($null -eq $entry) {
        throw "onnxruntime: entry $entryDll not found in $zipPath"
    }
    $tmp = "$dllOut.part"
    [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $tmp, $true)
    try {
        Assert-Sha256 $tmp $shaDll 'onnxruntime.dll'
        Move-Item -LiteralPath $tmp -Destination $dllOut -Force
    } catch {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
        throw
    }
} finally {
    $zip.Dispose()
}

[System.IO.File]::WriteAllText($licOut, $licenseText, (New-Object System.Text.UTF8Encoding $false))
Assert-Sha256 $dllOut $shaDll 'onnxruntime.dll'

Write-Host "onnxruntime: ok $Out"
exit 0
