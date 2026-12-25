# Builds librfa_android.so for Android with cargo-ndk and copies it into
# android/app/src/main/jniLibs (gitignored).
#
# Usage (from the repository root or android/):
#   pwsh android/build-native.ps1 [-Profile debug|release] [-Abis arm64-v8a,x86_64]
param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "release",
    [string[]]$Abis = @("arm64-v8a", "x86_64")
)
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not $env:ANDROID_NDK_HOME) {
    $sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA\Android\Sdk" }
    $ndk = Get-ChildItem (Join-Path $sdk "ndk") -Directory | Sort-Object Name | Select-Object -Last 1
    if (-not $ndk) { throw "Android NDK not found under $sdk\ndk" }
    $env:ANDROID_NDK_HOME = $ndk.FullName
    $env:ANDROID_NDK_ROOT = $ndk.FullName
}
$out = Join-Path $PSScriptRoot "app\src\main\jniLibs"
$args = @("ndk", "--platform", "29")
foreach ($abi in $Abis) { $args += @("-t", $abi) }
$args += @("-o", $out, "build", "-p", "rfa-android")
if ($Profile -eq "release") { $args += "--release" }
Push-Location $repo
try {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo-ndk failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}
Write-Host "Native libraries written to $out"
Get-ChildItem $out -Recurse -Filter "librfa_android.so" | ForEach-Object {
    "{0}  {1} bytes" -f $_.FullName.Substring($repo.Length + 1), $_.Length
}
