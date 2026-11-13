param(
    [Parameter(Mandatory = $true)][ValidatePattern('^[A-Za-z0-9.:_-]+$')][string]$Serial,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-f]{64}$')][string]$ExpectedSigner,
    [string]$Adb = 'adb'
)
# Produces a LOCAL synthetic configuration. Does not write any device module configuration.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$remote = '/data/local/tmp/device-faker-ext-probe-20261107'
$package = 'io.github.liligit1815.devicefaker.appprobe'
$target = "$package@0"
Push-Location $repo
try {
    & $Adb -s $Serial shell "mkdir -p $remote"
    if ($LASTEXITCODE -ne 0) { throw 'Probe directory setup failed' }
    & $Adb -s $Serial push 'artifacts/identity/identity.dex' "$remote/identity.dex"
    if ($LASTEXITCODE -ne 0) { throw 'Identity query helper transfer failed' }
    $output = & $Adb -s $Serial shell "su -c 'CLASSPATH=$remote/identity.dex timeout 15 /system/bin/app_process /system/bin io.github.liligit1815.devicefaker.identity.IdentityService --query $target'" 2> 'artifacts/validation/identity-profile-query-stderr.log'
    if ($LASTEXITCODE -ne 0) { throw 'Installation identity query failed' }
    $result = ($output -join "`n") | ConvertFrom-Json
    $record = $result.records.$target
    if ($result.version -ne 1 -or $result.revision -cnotmatch '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' -or
        $result.errors.$target -or !$record -or $record.package -ne $package -or $record.user -ne 0 -or
        $record.uid -lt 10000 -or $record.uid -ge 99000 -or $record.signers.Count -ne 1 -or $record.signers[0] -cne $ExpectedSigner -or
        $record.history -cnotcontains $ExpectedSigner) { throw 'Probe installation does not match the independently verified APK signer' }
    $source = Get-Content 'runtime/tests/app/profile.toml' -Raw
    $content = "revision = `"$($result.revision)`"`n" + $source.TrimEnd() + "`n`n[bindings.`"$target`"]`nuid = $($record.uid)`nsigners = [`"$ExpectedSigner`"]`n"
    $destination = Join-Path $repo 'artifacts/app-probe/profile-bound.toml'
    [System.IO.Directory]::CreateDirectory((Split-Path -Parent $destination)) | Out-Null
    [System.IO.File]::WriteAllText($destination, $content.Replace("`r`n", "`n"), [System.Text.UTF8Encoding]::new($false))
    Write-Output "Prepared local probe configuration: $destination"
} finally { Pop-Location }
