param([Parameter(Mandatory = $true)][string]$Serial)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo
try {
    foreach ($case in @('configured','leading-zero','unconfigured','fail')) {
        $profile = Get-Content -LiteralPath 'runtime/tests/profile.json' -Raw | ConvertFrom-Json
        if ($case -eq 'leading-zero') { $profile.android_id = '0000000000000001' }
        if ($case -eq 'unconfigured') { $profile.PSObject.Properties.Remove('android_id') }
        $profilePath = "artifacts/probe/android-id-$case.json"
        $logPath = "artifacts/validation/android-id-$case.log"
        $profile | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $profilePath
        $mode = if ($case -eq 'fail') { 'fail' } else { 'normal' }
        & "$PSScriptRoot/test-device-probe.ps1" -Serial $Serial -AndroidIdMode $mode -ProfilePath $profilePath -LogPath $logPath | Out-Null
        $text = Get-Content -LiteralPath $logPath -Raw
        if ($case -eq 'fail') {
            if ($text -notmatch 'failures=1; pending=\[android_id\]') { throw 'Missing Android ID partial-install diagnostic' }
        } elseif ($text -notmatch 'failures=0; pending=\[\]') { throw "Incomplete install: $case" }
        $expected = if ($case -eq 'unconfigured') { 'unconfigured' } elseif ($case -eq 'fail') { 'fail' } else { 'configured' }
        if ($text -notmatch "PASS \d+ Android ID checks; mode=$expected;") { throw "Missing Android ID checks: $case" }
        Select-String -LiteralPath $logPath -Pattern '^PASS ' | ForEach-Object { "$case : $($_.Line)" }
    }
} finally { Pop-Location }
