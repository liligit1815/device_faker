param([Parameter(Mandatory = $true)][string]$Serial,
      [ValidateRange(0,18)][int]$StartAtCase = 0)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo
try {
    $cases = @()
    for ($state = 0; $state -le 11; $state++) {
        $cases += [pscustomobject]@{ State = $state; Phone = $state % 4; Explicit = $false }
    }
    for ($phone = 0; $phone -le 3; $phone++) {
        $cases += [pscustomobject]@{ State = 10; Phone = $phone; Explicit = $true }
    }
    foreach ($identifiers in @('both', 'imei', 'meid')) {
        $cases += [pscustomobject]@{ State = 10; Phone = -1; Explicit = $false; Identifiers = $identifiers }
    }
    for ($index = $StartAtCase; $index -lt $cases.Count; $index++) {
        $case = $cases[$index]
        $name = "telephony-contract-$($case.State)-$($case.Phone)-$($case.Explicit)$($case.Identifiers)"
        $profile = Get-Content runtime/tests/profile.json -Raw | ConvertFrom-Json
        $profile.phone_type = $case.Phone
        if ($case.Phone -eq -1) { $profile.PSObject.Properties.Remove('phone_type') }
        if ($case.Identifiers -eq 'imei') { $profile.PSObject.Properties.Remove('meid') }
        if ($case.Identifiers -eq 'meid') { $profile.PSObject.Properties.Remove('imei') }
        $profile | Add-Member NoteProperty sim_state $case.State
        $profile | Add-Member NoteProperty gsf_id '18446744073709551615'
        if ($case.Explicit) { $profile | Add-Member NoteProperty device_id 'DF Explicit ID' }
        $profilePath = "artifacts/probe/$name.json"
        $log = "artifacts/validation/$name.log"
        $profile | ConvertTo-Json | Set-Content -Encoding utf8 $profilePath
        & "$PSScriptRoot/test-device-probe.ps1" -Serial $Serial -Telephony -ProfilePath $profilePath -LogPath $log | Out-Null
        $text = Get-Content $log -Raw
        if ($text -notmatch 'failures=0; pending=\[\]' -or $text -notmatch 'PASS \d+ telephony checks' -or $text -notmatch 'PASS 106 GSF cursor checks') {
            throw "Incomplete telephony probe: $log"
        }
        Select-String -Path $log -Pattern '^PASS ' | ForEach-Object { "$name : $($_.Line)" }
    }
} finally { Pop-Location }
