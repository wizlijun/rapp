# Fetches and verifies the pinned Microsoft.Windows.Console.ConPTY NuGet package (T1)
# and extracts x64 conpty.dll + OpenConsole.exe + MIT license notice into <Out>.
#
# Usage: scripts\fetch-conpty.ps1 [-Out <dir>] [-Cache <nupkg path>]
#   -Out    default: $env:CARGO_TARGET_DIR\conpty if CARGO_TARGET_DIR is set, else rust\target\conpty
#   -Cache  optional local path to Microsoft.Windows.Console.ConPTY.1.25.261109001.nupkg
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
        $Out = Join-Path $env:CARGO_TARGET_DIR 'conpty'
    } else {
        $Out = Join-Path $repo 'rust\target\conpty'
    }
}

$pkgId = 'Microsoft.Windows.Console.ConPTY'
$version = '1.25.261109001'
$fileName = "$pkgId.$version.nupkg"
$url = "https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/$version/microsoft.windows.console.conpty.$version.nupkg"

$shaNupkg = '3d77f535df848e44225c2a8912ac844fecb23f3057732b639f3034b587496f09'
$shaDll   = 'e971856f89748dc3b458125e9afdd79b5e9574a7c937676116d3cbbd3b71f492'
$shaExe   = 'b17e48b07ef153b420f0a6e178bacd31fb4c3390e21ae746586213fc0719a775'

$entryDll = 'runtimes/win-x64/native/conpty.dll'
$entryExe = 'build/native/runtimes/x64/OpenConsole.exe'

$dllOut = Join-Path $Out 'conpty.dll'
$exeOut = Join-Path $Out 'OpenConsole.exe'
$licOut = Join-Path $Out 'LICENSE.ConPTY.txt'

function Get-Sha256([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-Sha256([string]$path, [string]$expected, [string]$label) {
    if (-not (Test-Path -LiteralPath $path)) {
        throw "conpty: missing $label at $path"
    }
    $got = Get-Sha256 $path
    if ($got -ne $expected) {
        throw "conpty: SHA-256 mismatch for ${label}: got $got, expected $expected"
    }
}

$licenseText = @"
Microsoft.Windows.Console.ConPTY $version
Copyright (c) Microsoft Corporation. All rights reserved.

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"@

New-Item -ItemType Directory -Force -Path $Out | Out-Null

# Fast path: already extracted and hashes match.
if ((Test-Path -LiteralPath $dllOut) -and (Test-Path -LiteralPath $exeOut)) {
    if ((Get-Sha256 $dllOut) -eq $shaDll -and (Get-Sha256 $exeOut) -eq $shaExe) {
        if (-not (Test-Path -LiteralPath $licOut)) {
            [System.IO.File]::WriteAllText($licOut, $licenseText, (New-Object System.Text.UTF8Encoding $false))
        }
        Write-Host "conpty: ok (cached) $Out"
        exit 0
    }
}

# Locate or download the nupkg.
$candidates = @()
if ($Cache -ne '') { $candidates += $Cache }
$candidates += ([System.IO.Path]::Combine('E:\git\rapp\.build\cache', $fileName))
$candidates += (Join-Path $repo ".build\cache\$fileName")
$candidates += (Join-Path $Out $fileName)

$nupkg = ''
foreach ($c in $candidates) {
    if ($c -ne '' -and (Test-Path -LiteralPath $c)) {
        $nupkg = $c
        break
    }
}

$downloadedTmp = ''
if ($nupkg -eq '') {
    $downloadedTmp = Join-Path $Out "$fileName.part"
    Write-Host "conpty: downloading $pkgId $version from NuGet..."
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $url -OutFile $downloadedTmp -UseBasicParsing
    Assert-Sha256 $downloadedTmp $shaNupkg $fileName
    $nupkg = Join-Path $Out $fileName
    Move-Item -LiteralPath $downloadedTmp -Destination $nupkg -Force
} else {
    Assert-Sha256 $nupkg $shaNupkg $fileName
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($nupkg)
try {
    foreach ($pair in @(
        @{ Entry = $entryDll; Dest = $dllOut; Hash = $shaDll; Name = 'conpty.dll' },
        @{ Entry = $entryExe; Dest = $exeOut; Hash = $shaExe; Name = 'OpenConsole.exe' }
    )) {
        $entry = $zip.GetEntry($pair.Entry)
        if ($null -eq $entry) {
            throw "conpty: entry $($pair.Entry) not found in $nupkg"
        }
        $tmp = "$($pair.Dest).part"
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $tmp, $true)
        try {
            Assert-Sha256 $tmp $pair.Hash $pair.Name
            Move-Item -LiteralPath $tmp -Destination $pair.Dest -Force
        } catch {
            if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
            throw
        }
    }
} finally {
    $zip.Dispose()
}

[System.IO.File]::WriteAllText($licOut, $licenseText, (New-Object System.Text.UTF8Encoding $false))
Assert-Sha256 $dllOut $shaDll 'conpty.dll'
Assert-Sha256 $exeOut $shaExe 'OpenConsole.exe'

Write-Host "conpty: ok $Out"
exit 0
