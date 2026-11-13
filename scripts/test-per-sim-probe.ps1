param([Parameter(Mandatory = $true)][string]$Serial)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo
try {
    $phoneKeys = @('imei','meid','imsi','phone_number','device_id','sim_serial','sim_operator','sim_operator_name','sim_country_iso','sim_state','network_operator','network_operator_name','network_country_iso','network_type','phone_type')
    foreach ($case in @('dual','slots-only','sparse','inherit','empty','subscription-failure')) {
        $profile = Get-Content runtime/tests/profile.json -Raw | ConvertFrom-Json
        $common = @{ sim_serial='89111111111111111111'; sim_operator='00101'; sim_operator_name='DF Common SIM'; sim_country_iso='cn'; sim_state=10; network_operator='00102'; network_operator_name='DF Common Network'; network_country_iso='cn' }
        foreach ($key in $common.Keys) { $profile | Add-Member NoteProperty $key $common[$key] -Force }
        $profile | Add-Member NoteProperty gsf_id '18446744073709551615'
        $zero = @{ imei='001234567890123'; meid='00123456789ABC'; imsi='001001234567890'; phone_number='+15550000001'; sim_serial='89222222222222222222'; sim_operator='00103'; sim_operator_name='DF SIM Zero'; sim_country_iso='us'; sim_state=2; network_operator='00104'; network_operator_name='DF Network Zero'; network_country_iso='us'; network_type=13; phone_type=1 }
        $one = @{ imei='002234567890123'; meid='00223456789ABC'; imsi='002001234567890'; phone_number='+15550000002'; device_id='DF SLOT ONE'; sim_serial='89333333333333333333'; sim_operator='002005'; sim_operator_name='DF SIM One'; sim_country_iso='gb'; sim_state=10; network_operator='002006'; network_operator_name='DF Network One'; network_country_iso='gb'; network_type=3; phone_type=2 }
        $slots = @{ '0'=$zero; '1'=$one }
        switch ($case) {
            'slots-only' { foreach($key in $phoneKeys) { $profile.PSObject.Properties.Remove($key) } }
            'sparse' { $slots = @{ '0'=@{imsi='003001234567890'; sim_state=0}; '1'=@{imei='003234567890123'; phone_number='+15550000003'; network_type=0} } }
            'inherit' { $slots = @{ '1'=@{imei='004234567890123'}; '7'=@{imsi='007001234567890'; sim_serial='89777777777777777777'} } }
            'empty' { $slots = @{} }
        }
        $profile | Add-Member NoteProperty sim_slots $slots
        $profilePath = "artifacts/probe/per-sim-$case.json"
        $logPath = "artifacts/validation/per-sim-$case.log"
        $profile | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $profilePath
        $subscriptionMode = if ($case -eq 'subscription-failure') { 'fail' } else { 'full' }
        & "$PSScriptRoot/test-device-probe.ps1" -Serial $Serial -Telephony -SubscriptionMode $subscriptionMode -ProfilePath $profilePath -LogPath $logPath | Out-Null
        $text = Get-Content -LiteralPath $logPath -Raw
        if ($case -eq 'subscription-failure') {
            if ($text -notmatch 'failures=1; pending=\[.*sim_slots') { throw 'Missing per-SIM partial failure diagnostic' }
        } elseif ($text -notmatch 'failures=0; pending=\[\]') { throw "Incomplete per-SIM install: $case" }
        if ($text -notmatch 'per_sim=true' -or $text -notmatch 'PASS \d+ subscription checks') { throw "Missing per-SIM checks: $case" }
        Select-String -LiteralPath $logPath -Pattern '^PASS ' | ForEach-Object { "$case : $($_.Line)" }
    }
} finally { Pop-Location }
