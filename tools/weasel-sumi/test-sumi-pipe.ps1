# End-to-end smoke test simulating an adapted Weasel (Rime) Sumi candidate client
# against a running `rapp-gui.exe` with a focused writing panel.
param(
    [int]$PidTarget = 0
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

if ($PidTarget -le 0) {
    $proc = Get-Process -Name 'rapp-gui' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $proc) {
        Write-Error "rapp-gui.exe is not running. Start rApp and focus a writing panel first."
        exit 1
    }
    $PidTarget = $proc.Id
}

$pipeName = "com.notemd.sumi.candidates.v1.$PidTarget"
Write-Host "Connecting to \\.\pipe\$pipeName ..."

$client = New-Object System.IO.Pipes.NamedPipeClientStream('.', $pipeName, [System.IO.Pipes.PipeDirection]::InOut)
try {
    $client.Connect(2000)
    $writer = New-Object System.IO.StreamWriter($client, (New-Object System.Text.UTF8Encoding $false))
    $writer.AutoFlush = $true
    $reader = New-Object System.IO.StreamReader($client, [System.Text.Encoding]::UTF8)

    $writer.WriteLine('{"v":1,"type":"hello","context":"weasel-smoke-1"}')
    $readyLine = $reader.ReadLine()
    Write-Host "<- $readyLine"
    $ready = ConvertFrom-Json $readyLine
    if ($ready.type -ne 'ready' -or -not $ready.lease) {
        Write-Error "Host did not grant a Sumi lease (ensure writing panel is focused in foreground)."
        exit 1
    }

    $lease = $ready.lease
    $snap = @{
        v = 1
        type = 'snapshot'
        context = 'weasel-smoke-1'
        lease = $lease
        serial = '1'
        cursor = 0
        hasPrev = $false
        hasNext = $true
        candidates = @(
            @{ index = 0; label = '1'; text = '你好'; comment = '' },
            @{ index = 1; label = '2'; text = '拟好'; comment = '' },
            @{ index = 2; label = '3'; text = '霓虹'; comment = '' }
        )
    } | ConvertTo-Json -Depth 4 -Compress
    $writer.WriteLine($snap)
    $ackLine = $reader.ReadLine()
    Write-Host "<- $ackLine"

    Start-Sleep -Seconds 2
    $writer.WriteLine("{`"v`":1,`"type`":`"release`",`"context`":`"weasel-smoke-1`",`"lease`":`"$lease`"}")
    Write-Host "Sumi pipe smoke test succeeded."
} finally {
    $client.Dispose()
}
