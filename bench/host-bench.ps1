<#
.SYNOPSIS
  Host benchmark runner: builds the standalone bench harness with the proposed release
  profile (fat LTO, codegen-units=1, panic=abort, strip) at opt-level "s" and "3", measures
  the actual host binary sizes, runs the benchmark with the selected profile, writes a
  `rfa-bench/1` JSON report, and runs the +10% regression gate against `bench/baselines/`.

  All numbers are HOST numbers (synthetic rfa-mock backend, Windows/Linux/macOS PC) - never
  present them as Android/device results.

.EXAMPLE
  $env:RUSTUP_TOOLCHAIN = "stable"   # workaround on the Windows host where the pinned
                                     # toolchain's host linker cannot find crt2.o
  pwsh bench/host-bench.ps1 -UpdateBaseline
  pwsh bench/host-bench.ps1
#>
param(
    [ValidateSet("3", "s")]
    [string]$Profile = "3",
    [string]$Label = "",
    [string]$Baseline = "",
    [string]$Toolchain = $env:RUSTUP_TOOLCHAIN,
    [switch]$UpdateBaseline,
    [switch]$With1M,
    [switch]$SkipBuild,
    [switch]$SkipGate,
    [int]$BudgetBps = 1000   # 1000 basis points = +10.00%
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$benchDir = $PSScriptRoot
$repoRoot = Split-Path -Parent $benchDir
$manifest = Join-Path $benchDir "rfa-bench/Cargo.toml"
$rawDir = Join-Path $benchDir "raw/host"
$baselineDir = Join-Path $benchDir "baselines"
New-Item -ItemType Directory -Force -Path $rawDir | Out-Null
New-Item -ItemType Directory -Force -Path $baselineDir | Out-Null

if ($Toolchain) { $env:RUSTUP_TOOLCHAIN = $Toolchain }

if (-not $Label) {
    $osName = if ($IsWindows) { "windows" } elseif ($IsMacOS) { "macos" } else { "linux" }
    $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLower()
    $arch = switch ($arch) {
        "x64" { "x86_64" }
        "arm64" { "aarch64" }
        "x86" { "i686" }
        default { $arch }
    }
    $Label = "host-$osName-$arch"
}
if (-not $Baseline) { $Baseline = Join-Path $baselineDir "$Label.json" }

function Find-Python {
    foreach ($candidate in @("python3", "py", "python")) {
        $cmd = Get-Command $candidate -ErrorAction SilentlyContinue
        if (-not $cmd) { continue }
        if ($candidate -eq "py") {
            & $cmd.Source -3 --version *> $null
            if ($LASTEXITCODE -eq 0) { return @($cmd.Source, "-3") }
        } else {
            & $cmd.Source --version *> $null
            if ($LASTEXITCODE -eq 0) { return @($cmd.Source) }
        }
    }
    return $null
}

$exeName = if ($IsWindows) { "rfa-bench.exe" } else { "rfa-bench" }
$targetDir = Join-Path $repoRoot "target/bench-harness/release"
$sizes = @{}
$copied = @{}

if (-not $SkipBuild) {
    foreach ($opt in @("s", "3")) {
        $cfg = if ($opt -eq "s") { 'profile.release.opt-level="s"' } else { 'profile.release.opt-level=3' }
        Write-Host "Building rfa-bench release (fat LTO, opt-level=$opt)..."
        & cargo build --release --manifest-path $manifest --bin rfa-bench --config $cfg
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed for opt-level=$opt" }
        $built = Join-Path $targetDir $exeName
        $copy = Join-Path $rawDir ("rfa-bench-opt-{0}{1}" -f $opt, $(if ($IsWindows) { ".exe" } else { "" }))
        Copy-Item -Force $built $copy
        $sizes[$opt] = (Get-Item $copy).Length
        $copied[$opt] = $copy
    }
} else {
    foreach ($opt in @("s", "3")) {
        $copy = Join-Path $rawDir ("rfa-bench-opt-{0}{1}" -f $opt, $(if ($IsWindows) { ".exe" } else { "" }))
        if (-not (Test-Path $copy)) { throw "missing $copy (run without -SkipBuild first)" }
        $sizes[$opt] = (Get-Item $copy).Length
        $copied[$opt] = $copy
    }
}

Write-Host ("HOST binary sizes (release: lto=fat, codegen-units=1, panic=abort, strip):")
Write-Host ("  opt-level `"s`": {0:N0} bytes" -f $sizes["s"])
Write-Host ("  opt-level `"3`": {0:N0} bytes ({1:+.2f}% vs `"s`")" -f $sizes["3"], ((($sizes["3"] - $sizes["s"]) / $sizes["s"]) * 100))

$rawJson = & $copied[$Profile] --label "$Label-opt-$Profile" --out (Join-Path $rawDir "last-run.json") $(if ($With1M) { "--with-1m" })
if ($LASTEXITCODE -ne 0) { throw "rfa-bench failed with exit code $LASTEXITCODE" }
$report = ($rawJson -join "`n") | ConvertFrom-Json -AsHashtable

# Attach the measured host binary sizes to the report as gated metrics.
$report["metrics"]["binary_size_bytes"] = [int64]$sizes[$Profile]
$report["metrics"]["binary_size_opt_s_bytes"] = [int64]$sizes["s"]
$report["metrics"]["binary_size_opt_3_bytes"] = [int64]$sizes["3"]
$report["build"] = @{
    profile = "release"
    lto = "fat"
    codegen_units = 1
    panic = "abort"
    strip = $true
    opt_level = $Profile
    toolchain = if ($env:RUSTUP_TOOLCHAIN) { $env:RUSTUP_TOOLCHAIN } else { "rust-toolchain.toml" }
}

$currentPath = Join-Path $rawDir "$Label-current.json"
$report | ConvertTo-Json -Depth 12 | Set-Content -Path $currentPath -Encoding utf8
Write-Host "Wrote host report: $currentPath"

if ($UpdateBaseline) {
    $report | ConvertTo-Json -Depth 12 | Set-Content -Path $Baseline -Encoding utf8
    Write-Host "Updated baseline: $Baseline"
}

if ($SkipGate) { exit 0 }
if (-not (Test-Path $Baseline)) {
    Write-Host "No baseline at $Baseline yet; skipping gate (create one with -UpdateBaseline)."
    exit 0
}
$py = Find-Python
if (-not $py) { throw "Python 3 not found (needed for bench/gate.py)" }
$pyExe = $py[0]
$pyArgs = @()
if ($py.Count -gt 1) { $pyArgs += $py[1..($py.Count - 1)] }
$budget = [double]$BudgetBps / 10000.0
$gateArgs = $pyArgs + @((Join-Path $benchDir "gate.py"), "--current", $currentPath, "--baseline", $Baseline, "--budget", "$budget", "--json-out", (Join-Path $rawDir "$Label-gate.json"))
& $pyExe @gateArgs
exit $LASTEXITCODE
