param([Parameter(Mandatory = $true)][ValidatePattern('^[A-Za-z0-9.:_-]+$')][string]$Serial,
      [string]$Adb = 'adb',
      [string]$LogPath = 'artifacts/validation/session-device-probe.log')
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$runId = Get-Date -Format 'yyyyMMddHHmmssfff'
$remote = '/data/local/tmp/device-faker-ext-session-probe'
Push-Location $repo
try {
    & $Adb -s $Serial push 'artifacts/probe/session_probe' $remote
    if ($LASTEXITCODE -ne 0) { throw 'Session probe transfer failed' }
    & $Adb -s $Serial shell "chmod 755 $remote"
    if ($LASTEXITCODE -ne 0) { throw 'Session probe setup failed' }
    try {
        & $Adb -s $Serial shell "su -c 'timeout 60 $remote --run $runId'" > $LogPath 2>&1
        $result = $LASTEXITCODE
        Get-Content $LogPath
        if ($result -ne 0 -or !(Select-String -Path $LogPath -Pattern '^SESSION_PROBE_OK$')) {
            throw "Session probe failed (exit $result); run ID $runId"
        }
    } finally {
        & $Adb -s $Serial shell "su -c 'timeout 15 $remote --cleanup $runId'" > "$LogPath.cleanup" 2>&1
        $cleanupResult = $LASTEXITCODE
        Get-Content "$LogPath.cleanup"
        if ($cleanupResult -ne 0) { throw "Probe cleanup pending; run ID $runId" }
    }
    $foregroundRemote = "$remote-foreground"
    & $Adb -s $Serial push 'artifacts/probe/foreground_probe' $foregroundRemote
    if ($LASTEXITCODE -ne 0) { throw 'Foreground probe transfer failed' }
    & $Adb -s $Serial shell "chmod 755 $foregroundRemote"
    if ($LASTEXITCODE -ne 0) { throw 'Foreground probe setup failed' }
    & $Adb -s $Serial shell "su -c 'timeout 30 $foregroundRemote'" > "$LogPath.foreground" 2>&1
    $foregroundResult = $LASTEXITCODE
    Get-Content "$LogPath.foreground"
    if ($foregroundResult -ne 0 -or !(Select-String -Path "$LogPath.foreground" -Pattern '^FOREGROUND_PROBE_OK ')) {
        throw "Foreground probe failed (exit $foregroundResult)"
    }
} finally {
    Pop-Location
}
