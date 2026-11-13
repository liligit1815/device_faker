param(
    [Parameter(Mandatory = $true)][ValidatePattern('^[A-Za-z0-9.:_-]+$')][string]$Serial,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-f]{64}$')][string]$ExpectedSigner,
    [Parameter(Mandatory = $true)][ValidateRange(10000, 98999)][int]$ExpectedUid,
    [string]$Adb = 'adb'
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$remote = '/data/local/tmp/device-faker-ext-probe-20261107'
Push-Location $repo
try {
    & $Adb -s $Serial shell am force-stop io.github.liligit1815.devicefaker.appprobe
    if ($LASTEXITCODE -ne 0) { throw 'Dedicated test APK could not be stopped' }
    foreach ($pair in @(@('artifacts/probe/snapshot_probe', 'snapshot_probe'), @('artifacts/identity/identity.dex', 'identity.dex'))) {
        & $Adb -s $Serial push $pair[0] "$remote/$($pair[1])"
        if ($LASTEXITCODE -ne 0) { throw 'Snapshot probe transfer failed' }
    }
    & $Adb -s $Serial shell "chmod 755 $remote/snapshot_probe"
    if ($LASTEXITCODE -ne 0) { throw 'Snapshot probe permission setup failed' }
    $log = 'artifacts/validation/snapshot-device-probe.log'
    & $Adb -s $Serial shell "su -c 'timeout 45 $remote/snapshot_probe --suite $remote/identity.dex $ExpectedUid $ExpectedSigner'" > $log 2>&1
    $result = $LASTEXITCODE
    Get-Content $log
    if ($result -ne 0 -or !(Select-String -Path $log -Pattern '^SNAPSHOT_SUITE_OK ')) { throw "Snapshot probe failed (exit $result)" }
} finally { Pop-Location }
