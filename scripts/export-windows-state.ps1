# Exports every system setting touched by rApp installation (spec 12.2) into one sorted
# text file for before/after diffing on a test VM.
#
# Usage: scripts\export-windows-state.ps1 -Out <file>
# Windows PowerShell 5.1; ASCII only.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Out
)
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

$sys32 = [Environment]::GetFolderPath('System')
$scExe = Join-Path $sys32 'sc.exe'
$netshExe = Join-Path $sys32 'netsh.exe'
$icaclsExe = Join-Path $sys32 'icacls.exe'

$lines = New-Object System.Collections.Generic.List[string]
function Add-Line([string]$s) {
    $lines.Add($s)
}

function Dump-RegKey([string]$label, [string]$hiveName, [string]$subKey) {
    Add-Line "=== REG:$label ==="
    try {
        $hive = if ($hiveName -eq 'HKLM') {
            [Microsoft.Win32.RegistryHive]::LocalMachine
        } else {
            [Microsoft.Win32.RegistryHive]::CurrentUser
        }
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive, [Microsoft.Win32.RegistryView]::Registry64)
        $key = $base.OpenSubKey($subKey, $false)
        if ($null -eq $key) {
            Add-Line "<absent>"
            $base.Dispose()
            return
        }
        try {
            $names = @($key.GetValueNames() | Sort-Object)
            foreach ($n in $names) {
                $kind = $key.GetValueKind($n)
                $val = $key.GetValue($n, '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
                $dispName = if ($n -eq '') { '(Default)' } else { $n }
                Add-Line "$dispName [$kind] = $val"
            }
        } finally {
            $key.Dispose()
            $base.Dispose()
        }
    } catch {
        Add-Line "<error: $($_.Exception.Message)>"
    }
}

function Dump-RegValue([string]$label, [string]$hiveName, [string]$subKey, [string]$valueName) {
    Add-Line "=== REGVAL:$label ==="
    try {
        $hive = if ($hiveName -eq 'HKLM') {
            [Microsoft.Win32.RegistryHive]::LocalMachine
        } else {
            [Microsoft.Win32.RegistryHive]::CurrentUser
        }
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive, [Microsoft.Win32.RegistryView]::Registry64)
        $key = $base.OpenSubKey($subKey, $false)
        if ($null -eq $key) {
            Add-Line "<absent>"
            $base.Dispose()
            return
        }
        try {
            $val = $key.GetValue($valueName, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            if ($null -eq $val) {
                Add-Line "<absent>"
            } else {
                $kind = $key.GetValueKind($valueName)
                Add-Line "$valueName [$kind] = $val"
            }
        } finally {
            $key.Dispose()
            $base.Dispose()
        }
    } catch {
        Add-Line "<error: $($_.Exception.Message)>"
    }
}

function Dump-Dir([string]$label, [string]$path) {
    Add-Line "=== DIR:$label ($path) ==="
    if (-not (Test-Path -LiteralPath $path)) {
        Add-Line "<absent>"
        return
    }
    $items = Get-ChildItem -LiteralPath $path -Force -Recurse -ErrorAction SilentlyContinue |
        ForEach-Object { $_.FullName.Substring($path.Length).TrimStart('\') } |
        Sort-Object
    foreach ($it in $items) { Add-Line "  $it" }
    Add-Line "--- ACL:$label ---"
    $aclOut = & $icaclsExe $path 2>&1 | ForEach-Object { "$_" }
    foreach ($l in $aclOut) {
        if ($l -notmatch 'Successfully processed') { Add-Line "  $l" }
    }
}

# 1. Windows service `rapp`
Add-Line "=== SERVICE:rapp ==="
$scQc = & $scExe qc rapp 2>&1 | ForEach-Object { "$_" }
if ($LASTEXITCODE -ne 0) {
    Add-Line "<absent>"
} else {
    foreach ($l in $scQc) { Add-Line $l }
    $scQf = & $scExe qfailure rapp 2>&1 | ForEach-Object { "$_" }
    foreach ($l in $scQf) { Add-Line $l }
}

# 2. Registry places (settings, Run, Uninstall, SAS policy, PATHs)
Dump-RegKey 'HKLM\Software\rapp' 'HKLM' 'Software\rapp'
Dump-RegKey 'HKCU\Software\rapp' 'HKCU' 'Software\rapp'
Dump-RegValue 'HKCU\Run\rapp' 'HKCU' 'Software\Microsoft\Windows\CurrentVersion\Run' 'rapp'
Dump-RegKey 'HKLM\Uninstall\rapp' 'HKLM' 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A9C5F7D2-8B1E-4E6A-9D3C-7F2E1A8B4C6D}_is1'
Dump-RegKey 'HKCU\Uninstall\rapp' 'HKCU' 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A9C5F7D2-8B1E-4E6A-9D3C-7F2E1A8B4C6D}_is1'
Dump-RegValue 'SASPolicy' 'HKLM' 'SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' 'SoftwareSASGeneration'
Dump-RegValue 'SystemPath' 'HKLM' 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment' 'Path'
Dump-RegValue 'UserPath' 'HKCU' 'Environment' 'Path'

# 3. Start Menu shortcuts
Add-Line "=== SHORTCUTS ==="
$allLnk = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'rApp.lnk'
$usrLnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'rApp.lnk'
Add-Line "all-users: $(Test-Path -LiteralPath $allLnk)"
Add-Line "current-user: $(Test-Path -LiteralPath $usrLnk)"

# 4. Firewall rules mentioning rapp
Add-Line "=== FIREWALL ==="
$fw = & $netshExe advfirewall firewall show rule name=rapp verbose 2>&1 | ForEach-Object { "$_" }
if ($LASTEXITCODE -ne 0) {
    Add-Line "<absent>"
} else {
    foreach ($l in $fw) { Add-Line $l }
}

# 5. Install and data directories
$pf = [Environment]::GetFolderPath('ProgramFiles')
$localApp = [Environment]::GetFolderPath('LocalApplicationData')
$progData = [Environment]::GetFolderPath('CommonApplicationData')
Dump-Dir 'InstallSystem' (Join-Path $pf 'rapp')
Dump-Dir 'InstallUser' (Join-Path $localApp 'Programs\rapp')
Dump-Dir 'ProgramDataRapp' (Join-Path $progData 'rapp')
Dump-Dir 'LocalUpdateCache' (Join-Path $localApp 'rapp\update')
Dump-Dir 'LocalSpeechCache' (Join-Path $localApp 'rapp\speech')

$parent = Split-Path -Parent $Out
if ($parent -and -not (Test-Path -LiteralPath $parent)) {
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
}
[System.IO.File]::WriteAllText($Out, (($lines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))
Write-Host "export: ok $Out"
exit 0
