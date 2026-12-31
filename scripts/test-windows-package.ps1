# Windows package self-check (spec 12.6, Plan G Task 7, gate step 4).
# Verifies artifacts produced by scripts\package-windows.ps1.
#
# Usage: scripts\test-windows-package.ps1 <dist dir>
# Prints one line per check (ok / FAILED), exits 0 / 1.
# Windows PowerShell 5.1; ASCII only.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Dist
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

$repo = Split-Path -Parent $PSScriptRoot
$rust = Join-Path $repo 'rust'
$sys32 = [Environment]::GetFolderPath('System')
$tarExe = Join-Path $sys32 'tar.exe'

$failed = $false
function Check([string]$name, [scriptblock]$body) {
    try {
        $ok = & $body
        if ($ok -eq $true) {
            Write-Host "ok      $name"
        } else {
            Write-Host "FAILED  $name"
            $script:failed = $true
        }
    } catch {
        Write-Host "FAILED  ${name}: $($_.Exception.Message)"
        $script:failed = $true
    }
}

# Runs a program to the end; its non-empty output lines and exit code. Do not pipe a program into
# Select-Object -First and then read $LASTEXITCODE: PowerShell stops the program once it has the
# first line, and $LASTEXITCODE then tells how it was stopped. rapp-host.exe version --json writes
# two lines (the version, then the exit event).
function Invoke-Lines([string]$exe, [string[]]$arguments) {
    $out = @(& $exe @arguments)
    $code = $LASTEXITCODE
    $lines = @($out | ForEach-Object { "$_" } | Where-Object { $_.Trim() -ne '' })
    return @{ Code = $code; Lines = $lines }
}

function Get-Sha256([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-ExpectedProtocol {
    $protoFile = Join-Path $rust 'client-core\src\protocol.rs'
    foreach ($line in Get-Content -LiteralPath $protoFile) {
        if ($line -match '^\s*pub\s+const\s+VERSION\s*:\s*u8\s*=\s*(\d+)\s*;') {
            return [int]$Matches[1]
        }
    }
    throw "cannot read protocol VERSION from $protoFile"
}

# Pure-.NET PE import DLL scanner (handles PE32 and PE32+ x64) so we can verify static CRT (/MT)
# without requiring dumpbin on PATH.
function Get-PeImportedDlls([string]$path) {
    $bytes = [System.IO.File]::ReadAllBytes($path)
    $dlls = New-Object System.Collections.Generic.List[string]
    if ($bytes.Length -lt 0x40 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { return $dlls }
    $peOff = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOff -lt 0 -or $peOff + 24 -ge $bytes.Length) { return $dlls }
    if ($bytes[$peOff] -ne 0x50 -or $bytes[$peOff + 1] -ne 0x45) { return $dlls }

    $numSec = [BitConverter]::ToUInt16($bytes, $peOff + 6)
    $optSize = [BitConverter]::ToUInt16($bytes, $peOff + 20)
    $optOff = $peOff + 24
    $magic = [BitConverter]::ToUInt16($bytes, $optOff)
    $ddOff = if ($magic -eq 0x20B) { $optOff + 112 } elseif ($magic -eq 0x10B) { $optOff + 96 } else { return $dlls }
    # DataDirectory[1] = Import Table
    $importRva = [BitConverter]::ToUInt32($bytes, $ddOff + 8)
    if ($importRva -eq 0) { return $dlls }

    $secOff = $optOff + $optSize
    $sections = @()
    for ($i = 0; $i -lt $numSec; $i++) {
        $s = $secOff + ($i * 40)
        $vsize = [BitConverter]::ToUInt32($bytes, $s + 8)
        $vaddr = [BitConverter]::ToUInt32($bytes, $s + 12)
        $rsize = [BitConverter]::ToUInt32($bytes, $s + 16)
        $rptr = [BitConverter]::ToUInt32($bytes, $s + 20)
        $sections += [PSCustomObject]@{ VAddr = $vaddr; Size = [Math]::Max($vsize, $rsize); RPtr = $rptr }
    }

    $rvaToOff = {
        param([uint32]$rva)
        foreach ($sec in $sections) {
            if ($rva -ge $sec.VAddr -and $rva -lt ($sec.VAddr + $sec.Size)) {
                return [int]($sec.RPtr + ($rva - $sec.VAddr))
            }
        }
        return -1
    }

    $impOff = & $rvaToOff $importRva
    if ($impOff -lt 0) { return $dlls }
    while ($impOff + 20 -le $bytes.Length) {
        $nameRva = [BitConverter]::ToUInt32($bytes, $impOff + 12)
        if ($nameRva -eq 0) { break }
        $nameOff = & $rvaToOff $nameRva
        if ($nameOff -ge 0) {
            $end = $nameOff
            while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
            $dlls.Add([System.Text.Encoding]::ASCII.GetString($bytes, $nameOff, $end - $nameOff))
        }
        $impOff += 20
    }
    return $dlls
}

$buildInfoPath = Join-Path $Dist 'BUILD-INFO.json'
$latestPath = Join-Path $Dist 'latest.json'
$sumsPath = Join-Path $Dist 'SHA256SUMS'

if (-not (Test-Path -LiteralPath $buildInfoPath)) {
    Write-Host "FAILED  BUILD-INFO.json missing in $Dist"
    exit 1
}
$buildInfo = ConvertFrom-Json (Get-Content -LiteralPath $buildInfoPath -Raw)
$version = $buildInfo.version
$zipName = "rapp-$version-windows-x64.zip"
$setupName = "rapp-$version-windows-x64-setup.exe"
$zipPath = Join-Path $Dist $zipName
$setupPath = Join-Path $Dist $setupName

$unpackDir = Join-Path $Dist ".verify-tmp-$([Guid]::NewGuid().ToString('N').Substring(0, 8))"

try {
    Check 'dist artifacts exist (zip, setup.exe, SHA256SUMS, latest.json, BUILD-INFO.json)' {
        (Test-Path -LiteralPath $zipPath) -and
        (Test-Path -LiteralPath $setupPath) -and
        (Test-Path -LiteralPath $sumsPath) -and
        (Test-Path -LiteralPath $latestPath) -and
        (Test-Path -LiteralPath $buildInfoPath)
    }

    Check 'SHA256SUMS matches zip and setup.exe' {
        $lines = Get-Content -LiteralPath $sumsPath | Where-Object { $_.Trim() -ne '' }
        $seen = @{}
        foreach ($l in $lines) {
            if ($l -notmatch '^([0-9a-f]{64})\s+\*?(.+)$') { return $false }
            $want = $Matches[1].ToLowerInvariant()
            $file = $Matches[2].Trim()
            $full = Join-Path $Dist $file
            if (-not (Test-Path -LiteralPath $full)) { return $false }
            if ((Get-Sha256 $full) -ne $want) { return $false }
            $seen[$file] = $true
        }
        ($seen.ContainsKey($zipName)) -and ($seen.ContainsKey($setupName))
    }

    Check 'System32 tar.exe unpacks zip' {
        New-Item -ItemType Directory -Force -Path $unpackDir | Out-Null
        & $tarExe -xf $zipPath -C $unpackDir
        ($LASTEXITCODE -eq 0)
    }

    Check 'winpkg::REQUIRED files present' {
        $required = @(
            'rapp-gui.exe', 'rapp-svc.exe', 'rapp-service.exe', 'rapp-hub.exe',
            'rapp-host.exe', 'rapp-session.exe', 'rapp-term.exe', 'rapp-center.exe',
            'rapp-speech.exe', 'rapp-cli.exe', 'conpty.dll', 'OpenConsole.exe',
            'onnxruntime.dll', 'VERSION'
        )
        foreach ($name in $required) {
            if (-not (Test-Path -LiteralPath (Join-Path $unpackDir $name))) {
                throw "missing $name"
            }
        }
        $true
    }

    Check 'VC++ runtime satisfied (static /MT or 3 runtime DLLs staged)' {
        $vcDlls = @('msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll')
        $allStaged = $true
        foreach ($d in $vcDlls) {
            if (-not (Test-Path -LiteralPath (Join-Path $unpackDir $d))) { $allStaged = $false }
        }
        if ($allStaged) { return $true }
        $peFiles = Get-ChildItem -LiteralPath $unpackDir -Recurse -File | Where-Object {
            $_.Extension -in @('.exe', '.dll')
        }
        foreach ($pe in $peFiles) {
            $imports = Get-PeImportedDlls $pe.FullName
            foreach ($imp in $imports) {
                if ($vcDlls -contains $imp.ToLowerInvariant()) {
                    throw "$($pe.Name) dynamically imports $imp without staged VC++ runtime DLLs"
                }
            }
        }
        $true
    }

    Check 'no debug or link files (.pdb, .ilk, .exp, .lib)' {
        $bad = Get-ChildItem -LiteralPath $unpackDir -Recurse -File | Where-Object {
            $_.Extension -in @('.pdb', '.ilk', '.exp', '.lib')
        }
        ($bad.Count -eq 0)
    }

    Check 'VERSION and FILES.sha256 match unpacked files' {
        $verTxt = (Get-Content -LiteralPath (Join-Path $unpackDir 'VERSION') -Raw).Trim()
        if ($verTxt -ne $version) { throw "VERSION='$verTxt' != '$version'" }
        $filesSha = Join-Path $unpackDir 'FILES.sha256'
        if (-not (Test-Path -LiteralPath $filesSha)) { throw 'missing FILES.sha256' }
        $lines = Get-Content -LiteralPath $filesSha | Where-Object { $_.Trim() -ne '' }
        if ($lines.Count -lt 12) { throw 'FILES.sha256 has too few entries' }
        foreach ($l in $lines) {
            if ($l -notmatch '^([0-9a-f]{64})\s+\*?(.+)$') { throw "bad line: $l" }
            $want = $Matches[1].ToLowerInvariant()
            $rel = $Matches[2].Trim().Replace('/', '\')
            $target = Join-Path $unpackDir $rel
            if (-not (Test-Path -LiteralPath $target)) { throw "listed file missing: $rel" }
            if ((Get-Sha256 $target) -ne $want) { throw "sha256 mismatch: $rel" }
        }
        $true
    }

    Check 'LICENSE.ConPTY.txt and LICENSE.ONNXRuntime.txt present with MIT notice' {
        foreach ($name in @('LICENSE.ConPTY.txt', 'LICENSE.ONNXRuntime.txt')) {
            $lic = Join-Path $unpackDir $name
            if (-not (Test-Path -LiteralPath $lic)) { return $false }
            $txt = Get-Content -LiteralPath $lic -Raw
            if (-not ($txt -match 'MIT License')) { return $false }
        }
        $true
    }

    Check 'LICENSE.WebView2.txt present with Microsoft notice and no WebView2Loader.dll shipped' {
        $lic = Join-Path $unpackDir 'LICENSE.WebView2.txt'
        if (-not (Test-Path -LiteralPath $lic)) { return $false }
        $txt = (Get-Content -LiteralPath $lic -Raw).TrimStart([char]0xFEFF)
        if (-not $txt.StartsWith('Copyright (C) Microsoft Corporation.')) { return $false }
        $badDll = Get-ChildItem -LiteralPath $unpackDir -Recurse -File -Filter 'WebView2Loader.dll'
        if ($badDll.Count -gt 0) { return $false }
        $imports = Get-PeImportedDlls (Join-Path $unpackDir 'rapp-gui.exe')
        foreach ($imp in $imports) {
            if ($imp.ToLowerInvariant() -eq 'webview2loader.dll') { return $false }
        }
        $true
    }

    Check 'executables report matching version and protocol' {
        $expectedProto = Get-ExpectedProtocol
        $cliVer = (& (Join-Path $unpackDir 'rapp-cli.exe') --version | Out-String).Trim()
        if ($LASTEXITCODE -ne 0 -or $cliVer -ne "rapp $version") {
            throw "rapp-cli.exe --version = '$cliVer'"
        }
        $term = Invoke-Lines (Join-Path $unpackDir 'rapp-term.exe') @('version', '--json')
        if ($term.Code -ne 0 -or $term.Lines.Count -eq 0) {
            throw "rapp-term.exe version --json exited $($term.Code) and said '$($term.Lines -join ' / ')'"
        }
        $termJson = ConvertFrom-Json $term.Lines[0]
        if ($termJson.version -ne $version) {
            throw "rapp-term.exe version mismatch: $($termJson.version)"
        }
        $hostRun = Invoke-Lines (Join-Path $unpackDir 'rapp-host.exe') @('version', '--json')
        if ($hostRun.Code -ne 0 -or $hostRun.Lines.Count -eq 0) {
            throw "rapp-host.exe version --json exited $($hostRun.Code) and said '$($hostRun.Lines -join ' / ')'"
        }
        $hostJson = ConvertFrom-Json $hostRun.Lines[0]
        if ($hostJson.version -ne $version) {
            throw "rapp-host.exe version mismatch: $($hostJson.version)"
        }
        if ([int]$hostJson.protocol -ne $expectedProto) {
            throw "rapp-host.exe protocol=$($hostJson.protocol) != expected $expectedProto"
        }
        if ([int]$buildInfo.protocol -ne $expectedProto) {
            throw "BUILD-INFO.json protocol=$($buildInfo.protocol) != expected $expectedProto"
        }
        $true
    }

    Check 'latest.json parses via rapp-update parse_manifest_for(windows-x64)' {
        Push-Location -LiteralPath $rust
        try {
            $out = & cargo run --quiet -p rapp-update --example check_manifest -- $latestPath windows-x64 2>&1 | Out-String
            if ($LASTEXITCODE -ne 0) { throw "check_manifest exited ${LASTEXITCODE}: $out" }
            ($out.Trim().StartsWith("ok $version "))
        } finally {
            Pop-Location
        }
    }
} finally {
    if (Test-Path -LiteralPath $unpackDir) {
        Remove-Item -LiteralPath $unpackDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($failed) { exit 1 }
exit 0
