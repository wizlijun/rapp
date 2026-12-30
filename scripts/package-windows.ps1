# Builds and packages a Windows x64 release into <Out> (spec 12.6, Plan G Task 7):
#   rapp-<Version>-windows-x64.zip        version directory contents at archive root (System32 tar.exe)
#   rapp-<Version>-windows-x64-setup.exe  Inno Setup 6.4.3 installer
#   SHA256SUMS                            hashes of the zip and setup.exe
#   latest.json                           windows-x64 update manifest
#   BUILD-INFO.json                       versions, commit, protocol, ConPTY, Inno Setup, signed
#
# Never tags, pushes, or uploads.
# Usage: scripts\package-windows.ps1 -Version <v> [-Notes <text>] [-HostNote <text>] [-Out .build\windows-dist]
# -Notes (default: env RAPP_RELEASE_NOTES, as package-macos.sh): written into latest.json as "notes". The release
# workflow sets it through the environment, which keeps quotes and line breaks that a powershell.exe argument loses.
# -HostNote (default: env RAPP_HOST_NOTE): one line for the Host once its device is on this version, written into
# latest.json as "host" (reliability step 1 section 5.2); empty, latest.json has no "host".
# Windows PowerShell 5.1; ASCII only.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [string]$Notes = $env:RAPP_RELEASE_NOTES,
    [string]$HostNote = $env:RAPP_HOST_NOTE,
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

$repo = Split-Path -Parent $PSScriptRoot
$rust = Join-Path $repo 'rust'
$gui = Join-Path $repo 'gui'
if ($Out -eq '') { $Out = Join-Path $repo '.build\windows-dist' }
$stageRoot = Join-Path $Out '.stage'

$conptyVersion = '1.25.261109001'
$innoVersion = '6.4.3'

$sys32 = [Environment]::GetFolderPath('System')
$tarExe = Join-Path $sys32 'tar.exe'
if (-not (Test-Path -LiteralPath $tarExe)) {
    throw "package: System32 tar.exe not found at $tarExe"
}

function Write-Utf8NoBom([string]$path, [string]$text) {
    $parent = Split-Path -Parent $path
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    [System.IO.File]::WriteAllText($path, $text, (New-Object System.Text.UTF8Encoding $false))
}

function Get-Sha256([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-ProtocolVersion {
    $protoFile = Join-Path $rust 'client-core\src\protocol.rs'
    foreach ($line in Get-Content -LiteralPath $protoFile) {
        if ($line -match '^\s*pub\s+const\s+VERSION\s*:\s*u8\s*=\s*(\d+)\s*;') {
            return [int]$Matches[1]
        }
    }
    throw "package: could not read protocol VERSION from $protoFile"
}

function Escape-JsonString([string]$s) {
    if ($null -eq $s) { return '' }
    $sb = New-Object System.Text.StringBuilder
    foreach ($ch in $s.ToCharArray()) {
        $code = [int]$ch
        switch ($ch) {
            '\' { [void]$sb.Append('\\') }
            '"' { [void]$sb.Append('\"') }
            "`n" { [void]$sb.Append('\n') }
            "`r" { [void]$sb.Append('\r') }
            "`t" { [void]$sb.Append('\t') }
            default {
                if ($code -lt 32) {
                    [void]$sb.Append(('\u{0:x4}' -f $code))
                } else {
                    [void]$sb.Append($ch)
                }
            }
        }
    }
    return $sb.ToString()
}

function Sign-File([string]$file, [string]$thumbprint, [string]$timestampUrl) {
    $signtool = Get-Command 'signtool.exe' -ErrorAction SilentlyContinue
    if ($null -eq $signtool) {
        throw 'package: RAPP_SIGN_THUMBPRINT is set but signtool.exe is not on PATH'
    }
    & $signtool.Source sign /fd SHA256 /tr $timestampUrl /td SHA256 /sha1 $thumbprint $file
    if ($LASTEXITCODE -ne 0) {
        throw "package: signtool failed on $file (exit $LASTEXITCODE)"
    }
}

# 1. Ensure Flutter Windows release output exists.
$flutterOut = Join-Path $gui 'build\windows\x64\runner\Release'
$hasGui = (Test-Path -LiteralPath (Join-Path $flutterOut 'rapp-gui.exe')) -or
          (Test-Path -LiteralPath (Join-Path $flutterOut 'rapp.exe'))
$flutterCmd = if ($env:FLUTTER) { $env:FLUTTER } else { 'flutter' }
if (-not (Get-Command $flutterCmd -ErrorAction SilentlyContinue)) {
    if (Test-Path -LiteralPath 'D:\tools\flutter\bin\flutter.bat') {
        $env:PATH = "D:\tools\flutter\bin;$env:PATH"
    }
}
if (-not $hasGui) {
    Write-Host 'package: building Flutter Windows release...'
    Push-Location -LiteralPath $gui
    try {
        & $flutterCmd build windows --release
        if ($LASTEXITCODE -ne 0) { throw "flutter build windows --release exited $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

# 2. Stage Release + Gui into scratch stage directory.
if (Test-Path -LiteralPath $stageRoot) { Remove-Item -LiteralPath $stageRoot -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Out | Out-Null

& powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'stage-windows.ps1') -Release -Gui -Out $stageRoot
if ($LASTEXITCODE -ne 0) {
    throw "package: stage-windows.ps1 exited $LASTEXITCODE"
}

$stagedCurrent = (Get-Content -LiteralPath (Join-Path $stageRoot 'current') -Raw).Trim()
$stagedAppDir = Join-Path $stageRoot $stagedCurrent
$targetAppName = "app-$Version"
$appDir = Join-Path $stageRoot $targetAppName
if ($stagedCurrent -ne $targetAppName) {
    Move-Item -LiteralPath $stagedAppDir -Destination $appDir -Force
}

# 3. Strip any debug / link artifacts and write VERSION.
Get-ChildItem -LiteralPath $appDir -Recurse -File | Where-Object {
    $_.Extension -in @('.pdb', '.ilk', '.exp', '.lib')
} | Remove-Item -Force
Write-Utf8NoBom (Join-Path $appDir 'VERSION') "$Version`n"

# 4. Optional code signing (only when RAPP_SIGN_THUMBPRINT is set).
$thumb = if ($env:RAPP_SIGN_THUMBPRINT) { $env:RAPP_SIGN_THUMBPRINT.Trim() } else { '' }
$tsUrl = if ($env:RAPP_SIGN_TIMESTAMP) { $env:RAPP_SIGN_TIMESTAMP.Trim() } else { 'http://timestamp.digicert.com' }
$signed = $false
if ($thumb -ne '') {
    $signed = $true
    Write-Host "package: signing binaries with thumbprint $thumb"
    $toSign = @(
        'rapp-gui.exe', 'rapp-svc.exe', 'rapp-service.exe', 'rapp-hub.exe',
        'rapp-host.exe', 'rapp-session.exe', 'rapp-term.exe', 'rapp-speech.exe', 'rapp-cli.exe'
    )
    foreach ($name in $toSign) {
        $p = Join-Path $appDir $name
        if (Test-Path -LiteralPath $p) { Sign-File $p $thumb $tsUrl }
    }
    Get-ChildItem -LiteralPath $appDir -Filter '*_plugin.dll' -File | ForEach-Object {
        Sign-File $_.FullName $thumb $tsUrl
    }
} else {
    Write-Host 'package: signing skipped (RAPP_SIGN_THUMBPRINT not set; unsigned build)'
}

# 5. Write FILES.sha256 covering every file inside app-<Version>\ (sorted, POSIX slashes).
$files = Get-ChildItem -LiteralPath $appDir -Recurse -File | Where-Object {
    $_.Name -ne 'FILES.sha256' -and $_.Name -ne '.complete'
} | ForEach-Object {
    $rel = $_.FullName.Substring($appDir.Length).TrimStart('\').Replace('\', '/')
    [PSCustomObject]@{ Rel = $rel; Full = $_.FullName }
} | Sort-Object -Property Rel

$sumLines = New-Object System.Collections.Generic.List[string]
foreach ($f in $files) {
    $h = Get-Sha256 $f.Full
    $sumLines.Add("$h  $($f.Rel)")
}
Write-Utf8NoBom (Join-Path $appDir 'FILES.sha256') (($sumLines -join "`n") + "`n")

# 6. Create rapp-<Version>-windows-x64.zip using System32 tar.exe.
$zipName = "rapp-$Version-windows-x64.zip"
$zipPath = Join-Path $Out $zipName
if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
& $tarExe -a -cf $zipPath -C $appDir .
if ($LASTEXITCODE -ne 0) {
    throw "package: System32 tar.exe -a -cf exited $LASTEXITCODE"
}

# 7. Build rapp-<Version>-windows-x64-setup.exe with pinned Inno Setup 6.4.3.
$iscc = (& powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'fetch-innosetup.ps1') -PrintPath | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $iscc)) {
    throw "package: fetch-innosetup.ps1 failed to locate ISCC.exe"
}
$setupName = "rapp-$Version-windows-x64-setup.exe"
$setupPath = Join-Path $Out $setupName
if (Test-Path -LiteralPath $setupPath) { Remove-Item -LiteralPath $setupPath -Force }

$issPath = Join-Path $repo 'installer\windows\rapp.iss'
$signedStr = if ($signed) { 'true' } else { 'false' }
& $iscc "/DAppVersion=$Version" "/DStageAppDir=$appDir" "/DOutDir=$Out" "/DSigned=$signedStr" $issPath
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $setupPath)) {
    throw "package: ISCC.exe failed (exit $LASTEXITCODE)"
}
if ($signed) {
    Sign-File $setupPath $thumb $tsUrl
}

# 8. Write SHA256SUMS.
$zipSha = Get-Sha256 $zipPath
$zipSize = (Get-Item -LiteralPath $zipPath).Length
$setupSha = Get-Sha256 $setupPath
$shaLines = @(
    "$setupSha  $setupName",
    "$zipSha  $zipName"
) | Sort-Object
Write-Utf8NoBom (Join-Path $Out 'SHA256SUMS') (($shaLines -join "`n") + "`n")

# 9. Write latest.json (windows-x64).
$publishedAt = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
$releaseBase = if ($env:RAPP_RELEASE_BASE) {
    $env:RAPP_RELEASE_BASE.TrimEnd('/')
} else {
    "https://github.com/wizlijun/rapp/releases/download/v$Version"
}
$assetUrl = "$releaseBase/$zipName"
$hostItem = if ($HostNote) { "`n  `"host`": `"$(Escape-JsonString $HostNote)`"," } else { '' }
$latestJson = @"
{
  "version": "$(Escape-JsonString $Version)",
  "published_at": "$(Escape-JsonString $publishedAt)",
  "notes": "$(Escape-JsonString $Notes)",$hostItem
  "assets": {
    "windows-x64": {
      "url": "$(Escape-JsonString $assetUrl)",
      "sha256": "$(Escape-JsonString $zipSha)",
      "size": $zipSize
    }
  }
}
"@
Write-Utf8NoBom (Join-Path $Out 'latest.json') ($latestJson.Replace("`r`n", "`n") + "`n")

# 10. Write BUILD-INFO.json.
$commit = (& git -C $repo rev-parse --short=12 HEAD 2>$null | Out-String).Trim()
$rustcVer = (& rustc --version 2>$null | Out-String).Trim()
$flutterVer = ''
if (Get-Command $flutterCmd -ErrorAction SilentlyContinue) {
    $rawFlutter = ((& $flutterCmd --version --machine 2>$null) -join "`n")
    try {
        $fj = ConvertFrom-Json $rawFlutter
        if ($fj.frameworkVersion) {
            $flutterVer = "Flutter $($fj.frameworkVersion) (engine $($fj.engineRevision))"
        }
    } catch {
        $line1 = ((& $flutterCmd --version 2>$null | Select-Object -First 1) | Out-String).Trim()
        $flutterVer = ($line1 -replace '[^\x20-\x7E]', '-').Trim()
    }
}
$protocol = Get-ProtocolVersion
$buildInfo = @"
{
  "version": "$(Escape-JsonString $Version)",
  "commit": "$(Escape-JsonString $commit)",
  "protocol": $protocol,
  "rustc": "$(Escape-JsonString $rustcVer)",
  "flutter": "$(Escape-JsonString $flutterVer)",
  "conpty": "$(Escape-JsonString $conptyVersion)",
  "innosetup": "$(Escape-JsonString $innoVersion)",
  "signed": $signedStr,
  "built_at": "$(Escape-JsonString $publishedAt)"
}
"@
Write-Utf8NoBom (Join-Path $Out 'BUILD-INFO.json') ($buildInfo.Replace("`r`n", "`n") + "`n")

# Clean scratch stage dir.
Remove-Item -LiteralPath $stageRoot -Recurse -Force

Write-Host "package: ok $Out (version=$Version signed=$signedStr)"
exit 0
