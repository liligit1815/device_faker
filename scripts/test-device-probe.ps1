param([Parameter(Mandatory = $true)][string]$Serial,
      [ValidateSet('none', 'preserve', 'filter', 'experimental')][string]$GpuMode = 'none',
      [ValidateSet('disabled', 'full', 'names', 'cores', 'none')][string]$CpuMode = 'disabled',
      [ValidateSet('disabled', 'full', 'coordinates')][string]$LocationMode = 'disabled',
      [switch]$GoogleLocation,
      [ValidateSet('disabled', 'full', 'mac', 'ipv4', 'none')][string]$NetworkMode = 'disabled',
      [switch]$Telephony,
      [ValidateSet('normal','fail')][string]$AndroidIdMode = 'normal',
      [switch]$PlatformReflection,
      [ValidateSet('disabled','full','mnc3','serial','phone','operator','name','country','none','fail')][string]$SubscriptionMode = 'disabled',
      [string]$ProfilePath = 'artifacts/probe/profile.json',
      [string]$LogPath = 'artifacts/validation/runtime-device-probe.log')
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$remote = '/data/local/tmp/device-faker-ext-probe-20261107'
Push-Location $repo
try {
    if ($GoogleLocation -and $LocationMode -eq 'disabled') { throw 'Google location tests require a location profile' }
    if ($CpuMode -ne 'disabled' -and !$PSBoundParameters.ContainsKey('ProfilePath')) { $ProfilePath = "artifacts/probe/cpu-$CpuMode.json" }
    if ($LocationMode -ne 'disabled' -and !$PSBoundParameters.ContainsKey('ProfilePath')) { $ProfilePath = "artifacts/probe/location-$LocationMode.json" }
    if ($NetworkMode -ne 'disabled' -and !$PSBoundParameters.ContainsKey('ProfilePath')) { $ProfilePath = "artifacts/probe/network-$NetworkMode.json" }
    & adb -s $Serial shell "mkdir -p $remote"
    if ($LASTEXITCODE -ne 0) { throw 'Probe directory creation failed' }
    foreach ($name in @('host.dex', 'probe.dex', 'libdf_runtime_probe.so')) {
        & adb -s $Serial push "artifacts/probe/$name" "$remote/$name"
        if ($LASTEXITCODE -ne 0) { throw "Probe transfer failed: $name" }
    }
    if ($GoogleLocation) {
        & adb -s $Serial push artifacts/probe/google-sdk-probe.dex "$remote/google-sdk-probe.dex"
        if ($LASTEXITCODE -ne 0) { throw 'Google SDK test DEX transfer failed' }
    }
    & adb -s $Serial push $ProfilePath "$remote/profile.json"
    if ($LASTEXITCODE -ne 0) { throw 'Probe profile transfer failed' }
    $gpuEnv = if ($GpuMode -eq 'none') { '' } else { "DF_GPU_PROBE_MODE=$GpuMode " }
    $cpuEnv = if ($CpuMode -eq 'disabled') { '' } else { "DF_CPU_PROBE_MODE=$CpuMode " }
    $locationEnv = if ($LocationMode -eq 'disabled') { '' } else { "DF_LOCATION_PROBE_MODE=$LocationMode " }
    $googleEnv = if ($GoogleLocation) { "DF_GOOGLE_PROBE_DEX=$remote/google-sdk-probe.dex " } else { '' }
    $networkEnv = if ($NetworkMode -eq 'disabled') { '' } else { "DF_NETWORK_PROBE_MODE=$NetworkMode " }
    $telephonyEnv = if ($Telephony) { 'DF_TELEPHONY_PROBE_MODE=1 ' } else { '' }
    $androidIdEnv = if ($AndroidIdMode -eq 'fail') { 'DF_ANDROID_ID_PROBE_MODE=fail ' } else { '' }
    $reflectionEnv = if ($PlatformReflection) { 'DF_REFLECTION_PROBE_MODE=1 ' } else { '' }
    $subscriptionEnv = if ($SubscriptionMode -eq 'disabled') { '' } else { "DF_SUBSCRIPTION_PROBE_MODE=$SubscriptionMode " }
    $command = "timeout 120 su -c '${gpuEnv}${cpuEnv}${locationEnv}${googleEnv}${networkEnv}${telephonyEnv}${androidIdEnv}${reflectionEnv}${subscriptionEnv}CLASSPATH=$remote/host.dex app_process -Xcheck:jni /system/bin io.github.liligit1815.devicefaker.runtime.StandaloneProbe $remote/libdf_runtime_probe.so $remote/probe.dex $remote/profile.json'"
    & adb -s $Serial shell $command > $LogPath 2>&1
    $result = $LASTEXITCODE
    Get-Content $LogPath
    if ($result -ne 0) { throw "Probe failed with exit $result" }
    if (!(Select-String -Path $LogPath -Pattern '^PASS [0-9]+ standalone ART checks')) {
        throw 'Probe did not report success'
    }
    if ($GoogleLocation -and !(Select-String -Path $LogPath -Pattern '^PASS [0-9]+ Google SDK location checks')) { throw 'Google SDK checks did not report success' }
} finally {
    Pop-Location
}
