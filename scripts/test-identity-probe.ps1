param(
    [Parameter(Mandatory = $true)][ValidatePattern('^[A-Za-z0-9.:_-]+$')][string]$Serial,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-f]{64}$')][string]$ExpectedSigner,
    [Parameter(Mandatory = $true)][ValidateRange(10000, 98999)][int]$ExpectedUid,
    [string]$Adb = 'adb',
    [string]$LogPath = 'artifacts/validation/identity-device-probe.log'
)
# Standalone test only: no module installation, persistent module configuration or reboot.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$remote = '/data/local/tmp/device-faker-ext-probe-20261107'
Push-Location $repo
try {
    & $Adb -s $Serial shell "mkdir -p $remote"
    if ($LASTEXITCODE -ne 0) { throw 'Probe directory setup failed' }
    foreach ($item in @(@('artifacts/identity/identity.dex', 'identity.dex'), @('artifacts/probe/identity_probe', 'identity_probe'))) {
        & $Adb -s $Serial push $item[0] "$remote/$($item[1])"
        if ($LASTEXITCODE -ne 0) { throw 'Identity probe transfer failed' }
    }
    & $Adb -s $Serial shell "chmod 755 $remote/identity_probe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe permission setup failed' }
    & $Adb -s $Serial shell "su -c 'timeout 45 $remote/identity_probe --suite $remote/identity.dex io.github.liligit1815.devicefaker.appprobe $ExpectedUid $ExpectedSigner'" > $LogPath 2>&1
    $result = $LASTEXITCODE
    Get-Content $LogPath
    if ($result -ne 0 -or !(Select-String -Path $LogPath -Pattern '^IDENTITY_SUITE_OK ')) {
        throw "Identity probe failed (exit $result)"
    }
} finally { Pop-Location }
