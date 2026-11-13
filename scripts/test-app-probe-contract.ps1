$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/app-probe-contract.ps1"
$count = 0
function Report([string]$Outcome) {
    [pscustomobject]@{ checks = @([pscustomobject]@{name='synthetic phone query';telephony=$true;outcome=$Outcome}) }
}
foreach ($case in @(
    @('denied','denied',$true), @('null','null',$true), @('empty','empty',$true), @('sentinel_0','sentinel_0',$true),
    @('available_other','matched',$true), @('matched','matched',$true),
    @('denied','matched',$false), @('null','matched',$false), @('empty','matched',$false), @('sentinel_0','matched',$false),
    @('null','empty',$false), @('available_other','denied',$false), @('available_other','available_other',$false), @('unknown','matched',$false)
)) {
    $accepted = $true
    try { Assert-TelephonyProbeContract -Baseline (Report $case[0]) -Report (Report $case[1]) }
    catch { $accepted = $false }
    if ($accepted -ne $case[2]) { throw "Unexpected report validation: $($case[0]) -> $($case[1])" }
    $count++
}
try { Assert-TelephonyProbeContract -Baseline ([pscustomobject]@{checks=@()}) -Report (Report 'matched'); throw 'Missing baseline accepted' }
catch { if ($_.Exception.Message -eq 'Missing baseline accepted') { throw } }
$count++
"PASS $count app-report contract cases; a matching fake value never excuses a prior permission denial"
