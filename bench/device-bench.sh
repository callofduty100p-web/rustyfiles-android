#!/usr/bin/env bash
# RustyFiles for Android — Device/Emulator Benchmark Runner
#
# Usage:
#   bench/device-bench.sh [--package com.rustyfiles.app] [--activity .MainActivity]
#                         [--iterations 5] [--warmup 1] [--out report.json]
#                         [--label "pixel-8a-api35"]
#
# Requires:
#   - Android device/emulator connected via adb (only ONE device)
#   - App APK already installed (WP-8 builds the APK)
#   - App has a benchmark mode triggered by intent extra:
#       --es bench_mode "true" --es bench_set "100k" --es bench_label "my-run"
#   - App writes benchmark JSON to a known file on the device (e.g., /data/local/tmp/rfa-bench-<label>.json)
#     and the runner pulls it via `adb pull`.
#
# Collects:
#   1. Startup latency via `am start -W` (ThisTime, TotalTime, WaitTime)
#   2. Memory via `dumpsys meminfo <package>` (PSS, RSS, Java/Kotlin/Native heaps)
#   3. Frame stats via `dumpsys gfxinfo <package>` (jank, 90th/95th/99th percentile frame times)
#
# Output: Single JSON document (schema `rfa-bench/1`, `kind: "device"` or `"emulator"`)
# with all metrics merged. Exit code 0 on success, non-zero on failure.
#
# NOTE: This script documents the expected command and output format.
#       It does NOT run without a connected device/emulator and the APK installed.
#       Baseline instructions are in docs/wp/WP-12.md §5.

set -euo pipefail

PACKAGE="com.rustyfiles.app"
ACTIVITY=".MainActivity"
ITERATIONS=5
WARMUP=1
OUT_FILE=""
LABEL=""
BENCH_SET="100k"

usage() {
    cat <<EOF
Usage: $0 [options]
Options:
  --package PKG       App package name (default: com.rustyfiles.app)
  --activity ACT      Activity class (default: .MainActivity)
  --iterations N      Number of benchmark iterations (default: 5)
  --warmup N          Number of warmup runs discarded (default: 1)
  --out FILE          Output JSON report path (default: stdout)
  --label STR         Run label for device identification (default: auto from model)
  --bench-set SET     Benchmark fixture set: 1k,10k,100k,1m (default: 100k)
  -h, --help          Show this help
EOF
}

while [[ $# -gt 0 ]]; do
    case $1 in
        --package) PACKAGE="$2"; shift 2 ;;
        --activity) ACTIVITY="$2"; shift 2 ;;
        --iterations) ITERATIONS="$2"; shift 2 ;;
        --warmup) WARMUP="$2"; shift 2 ;;
        --out) OUT_FILE="$2"; shift 2 ;;
        --label) LABEL="$2"; shift 2 ;;
        --bench-set) BENCH_SET="$2"; shift 2 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $1"; usage; exit 2 ;;
    esac
done

# Check adb and device
if ! command -v adb &> /dev/null; then
    echo "ERROR: adb not found in PATH" >&2
    exit 1
fi

DEVICE_COUNT=$(adb devices | grep -c "device$" || true)
if [[ $DEVICE_COUNT -ne 1 ]]; then
    echo "ERROR: Expected exactly 1 device/emulator connected, found $DEVICE_COUNT" >&2
    adb devices >&2
    exit 1
fi

# Auto-detect label if not provided
if [[ -z "$LABEL" ]]; then
    MODEL=$(adb shell getprop ro.product.model 2>/dev/null | tr -d '\r')
    SDK=$(adb shell getprop ro.build.version.sdk 2>/dev/null | tr -d '\r')
    ABI=$(adb shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r')
    IS_EMULATOR=$(adb shell getprop ro.product.model 2>/dev/null | grep -qi "emulator\|sdk" && echo "emulator" || echo "device")
    LABEL="${IS_EMULATOR}-${MODEL// /-}-api${SDK}-${ABI}"
fi

KIND=$(adb shell getprop ro.product.model 2>/dev/null | grep -qi "emulator\|sdk" && echo "emulator" || echo "device")

# Temp directory on host for pulled files
TMPDIR=$(mktemp -d)
trap 'rm -rf "$TMPDIR"' EXIT

echo "Device: $LABEL ($KIND)"
echo "Package: $PACKAGE/$ACTIVITY"
echo "Bench set: $BENCH_SET"
echo "Iterations: $ITERATIONS (warmup: $WARMUP)"

# Ensure app is installed
if ! adb shell pm list packages | grep -q "^package:$PACKAGE$"; then
    echo "ERROR: App $PACKAGE not installed on device" >&2
    exit 1
fi

# Function to run one benchmark iteration
run_iteration() {
    local iter=$1
    local is_warmup=$2
    local iter_label="${LABEL}-iter${iter}"

    # Clear logcat for clean frame stats
    adb logcat -c >/dev/null 2>&1 || true

    # Start app with benchmark intent extras
    # The app must handle these extras and write JSON to /data/local/tmp/rfa-bench-<label>.json
    local start_output
    start_output=$(adb shell am start -W \
        -n "$PACKAGE/$ACTIVITY" \
        --es bench_mode "true" \
        --es bench_set "$BENCH_SET" \
        --es bench_label "$iter_label" \
        2>&1)

    # Parse am start -W output
    local this_time total_time wait_time
    this_time=$(echo "$start_output" | grep "ThisTime:" | awk '{print $2}' | tr -d '\r')
    total_time=$(echo "$start_output" | grep "TotalTime:" | awk '{print $2}' | tr -d '\r')
    wait_time=$(echo "$start_output" | grep "WaitTime:" | awk '{print $2}' | tr -d '\r')

    # Wait for benchmark to complete (app writes JSON file)
    # Poll for up to 60 seconds
    local bench_file="/data/local/tmp/rfa-bench-${iter_label}.json"
    local waited=0
    while [[ $waited -lt 60 ]]; do
        if adb shell "test -f $bench_file" 2>/dev/null; then
            break
        fi
        sleep 1
        ((waited++))
    done

    if [[ $waited -ge 60 ]]; then
        echo "WARNING: Benchmark JSON not found after 60s for iteration $iter" >&2
        return 1
    fi

    # Pull benchmark JSON from device
    local host_bench_file="$TMPDIR/bench-${iter_label}.json"
    adb pull "$bench_file" "$host_bench_file" >/dev/null 2>&1

    # Collect memory info (dumpsys meminfo)
    local meminfo_file="$TMPDIR/meminfo-${iter_label}.txt"
    adb shell dumpsys meminfo "$PACKAGE" > "$meminfo_file" 2>&1 || true

    # Collect graphics info (dumpsys gfxinfo)
    local gfxinfo_file="$TMPDIR/gfxinfo-${iter_label}.txt"
    adb shell dumpsys gfxinfo "$PACKAGE" > "$gfxinfo_file" 2>&1 || true

    # Parse meminfo for PSS (Total PSS)
    local pss_kb=0
    if grep -q "TOTAL" "$meminfo_file"; then
        pss_kb=$(grep "TOTAL" "$meminfo_file" | tail -1 | awk '{print $2}' | tr -d ',' || echo 0)
    fi

    # Parse gfxinfo for frame stats (90th, 95th, 99th percentile, jank %)
    local frame_90=0 frame_95=0 frame_99=0 jank_pct=0
    # gfxinfo output format varies; look for "Percentile:" lines or "Janky frames:"
    if grep -q "90th" "$gfxinfo_file"; then
        frame_90=$(grep "90th" "$gfxinfo_file" | head -1 | awk '{print $2}' | tr -d 'ms,' || echo 0)
        frame_95=$(grep "95th" "$gfxinfo_file" | head -1 | awk '{print $2}' | tr -d 'ms,' || echo 0)
        frame_99=$(grep "99th" "$gfxinfo_file" | head -1 | awk '{print $2}' | tr -d 'ms,' || echo 0)
    fi
    if grep -q "Janky frames" "$gfxinfo_file"; then
        jank_pct=$(grep "Janky frames" "$gfxinfo_file" | head -1 | awk '{print $3}' | tr -d '%()' || echo 0)
    fi

    # Output metrics for this iteration as JSON
    cat <<ITER_EOF
{
  "iteration": $iter,
  "warmup": $is_warmup,
  "startup_this_ms": ${this_time:-0},
  "startup_total_ms": ${total_time:-0},
  "startup_wait_ms": ${wait_time:-0},
  "pss_kb": ${pss_kb:-0},
  "frame_90th_ms": ${frame_90:-0},
  "frame_95th_ms": ${frame_95:-0},
  "frame_99th_ms": ${frame_99:-0},
  "jank_percent": ${jank_pct:-0},
  "bench_file": "$host_bench_file"
}
ITER_EOF
}

# Run warmup iterations (discarded)
for ((i=1; i<=WARMUP; i++)); do
    echo "Warmup iteration $i/$WARMUP..."
    run_iteration "$i" 1 >/dev/null || echo "Warmup $i failed" >&2
done

# Run measured iterations
ITERATIONS_JSON="[]"
for ((i=1; i<=ITERATIONS; i++)); do
    echo "Measured iteration $i/$ITERATIONS..."
    ITER_JSON=$(run_iteration "$((WARMUP + i))" 0)
    ITERATIONS_JSON=$(echo "$ITERATIONS_JSON" | jq --argjson it "$ITER_JSON" '. + [$it]')
done

# Aggregate: compute medians across measured iterations
# Use jq to compute medians
AGGREGATED=$(echo "$ITERATIONS_JSON" | jq -r '
  def median(arr):
    (arr | sort | .[length / 2 | floor]);
  {
    startup_this_ms: median(map(.startup_this_ms)),
    startup_total_ms: median(map(.startup_total_ms)),
    startup_wait_ms: median(map(.startup_wait_ms)),
    pss_kb: median(map(.pss_kb)),
    frame_90th_ms: median(map(.frame_90th_ms)),
    frame_95th_ms: median(map(.frame_95th_ms)),
    frame_99th_ms: median(map(.frame_99th_ms)),
    jank_percent: median(map(.jank_percent))
  }
')

# Also pull the app's own benchmark JSON (from the last iteration) for cross-reference
LAST_BENCH_FILE=$(echo "$ITERATIONS_JSON" | jq -r '.[-1].bench_file')
if [[ -f "$LAST_BENCH_FILE" ]]; then
    APP_BENCH=$(cat "$LAST_BENCH_FILE")
else
    APP_BENCH="{}"
fi

# Build final report (schema rfa-bench/1)
TIMESTAMP=$(date +%s)
DEVICE_JSON=$(cat <<DEV_EOF
{
  "label": "$LABEL",
  "os": "android",
  "arch": "$(adb shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r')",
  "api_level": $(adb shell getprop ro.build.version.sdk 2>/dev/null | tr -d '\r'),
  "model": "$(adb shell getprop ro.product.model 2>/dev/null | tr -d '\r')",
  "is_emulator": $( [[ "$KIND" == "emulator" ]] && echo true || echo false )
}
DEV_EOF
)

# Merge metrics: app bench metrics (prefixed with "app_") + our collected metrics
FINAL_REPORT=$(jq -n \
  --argjson device "$DEVICE_JSON" \
  --argjson aggregated "$AGGREGATED" \
  --argjson app_bench "$APP_BENCH" \
  --arg kind "$KIND" \
  --arg label "$LABEL" \
  --arg bench_set "$BENCH_SET" \
  --arg timestamp "$TIMESTAMP" \
  '{
    schema: "rfa-bench/1",
    kind: $kind,
    timestamp_unix: ($timestamp | tonumber),
    device: $device,
    backend: "android-fs",
    bench_set: $bench_set,
    metrics: (
      ($aggregated | with_entries(.key |= "device_" + .)) +
      ($app_bench.metrics // {} | with_entries(.key |= "app_" + .))
    ),
    build: {
      toolchain: "unknown",
      profile: "release"
    }
  }')

# Output
if [[ -n "$OUT_FILE" ]]; then
    echo "$FINAL_REPORT" > "$OUT_FILE"
    echo "Report written to $OUT_FILE"
else
    echo "$FINAL_REPORT"
fi
