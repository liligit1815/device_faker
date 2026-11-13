param([Parameter(Mandatory = $true)][string]$AndroidSdk,
      [switch]$Control,
      [string]$Distribution = 'Ubuntu-26.04')
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$out = Join-Path $repo 'artifacts/app-probe'
$kind = if ($Control) { 'control' } else { 'app' }
$sdk = (Resolve-Path -LiteralPath $AndroidSdk).Path
$sdkLinux = & wsl -d $Distribution -u root --exec wslpath -u $sdk
if ($LASTEXITCODE -ne 0) { throw 'SDK path conversion failed' }
$repoLinux = & wsl -d $Distribution -u root --exec wslpath -u $repo
if ($LASTEXITCODE -ne 0) { throw 'Repository path conversion failed' }
& wsl -d $Distribution -u root --exec bash "$repoLinux/scripts/build-app-probe.sh" $sdkLinux compile $kind
if ($LASTEXITCODE -ne 0) { throw 'APK code compilation failed' }
$tools = Join-Path $sdk 'build-tools/36.0.0'
$manifest = "$repo/runtime/tests/app/AndroidManifest.xml"
if ($Control) {
    $text = [IO.File]::ReadAllText($manifest).Replace('package="io.github.liligit1815.devicefaker.appprobe"', 'package="io.github.liligit1815.devicefaker.appcontrol"').Replace('android:name=".MainActivity', 'android:name="io.github.liligit1815.devicefaker.appprobe.MainActivity')
    [IO.Directory]::CreateDirectory("$out/control") | Out-Null
    $manifest = "$out/control/AndroidManifest.xml"
    [IO.File]::WriteAllText($manifest, $text, [Text.UTF8Encoding]::new($false))
}
& "$tools/aapt.exe" package -f -M $manifest -I "$sdk/platforms/android-36/android.jar" -F "$out/$kind-base.apk"
if ($LASTEXITCODE -ne 0) { throw 'APK resource packaging failed' }
$zip = [System.IO.Compression.ZipFile]::Open("$out/$kind-base.apk", [System.IO.Compression.ZipArchiveMode]::Update)
try { [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, "$out/dex/classes.dex", 'classes.dex') | Out-Null }
finally { $zip.Dispose() }
& "$tools/zipalign.exe" -f 4 "$out/$kind-base.apk" "$out/$kind-aligned.apk"
if ($LASTEXITCODE -ne 0) { throw 'APK alignment failed' }
& wsl -d $Distribution -u root --exec bash "$repoLinux/scripts/build-app-probe.sh" $sdkLinux sign $kind
if ($LASTEXITCODE -ne 0) { throw 'APK signing failed' }
Get-FileHash "$out/device-faker-$kind-probe.apk" -Algorithm SHA256
