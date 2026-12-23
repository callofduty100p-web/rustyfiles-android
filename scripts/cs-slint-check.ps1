param(
    [int]$Tail = 60,
    [string]$Entry = 'app.slint'
)
# Sync crates/rfa-ui/ui to the Codespace and compile it in an isolated minimal Slint crate.
# Usage:  powershell -ExecutionPolicy Bypass -File scripts/cs-slint-check.ps1 [-Tail 80] [-Entry icons.slint]
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$ui = Join-Path $root 'crates\rfa-ui\ui'
$tarLocal = Join-Path $env:TEMP 'rfa-ui-sync.tgz'
if (Test-Path $tarLocal) { Remove-Item $tarLocal -Force }
tar -czf $tarLocal -C $ui .
$b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($tarLocal))
$b64chunks = $b64 -split '(.{60000})' | Where-Object { $_ }
# Write base64 to a temp file in the codespace via multiple ssh chunks (single command line length is limited).
$script = @'
set -e
export PATH="$HOME/.cargo/bin:$PATH"
mkdir -p /tmp/slintcheck/ui /tmp/slintcheck/src
cd /tmp/slintcheck
if [ ! -f Cargo.toml ]; then
cat > Cargo.toml <<'EOF'
[package]
name = "slintcheck"
version = "0.1.0"
edition = "2024"
build = "build.rs"

[lib]
path = "src/lib.rs"

[dependencies]
slint = { version = "=1.19.1", default-features = false, features = ["std", "compat-1-18", "image-default-formats", "accessibility"] }

[build-dependencies]
slint-build = "=1.19.1"
EOF
cat > src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
slint::include_modules!();
EOF
fi
cat > build.rs <<EOF
fn main() {
    slint_build::compile("ui/__ENTRY__").expect("slint compile");
    println!("cargo:rerun-if-changed=ui");
}
EOF
rm -rf /tmp/slintcheck/ui && mkdir -p /tmp/slintcheck/ui
base64 -d /tmp/slintcheck/ui.b64 | tar -xzf - -C /tmp/slintcheck/ui
cd /tmp/slintcheck
cargo check --quiet 2>&1 | tail -n __TAIL__
echo "SLINTCHECK_EXIT=$?"
'@
$script = $script.Replace('__TAIL__', "$Tail").Replace('__ENTRY__', $Entry)
$b64s = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($script))
$gh = "$env:LOCALAPPDATA\gh-cli\bin\gh.exe"
$cs = 'shiny-spoon-r7r79q6479w435xg5'
# upload tar b64 and script via ssh (chunked)
$tmpRemote = '/tmp/slintcheck-ui.b64'
& $gh codespace ssh -c $cs -- "rm -f $tmpRemote; true" | Out-Null
$chunkSize = 10000
for ($i = 0; $i -lt $b64.Length; $i += $chunkSize) {
    $chunk = $b64.Substring($i, [Math]::Min($chunkSize, $b64.Length - $i))
    & $gh codespace ssh -c $cs -- "printf '%s' '$chunk' >> $tmpRemote" | Out-Null
}
& $gh codespace ssh -c $cs -- "mkdir -p /tmp/slintcheck && cp $tmpRemote /tmp/slintcheck/ui.b64 && echo $b64s | base64 -d | bash" 2>&1
