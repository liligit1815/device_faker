# Report validation only. This file never communicates with a device.
function Assert-TelephonyProbeContract {
    param([Parameter(Mandatory = $true)]$Report, [Parameter(Mandatory = $true)]$Baseline)
    $baselineChecks = @{}
    foreach ($check in $Baseline.checks) { $baselineChecks[$check.name] = $check }
    foreach ($check in $Report.checks) {
        if (!$check.telephony) { continue }
        $previous = $baselineChecks[$check.name]
        if (!$previous -or !$previous.telephony) { throw "Missing telephony baseline: $($check.name)" }
        $unavailable = $previous.outcome -in @('denied', 'null', 'empty') -or $previous.outcome -match '^sentinel_[0-9]+$'
        if ($unavailable) {
            # A newly matching value is also wrong if the unconfigured call was
            # denied or unavailable. Do not reward a permission bypass.
            if ($check.outcome -ne $previous.outcome) { throw "Telephony original unavailable result changed: $($check.name)" }
        } elseif ($previous.outcome -notin @('matched', 'available_other') -or $check.outcome -ne 'matched') {
            throw "Readable telephony value did not match the profile: $($check.name)"
        }
    }
}
