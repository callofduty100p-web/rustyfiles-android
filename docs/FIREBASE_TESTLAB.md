# Firebase Test Lab device-level smoke check

*Recorded 2026-12-26. The Firebase Test Lab CLI is set up on the Termux host at
`~/firebase-testlab/`; no app files or APK are stored there. This is a
**completion-stage** device check: run it only after the project builds a debug
APK and the owner approves a quota-consuming run.*

## Setup (already ready on Termux)

- Workspace: `~/firebase-testlab/` (`config.env`, `bin/*.sh`, `README.md`)
- Firebase/GCP project: `rustfilemanager` (Spark/free plan, billing disabled)
- Tools: `gcloud` 596.0.2 (Debian proot, via `$PREFIX/bin/gcloud`),
  `firebase` 16.0.1, `jq` 1.8.2
- Default device: `akita` (Google Pixel 8a, PHYSICAL), API 35 — Robo test, 120 s timeout
- Virtual option: `MediumPhone.arm`, API 35
- Free quota: 5 physical + 10 virtual runs/day per project
- Expected APK path:
  `android/app/build/outputs/apk/debug/app-debug.apk`
  (build the APK on the Codespace / CI Android toolchain, then copy it to the
  Termux project checkout; Termux has no APK build toolchain)

## Commands

```sh
cd ~/firebase-testlab
APK="$HOME/rustyfiles-android/android/app/build/outputs/apk/debug/app-debug.apk"

# Dry run (default): validates APK/device/version, prints the gcloud command, sends nothing
bin/run-robo-test.sh --apk "$APK" --model akita --version 35 --timeout 120s --label "rfa robo smoke"

# Real run (consumes quota; ASK THE OWNER FOR EXPLICIT APPROVAL FIRST)
bin/run-robo-test.sh --apk "$APK" --model akita --version 35 --timeout 120s --label "rfa robo smoke" --execute

# Results
bin/check-status.sh --last
bin/get-results.sh --last   # logcat, screenshots, video -> results/<execution-id>/
```

Other scripts: `bin/env-check.sh`, `bin/quota-check.sh`,
`bin/list-devices.sh [--physical|--virtual|--all] [--refresh]`,
`bin/list-versions.sh`, `bin/select-apk.sh`.

## Rules and limits

- Dry-run is the default; `--execute` requires explicit owner approval (consumes
  one of the daily runs).
- Run only one gcloud command at a time (proot instability).
- Robo test only (no androidTest APK exists). It catches launch/JNI/native crashes,
  ANRs, and provides logcat/video/screenshots. It **cannot** verify Slint UI
  behaviour, SAF folder picker, `MANAGE_EXTERNAL_STORAGE`, runtime permission flows,
  scoped storage, or file-operation correctness.
- Firebase Test Lab is deprecated and shuts down 2027-09-30.
