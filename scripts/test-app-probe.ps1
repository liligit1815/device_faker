param([Parameter(Mandatory = $true)][string]$Serial,
      [ValidateSet('baseline', 'profile')][string]$Expected = 'profile',
      [ValidatePattern('^[a-z0-9-]+$')][string]$LogPrefix = 'app',
      [switch]$Services,
      [switch]$PhonePermissions,
      [switch]$Control,
      [string]$Adb = 'adb')
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot/app-probe-contract.ps1"
$package = if ($Control) { 'io.github.liligit1815.devicefaker.appcontrol' } else { 'io.github.liligit1815.devicefaker.appprobe' }
if ($Control -and $Expected -ne 'baseline') { throw 'The control application must remain unselected' }
$kind = if ($Control) { 'control' } else { 'app' }
$apk = Join-Path $repo "artifacts/app-probe/device-faker-$kind-probe.apk"
$apkHash = (Get-FileHash -LiteralPath $apk -Algorithm SHA256).Hash.ToLowerInvariant()
try {
$baselines = @{}
if ($Expected -eq 'profile') {
    foreach ($probeProcess in @('main', 'worker')) {
        $baseline = Get-Content -LiteralPath (Join-Path $repo "artifacts/validation/$LogPrefix-baseline-$probeProcess.json") -Raw | ConvertFrom-Json
        if ($baseline.contract_version -ne 2 -or $baseline.process -ne $probeProcess -or $baseline.probe_device -ne $Serial -or $baseline.probe_apk_sha256 -ne $apkHash -or $baseline.phone_permissions -ne [bool]$PhonePermissions) {
            throw 'An unconfigured baseline from this device and the same probe APK is required before profile acceptance'
        }
        $baselines[$probeProcess] = $baseline
    }
}
& $Adb -s $Serial install -r -t $apk
if ($LASTEXITCODE -ne 0) { throw 'Probe installation failed' }
if ($Services) {
    foreach ($permission in @('android.permission.ACCESS_COARSE_LOCATION','android.permission.ACCESS_FINE_LOCATION')) {
        & $Adb -s $Serial shell pm grant $package $permission
        if ($LASTEXITCODE -ne 0) { throw 'Test location permission grant failed' }
    }
    & $Adb -s $Serial shell appops set $package android:mock_location allow
    if ($LASTEXITCODE -ne 0) { throw 'Test provider permission grant failed' }
}
foreach ($permission in @('android.permission.READ_PHONE_STATE','android.permission.READ_PHONE_NUMBERS')) {
    $operation = if ($PhonePermissions) { 'grant' } else { 'revoke' }
    & $Adb -s $Serial shell pm $operation $package $permission
    if ($LASTEXITCODE -ne 0) { throw 'Test phone permission setup failed' }
}
& $Adb -s $Serial shell am force-stop $package
if ($LASTEXITCODE -ne 0) { throw 'Probe stop failed' }
# Only report files owned by this test APK are removed. No app data reset.
& $Adb -s $Serial shell "su -c 'rm -f /data/user/0/$package/files/report-main.json /data/user/0/$package/files/report-worker.json /data/user/0/$package/files/core-report-main.json /data/user/0/$package/files/core-report-worker.json'"
if ($LASTEXITCODE -ne 0) { throw 'Probe report cleanup failed' }
& $Adb -s $Serial shell am start -W -n "$package/io.github.liligit1815.devicefaker.appprobe.MainActivity" --ez services $Services.ToString().ToLowerInvariant()
if ($LASTEXITCODE -ne 0) { throw 'Probe launch failed' }
$reports = @{}
for ($attempt = 0; $attempt -lt $(if ($Services) {120} else {40}) -and $reports.Count -lt 2; $attempt++) {
    foreach ($probeProcess in @('main', 'worker')) {
        if ($reports.ContainsKey($probeProcess)) { continue }
        $lines = & $Adb -s $Serial shell "su -c 'cat /data/user/0/$package/files/report-$probeProcess.json'" 2>&1
        if ($LASTEXITCODE -ne 0) { continue }
        try { $parsed = ($lines -join "`n") | ConvertFrom-Json } catch { continue }
        $parsed | Add-Member NoteProperty probe_device $Serial
        $parsed | Add-Member NoteProperty probe_apk_sha256 $apkHash
        $parsed | Add-Member NoteProperty phone_permissions ([bool]$PhonePermissions)
        $reports[$probeProcess] = $parsed
        [System.IO.File]::WriteAllText((Join-Path $repo "artifacts/validation/$LogPrefix-$Expected-$probeProcess.json"), ($parsed | ConvertTo-Json -Depth 10), [System.Text.UTF8Encoding]::new($false))
    }
    if ($reports.Count -lt 2) { Start-Sleep -Milliseconds 300 }
}
if ($reports.Count -ne 2) { throw 'Both ordinary application processes must produce reports' }
foreach ($probeProcess in @('main', 'worker')) {
    $report = $reports[$probeProcess]
    if ($report.fatal_type -or $report.contract_version -ne 2 -or $report.process -ne $probeProcess -or $report.uid % 100000 -lt 10000 -or $report.checks.Count -ne 39) {
        throw "Invalid ordinary-app report: $probeProcess"
    }
    if ($report.debuggable -ne $false -or $report.hidden_lookup_allowed -ne $false -or $report.lsposed_resident -or $report.selinux -notmatch '^u:r:untrusted_app') { throw "Unexpected application privileges: $probeProcess" }
    $checks = @{}
    foreach ($check in $report.checks) { $checks[$check.name] = $check.pass }
    if ($Expected -eq 'profile') {
        if ($report.failed -ne 0 -or !$checks['runtime injected without app loading it']) { throw "Profile checks failed in $probeProcess; inspect saved report" }
        Assert-TelephonyProbeContract -Report $report -Baseline $baselines[$probeProcess]
    } elseif ($checks['runtime injected without app loading it'] -or $checks['Build model'] -or !$checks['ordinary application UID'] -or !$checks['GPU real drawing']) {
        throw "Baseline is not an unconfigured ordinary application: $probeProcess"
    }
    if ($Expected -eq 'baseline') {
        foreach ($check in $report.checks) {
            if ($check.error_type) { throw "Unexpected baseline error: $($check.name)" }
            if (!$check.telephony -and $check.name -notin @('ordinary application UID','GPU filtered extension views','GPU real drawing') -and $check.pass) { throw "Synthetic value leaked into baseline: $($check.name)" }
        }
    }
    $preserved = @($report.checks | Where-Object { $_.telephony -and $_.pass -and $_.outcome -ne 'matched' }).Count
    $replaced = @($report.checks | Where-Object { $_.telephony -and $_.outcome -eq 'matched' }).Count
    Write-Output "$probeProcess`: $($report.passed) contract checks passed, $($report.failed) unmatched; telephony matched=$replaced unavailable=$preserved; expected=$Expected; UID=$($report.uid); PID=$($report.pid)"
    if ($Services) {
        $location = $report.system_location
        if (!$location.setup -or !$location.provider_removed -or !$location.input_preserved -or !$location.cancellation_preserved -or !$location.listener_removed) { throw "System location lifecycle failed in $probeProcess" }
        foreach ($delivery in @('listener','last','current')) {
            $value = $location.$delivery
            if (!$value.metadata -or ($Expected -eq 'profile' -and !$value.profile) -or ($Expected -eq 'baseline' -and !$value.fixture)) { throw "System location $delivery view failed in $probeProcess" }
        }
        if ($Expected -eq 'profile') {
            if ($baselines[$probeProcess].phone_permissions -ne [bool]$PhonePermissions) { throw 'Phone permission baseline does not match' }
            if ($location.cancellation_outcome -ne $baselines[$probeProcess].system_location.cancellation_outcome) { throw "Cancellation result changed in $probeProcess" }
            $gsfBaseline = $baselines[$probeProcess].gsf
            if ($gsfBaseline.outcome -eq 'value') {
                if ($report.gsf.outcome -ne 'value' -or !$report.gsf.profile -or !$report.gsf.buffer_consistent -or !$report.gsf.numeric_consistent) { throw "Real GSF view failed in $probeProcess" }
            } elseif ($report.gsf.outcome -ne $gsfBaseline.outcome) { throw "GSF unavailable result changed in $probeProcess" }
        }
        $wifi = $report.service_wifi
        if (!$wifi.queried -or !$wifi.present -or !$wifi.connected -or $wifi.ipv4_links -lt 1) { throw "Real Wi-Fi fixture unavailable in $probeProcess" }
        foreach ($view in @('profile','parcel_profile','mac_profile','links_profile')) {
            if ($wifi.$view -ne ($Expected -eq 'profile')) { throw "Real Wi-Fi $view check failed in $probeProcess" }
        }
        if ($Expected -eq 'profile' -and ($report.subscriptions.outcome -ne $baselines[$probeProcess].subscriptions.outcome -or $report.subscriptions.active_count -ne $baselines[$probeProcess].subscriptions.active_count)) { throw 'Subscription availability changed' }
        Write-Output "$probeProcess`: real system location listener/current/last and cleanup passed; GSF=$($report.gsf.outcome), profile=$($report.gsf.profile)"
        Write-Output "$probeProcess`: real Wi-Fi service/parcel, interface MAC and LinkProperties IPv4 passed; subscriptions=$($report.subscriptions.outcome), active=$($report.subscriptions.active_count)"
    }
}
if ($reports.main.pid -eq $reports.worker.pid -or $reports.main.uid -ne $reports.worker.uid) { throw 'Main/worker process isolation mismatch' }
Write-Output "PASS ordinary-app $Expected checks in two separate processes"
} finally {
& $Adb -s $Serial shell am force-stop $package
if ($LASTEXITCODE -ne 0) { throw 'Probe final stop failed' }
if ($Services) {
    # Remove only this test package's PID-scoped providers, including after a timeout.
    $installed = & $Adb -s $Serial shell pm list packages -U $package
    $installedUid = if (($installed -join "`n") -match "(?m)^package:$([regex]::Escape($package)) uid:(\d+)\s*$") { [int]$Matches[1] } else { -1 }
    foreach ($probeProcess in @('main', 'worker')) {
        $core = & $Adb -s $Serial shell "su -c 'cat /data/user/0/$package/files/core-report-$probeProcess.json'" 2>$null
        if ($LASTEXITCODE -ne 0) { continue }
        try { $coreReport = ($core -join "`n") | ConvertFrom-Json } catch { continue }
        if ($coreReport.uid -eq $installedUid -and $coreReport.pid -is [long] -and $coreReport.pid -gt 0) {
            & $Adb -s $Serial shell "su -c 'cmd location providers remove-test-provider df_acceptance_$($coreReport.uid)_$($coreReport.pid)'"
        }
    }
    & $Adb -s $Serial shell appops set $package android:mock_location default
}
}
