param([Parameter(Mandatory = $true)][string]$Serial,
      [ValidateSet('direct','attached')][string]$Mode = 'attached',
      [ValidateSet('identity','full')][string]$Profile = 'identity',
      [ValidateSet('observe','passed')][string]$Expected = 'passed',
      [string]$LogPrefix = 'runtime-app',
      [string]$Adb = 'adb')
$ErrorActionPreference = 'Stop'
if ($LogPrefix -notmatch '^[a-z0-9-]+$') { throw 'Invalid log prefix' }
$repo = Split-Path -Parent $PSScriptRoot
$package = 'io.github.liligit1815.devicefaker.runtimeprobe'
$apk = Join-Path $repo 'artifacts/runtime-app-probe/device-faker-runtime-probe.apk'
$productHashes = @{}
$archive = [IO.Compression.ZipFile]::OpenRead($apk)
try {
    foreach ($entry in @(@('assets/runtime.dex','artifacts/runtime/runtime.dex'), @('lib/arm64-v8a/libdf_runtime.so','artifacts/runtime/arm64-v8a/libdf_runtime.so'))) {
        $stream = $archive.GetEntry($entry[0]).Open()
        try { $hash = (Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash.ToLowerInvariant() } finally { $stream.Dispose() }
        if ($hash -ne (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $repo $entry[1])).Hash.ToLowerInvariant()) { throw 'Rebuild the runtime APK for the current product artifacts' }
        $productHashes[$entry[0]] = $hash
    }
} finally { $archive.Dispose() }
$runId = [guid]::NewGuid().ToString('N')
$runName = "$LogPrefix-$Profile-$Mode"
$reportPath = "/data/user/0/$package/files/report.json"
$logPath = "/data/user/0/$package/files/runtime.log"
& $Adb -s $Serial install -r $apk
if ($LASTEXITCODE -ne 0) { throw 'Runtime test APK installation failed' }
try {
    & $Adb -s $Serial shell am force-stop $package
    if ($LASTEXITCODE -ne 0) { throw 'Runtime test APK stop failed' }
    & $Adb -s $Serial shell am start -W -n "$package/.MainActivity" --es run_id $runId --es mode $Mode --es profile $Profile
    if ($LASTEXITCODE -ne 0) { throw 'Runtime test APK launch failed' }
    $report = $null
    for ($attempt = 0; $attempt -lt 100; $attempt++) {
        $lines = & $Adb -s $Serial shell "su -c 'cat $reportPath'" 2>&1
        if ($LASTEXITCODE -eq 0) {
            try { $candidate = ($lines -join "`n") | ConvertFrom-Json } catch { $candidate = $null }
            if ($candidate -and $candidate.run_id -eq $runId) { $report = $candidate; break }
        }
        Start-Sleep -Milliseconds 300
    }
    $logs = & $Adb -s $Serial shell "su -c 'cat $logPath'" 2>&1
    [IO.File]::WriteAllText((Join-Path $repo "artifacts/validation/$runName-native.log"), ($logs -join "`n"), [Text.UTF8Encoding]::new($false))
    if (!$report) { throw 'Runtime test APK did not produce a current report' }
    $report | Add-Member NoteProperty probe_device $Serial
    $report | Add-Member NoteProperty probe_apk_sha256 (Get-FileHash -Algorithm SHA256 -LiteralPath $apk).Hash.ToLowerInvariant()
    $report | Add-Member NoteProperty product_dex_sha256 $productHashes['assets/runtime.dex']
    $report | Add-Member NoteProperty product_library_sha256 $productHashes['lib/arm64-v8a/libdf_runtime.so']
    [IO.File]::WriteAllText((Join-Path $repo "artifacts/validation/$runName.json"), ($report | ConvertTo-Json -Depth 6), [Text.UTF8Encoding]::new($false))
    if ($report.contract_version -ne 1 -or $report.profile -ne $Profile -or $report.mode -ne $Mode -or $report.uid % 100000 -lt 10000 -or $report.debuggable -or $report.selinux -notmatch '^u:r:untrusted_app' -or $report.lsposed_present -or $report.runtime_present_before) { throw 'Invalid ordinary application baseline' }
    if ($Expected -eq 'passed' -and (!$report.passed -or $report.fatal_type -or $report.lsposed_present_after -or $report.baseline_matches_profile -or $report.baseline_outcome -ne 'value')) { throw 'Runtime checks failed; see the saved report' }
    if ($Expected -eq 'passed' -and ($logs -join "`n") -notmatch 'DeviceFakerRuntime: hooks=\d+; failures=0; pending=\[\]') { throw 'Runtime reported incomplete hook installation' }
    $report | ConvertTo-Json -Depth 6
    if ($Expected -eq 'observe') { Write-Output 'OBSERVATION saved; does not assert runtime success' }
    else { Write-Output 'PASS ordinary non-debuggable application self-loading runtime checks' }
} finally {
    & $Adb -s $Serial shell am force-stop $package
}
