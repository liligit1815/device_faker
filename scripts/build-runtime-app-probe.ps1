param([Parameter(Mandatory = $true)][string]$AndroidSdk,
      [string]$AndroidNdk = '/opt/device-faker-tools/android-ndk-r30',
      [string]$Distribution = 'Ubuntu-26.04')
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$out = Join-Path $repo 'artifacts/runtime-app-probe'
$sdk = (Resolve-Path -LiteralPath $AndroidSdk).Path
$sdkLinux = & wsl -d $Distribution -u root --exec wslpath -u $sdk
if ($LASTEXITCODE -ne 0) { throw 'SDK path conversion failed' }
$repoLinux = & wsl -d $Distribution -u root --exec wslpath -u $repo
if ($LASTEXITCODE -ne 0) { throw 'Repository path conversion failed' }
& wsl -d $Distribution -u root --exec env "ANDROID_NDK_HOME=$AndroidNdk" bash "$repoLinux/scripts/build-runtime-app-probe.sh" $sdkLinux compile
if ($LASTEXITCODE -ne 0) { throw 'Runtime APK compilation failed' }
$tools = Join-Path $sdk 'build-tools/36.0.0'
& "$tools/aapt.exe" package -f -M "$repo/runtime/tests/runtime-app/AndroidManifest.xml" -I "$sdk/platforms/android-36/android.jar" -F "$out/base.apk"
if ($LASTEXITCODE -ne 0) { throw 'Runtime APK resource packaging failed' }
$zip = [System.IO.Compression.ZipFile]::Open("$out/base.apk", [System.IO.Compression.ZipArchiveMode]::Update)
try {
    foreach ($entry in @(@("$out/dex/classes.dex",'classes.dex'), @("$repo/artifacts/runtime/runtime.dex",'assets/runtime.dex'),
        @("$repo/runtime/tests/runtime-app/full-profile.json",'assets/full-profile.json'),
        @("$out/lib/arm64-v8a/libdf_app_harness.so",'lib/arm64-v8a/libdf_app_harness.so'), @("$out/lib/arm64-v8a/libdf_runtime.so",'lib/arm64-v8a/libdf_runtime.so'))) {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $entry[0], $entry[1]) | Out-Null
    }
} finally { $zip.Dispose() }
& "$tools/zipalign.exe" -f -P 16 4 "$out/base.apk" "$out/aligned.apk"
if ($LASTEXITCODE -ne 0) { throw 'Runtime APK alignment failed' }
& wsl -d $Distribution -u root --exec bash "$repoLinux/scripts/build-runtime-app-probe.sh" $sdkLinux sign
if ($LASTEXITCODE -ne 0) { throw 'Runtime APK signing failed' }
Get-FileHash "$out/device-faker-runtime-probe.apk" -Algorithm SHA256
