param([Parameter(Mandatory = $true)][string]$Serial)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo
try {
    foreach ($mode in @('full','mnc3','serial','phone','operator','name','country','none','fail')) {
        $profile = Get-Content runtime/tests/profile.json -Raw | ConvertFrom-Json
        $profile.PSObject.Properties.Remove('phone_number')
        $values = @{sim_serial='00123456789012345678';phone_number='+8613800000000';sim_operator='00101';sim_operator_name='测试运营商🙂';sim_country_iso='us'}
        $one = @{serial='sim_serial';phone='phone_number';operator='sim_operator';name='sim_operator_name';country='sim_country_iso'}
        foreach ($key in $values.Keys) {
            if ($mode -in @('full','mnc3','fail') -or $one[$mode] -eq $key) { $profile | Add-Member NoteProperty $key $values[$key] }
        }
        if ($mode -eq 'mnc3') { $profile.sim_operator = '001007' }
        $path = "artifacts/probe/subscription-$mode.json"
        $log = "artifacts/validation/subscription-contract-$mode.log"
        $profile | ConvertTo-Json | Set-Content -Encoding utf8 $path
        & "$PSScriptRoot/test-device-probe.ps1" -Serial $Serial -SubscriptionMode $mode -ProfilePath $path -LogPath $log | Out-Null
        $text = Get-Content $log -Raw
        if ($text -notmatch 'PASS \d+ subscription checks') { throw "Subscription views failed: $log" }
        if ($mode -eq 'fail') {
            if ($text -notmatch 'failures=1; pending=\[phone_number, sim_country_iso, sim_operator, sim_operator_name, sim_serial\]') {
                throw "Failed group was not reported as pending: $log"
            }
        } elseif ($text -notmatch 'failures=0; pending=\[\]') { throw "Incomplete subscription install: $log" }
        Select-String -Path $log -Pattern '^PASS |DeviceFakerRuntime: hooks' | ForEach-Object { "$mode : $($_.Line)" }
    }
} finally { Pop-Location }
