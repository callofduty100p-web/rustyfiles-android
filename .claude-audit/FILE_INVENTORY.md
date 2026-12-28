# FILE_INVENTORY.md

- Inventory basis: `git ls-files` at the primary audit snapshot.
- Total tracked files: 391
- Snapshot commit: `4008522925c47c7d2d81f936e49051c1f5635136`
- Branch: `main`
- Shallow repository: yes

## Category rules

- Application source: Rust implementation outside UI or Android integration.
- Android integration: Java, JNI, Gradle, Android manifests/resources.
- UI: Rust/Slint UI and assets.
- Configuration: Cargo, Gradle, JSON/TOML and tool configuration.
- Build infrastructure: CI workflows, scripts and build tooling.
- Tests: crate tests and prototype tests.
- Benchmarks: benchmark binaries and benchmark infrastructure.
- Documentation: Markdown and design specifications.
- Experimental code: prototypes and spikes.
- Other: licenses and non-classifiable supporting files.

| Exact repository-relative path | File category | Parent module | Size (bytes) | Recommended batch | Status |
|---|---|---|---|---|---|
| `.gitattributes` | Other | `.` | 208 | `00-repository-foundation` | Production/supporting |
| `.github/workflows/android-apk.yml` | Build.infrastructure | `.github` | 3942 | `10-tests-and-validation` | Production/supporting |
| `.github/workflows/android-build.yml` | Build.infrastructure | `.github` | 1805 | `10-tests-and-validation` | Production/supporting |
| `.github/workflows/android-ui-smoke.yml` | Build.infrastructure | `.github` | 4149 | `10-tests-and-validation` | Production/supporting |
| `.github/workflows/host-tests.yml` | Build.infrastructure | `.github` | 1721 | `10-tests-and-validation` | Production/supporting |
| `.gitignore` | Other | `.` | 525 | `00-repository-foundation` | Production/supporting |
| `.opencode/skills/ui-design/SKILL.md` | Documentation | `.opencode` | 2758 | `00-repository-foundation` | Production/supporting |
| `AGENTS.md` | Documentation | `.` | 3977 | `00-repository-foundation` | Production/supporting |
| `Cargo.lock` | Configuration | `.` | 211749 | `11-build-and-ci` | Production/supporting |
| `Cargo.toml` | Configuration | `.` | 836 | `11-build-and-ci` | Production/supporting |
| `NOTICE` | Other | `.` | 1800 | `00-repository-foundation` | Production/supporting |
| `README.md` | Documentation | `.` | 3176 | `00-repository-foundation` | Production/supporting |
| `UPSTREAM.md` | Documentation | `.` | 6877 | `00-repository-foundation` | Production/supporting |
| `android/.gitignore` | Android.integration | `android` | 130 | `07-android-integration` | Production/supporting |
| `android/app/build.gradle.kts` | Android.integration | `android` | 833 | `07-android-integration` | Production/supporting |
| `android/app/src/main/AndroidManifest.xml` | Android.integration | `android` | 2943 | `07-android-integration` | Production/supporting |
| `android/app/src/main/java/dev/rustyfiles/android/Bridge.java` | Android.integration | `android` | 13728 | `07-android-integration` | Production/supporting |
| `android/app/src/main/java/dev/rustyfiles/android/JobService.java` | Android.integration | `android` | 1917 | `07-android-integration` | Production/supporting |
| `android/app/src/main/java/dev/rustyfiles/android/MainActivity.java` | Android.integration | `android` | 1221 | `07-android-integration` | Production/supporting |
| `android/app/src/main/java/dev/rustyfiles/android/RfaProvider.java` | Android.integration | `android` | 1828 | `07-android-integration` | Production/supporting |
| `android/app/src/main/res/values/strings.xml` | Android.integration | `android` | 169 | `07-android-integration` | Production/supporting |
| `android/app/src/main/res/xml/file_paths.xml` | Android.integration | `android` | 185 | `07-android-integration` | Production/supporting |
| `android/build-native.ps1` | Android.integration | `android` | 1466 | `07-android-integration` | Production/supporting |
| `android/build.gradle.kts` | Android.integration | `android` | 74 | `07-android-integration` | Production/supporting |
| `android/gradle.properties` | Android.integration | `android` | 107 | `07-android-integration` | Production/supporting |
| `android/gradle/wrapper/gradle-wrapper.jar` | Android.integration | `android` | 43583 | `07-android-integration` | Supporting/generated where stated by source |
| `android/gradle/wrapper/gradle-wrapper.properties` | Android.integration | `android` | 253 | `07-android-integration` | Production/supporting |
| `android/gradlew` | Android.integration | `android` | 8762 | `07-android-integration` | Production/supporting |
| `android/gradlew.bat` | Android.integration | `android` | 2872 | `07-android-integration` | Production/supporting |
| `android/settings.gradle.kts` | Android.integration | `android` | 338 | `07-android-integration` | Production/supporting |
| `bench/baselines/host-windows-x86_64.json` | Benchmarks | `bench` | 977 | `10-tests-and-validation` | Production/supporting |
| `bench/device-bench.sh` | Benchmarks | `bench` | 9875 | `10-tests-and-validation` | Production/supporting |
| `bench/gate.py` | Benchmarks | `bench` | 9056 | `10-tests-and-validation` | Production/supporting |
| `bench/host-bench.ps1` | Benchmarks | `bench` | 5735 | `10-tests-and-validation` | Production/supporting |
| `bench/release-profile.toml` | Benchmarks | `bench` | 487 | `10-tests-and-validation` | Production/supporting |
| `bench/rfa-bench/.cargo/config.toml` | Benchmarks | `bench` | 136 | `10-tests-and-validation` | Production/supporting |
| `bench/rfa-bench/Cargo.lock` | Benchmarks | `bench` | 418 | `10-tests-and-validation` | Production/supporting |
| `bench/rfa-bench/Cargo.toml` | Benchmarks | `bench` | 1080 | `10-tests-and-validation` | Production/supporting |
| `bench/rfa-bench/src/bin/rfa-bench.rs` | Benchmarks | `bench` | 10053 | `10-tests-and-validation` | Production/supporting |
| `bench/rfa-bench/src/bin/rfa-fixture-gen.rs` | Benchmarks | `bench` | 27050 | `10-tests-and-validation` | Production/supporting |
| `bench/test_gate.py` | Tests | `bench` | 8403 | `10-tests-and-validation` | Production/supporting |
| `crates/rfa-android/Cargo.toml` | Android.integration | `crates` | 422 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/bridge.rs` | Android.integration | `crates` | 7434 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/callbacks.rs` | Android.integration | `crates` | 2849 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/codec.rs` | Android.integration | `crates` | 8140 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/events.rs` | Android.integration | `crates` | 2537 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/exception.rs` | Android.integration | `crates` | 2948 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/global_ref.rs` | Android.integration | `crates` | 3458 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/jni_backend.rs` | Android.integration | `crates` | 20146 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/lib.rs` | Android.integration | `crates` | 1476 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/native.rs` | Android.integration | `crates` | 3693 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/src/shell.rs` | Android.integration | `crates` | 5101 | `07-android-integration` | Production/supporting |
| `crates/rfa-android/tests/host_bridge.rs` | Android.integration | `crates` | 31574 | `07-android-integration` | Production/supporting |
| `crates/rfa-api/Cargo.toml` | Configuration | `crates` | 234 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/backend.rs` | Application.source | `crates` | 3830 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/bridge.rs` | Application.source | `crates` | 5422 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/cancel.rs` | Application.source | `crates` | 782 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/error.rs` | Application.source | `crates` | 1865 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/io.rs` | Application.source | `crates` | 740 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/lib.rs` | Application.source | `crates` | 12700 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/protocol.rs` | Application.source | `crates` | 5041 | `01-api-and-core` | Production/supporting |
| `crates/rfa-api/src/types.rs` | Application.source | `crates` | 3244 | `01-api-and-core` | Production/supporting |
| `crates/rfa-archive/Cargo.toml` | Configuration | `crates` | 2403 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/LICENSE.upstream` | Other | `crates` | 1082 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/benches/archive_bench.rs` | Benchmarks | `crates` | 11347 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/api.rs` | Application.source | `crates` | 6059 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/convert.rs` | Application.source | `crates` | 37807 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/edit.rs` | Application.source | `crates` | 58430 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/iso.rs` | Application.source | `crates` | 7910 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/lib.rs` | Application.source | `crates` | 219141 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/limits.rs` | Application.source | `crates` | 3223 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/names.rs` | Application.source | `crates` | 4399 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/own.rs` | Application.source | `crates` | 19550 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/pardeflate.rs` | Application.source | `crates` | 12292 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/parwrite.rs` | Application.source | `crates` | 10573 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/rar.rs` | Application.source | `crates` | 5762 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/stream.rs` | Application.source | `crates` | 4790 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/timeconv.rs` | Application.source | `crates` | 2552 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/tr.rs` | Application.source | `crates` | 1341 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/volume.rs` | Application.source | `crates` | 21790 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/src/zipwrite.rs` | Application.source | `crates` | 40015 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/tests/archive_tests.rs` | Tests | `crates` | 31494 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/tests/data/generated/README.md` | Tests | `crates` | 297 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/tests/data/generated/enc-files.rar` | Tests | `crates` | 22402 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/generated/enc-solid-headers.rar` | Tests | `crates` | 22650 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/generated/src/a.txt` | Tests | `crates` | 15600 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/generated/src/klasör/b.bin` | Tests | `crates` | 120000 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/generated/src/klasör/boş.txt` | Tests | `crates` | 0 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/rar4-enc.rar` | Tests | `crates` | 18567 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/README.md` | Tests | `crates` | 341 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/tests/data/volumes/src/gürültü.bin` | Tests | `crates` | 150000 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/src/küçük.txt` | Tests | `crates` | 7 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/src/metin.txt` | Tests | `crates` | 135000 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/vol-enc.part1.rar` | Tests | `crates` | 65866 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/vol-enc.part2.rar` | Tests | `crates` | 65866 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/vol-enc.part3.rar` | Tests | `crates` | 19706 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/vol-solid.r00` | Tests | `crates` | 65688 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/tests/data/volumes/vol-solid.r01` | Tests | `crates` | 19354 | `03-file-operations` | Production/supporting |
| `crates/rfa-archive/tests/data/volumes/vol-solid.rar` | Tests | `crates` | 65688 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/vol.part1.rar` | Tests | `crates` | 65688 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/vol.part2.rar` | Tests | `crates` | 65688 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/data/volumes/vol.part3.rar` | Tests | `crates` | 19302 | `03-file-operations` | Supporting/generated where stated by source |
| `crates/rfa-archive/tests/fixtures.rs` | Tests | `crates` | 12526 | `03-file-operations` | Production/supporting |
| `crates/rfa-core/Cargo.toml` | Configuration | `crates` | 719 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/arena.rs` | Application.source | `crates` | 25044 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/lib.rs` | Application.source | `crates` | 2019 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/memory.rs` | Application.source | `crates` | 3054 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/pipeline.rs` | Application.source | `crates` | 9388 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/sink.rs` | Application.source | `crates` | 8342 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/snapshot.rs` | Application.source | `crates` | 23015 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/sort.rs` | Application.source | `crates` | 16501 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/src/tabs.rs` | Application.source | `crates` | 5538 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/tests/alloc_budget.rs` | Tests | `crates` | 4315 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/tests/bench.rs` | Tests | `crates` | 5866 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/tests/pipeline.rs` | Tests | `crates` | 14170 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/tests/property_sort.rs` | Tests | `crates` | 14646 | `01-api-and-core` | Production/supporting |
| `crates/rfa-core/tests/snapshot.rs` | Tests | `crates` | 13346 | `01-api-and-core` | Production/supporting |
| `crates/rfa-fs/Cargo.toml` | Configuration | `crates` | 730 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/src/direct.rs` | Application.source | `crates` | 13580 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/src/error.rs` | Application.source | `crates` | 6645 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/src/lib.rs` | Application.source | `crates` | 1472 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/src/saf.rs` | Application.source | `crates` | 13097 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/src/util.rs` | Application.source | `crates` | 5757 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/src/volumes.rs` | Application.source | `crates` | 1872 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/src/watch.rs` | Application.source | `crates` | 20401 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/tests/bench.rs` | Tests | `crates` | 2247 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/tests/common/mod.rs` | Tests | `crates` | 3030 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/tests/direct.rs` | Tests | `crates` | 12124 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/tests/odd_names.rs` | Tests | `crates` | 11286 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/tests/saf.rs` | Tests | `crates` | 10497 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/tests/volumes.rs` | Tests | `crates` | 2234 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-fs/tests/watch.rs` | Tests | `crates` | 4780 | `02-storage-and-filesystem` | Production/supporting |
| `crates/rfa-index/Cargo.toml` | Configuration | `crates` | 1124 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/build.rs` | Build.infrastructure | `crates` | 7750 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/crawl.rs` | Application.source | `crates` | 22614 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/index.rs` | Application.source | `crates` | 17845 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/lib.rs` | Application.source | `crates` | 3550 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/matchers.rs` | Application.source | `crates` | 16036 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/persist.rs` | Application.source | `crates` | 17580 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/search.rs` | Application.source | `crates` | 17087 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/types.rs` | Application.source | `crates` | 5681 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-index/src/watcher.rs` | Application.source | `crates` | 10557 | `04-index-search-navigation` | Production/supporting |
| `crates/rfa-mock/Cargo.toml` | Configuration | `crates` | 276 | `09-mock-and-support` | Production/supporting |
| `crates/rfa-mock/src/backend.rs` | Application.source | `crates` | 7237 | `09-mock-and-support` | Production/supporting |
| `crates/rfa-mock/src/fakes.rs` | Application.source | `crates` | 13793 | `09-mock-and-support` | Production/supporting |
| `crates/rfa-mock/src/lib.rs` | Application.source | `crates` | 14800 | `09-mock-and-support` | Production/supporting |
| `crates/rfa-mock/src/synthetic.rs` | Application.source | `crates` | 14621 | `09-mock-and-support` | Production/supporting |
| `crates/rfa-nearby/Cargo.toml` | Configuration | `crates` | 981 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/src/discovery.rs` | Application.source | `crates` | 5915 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/src/identity.rs` | Application.source | `crates` | 3905 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/src/lib.rs` | Application.source | `crates` | 39731 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/src/proto.rs` | Application.source | `crates` | 7932 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/src/tls.rs` | Application.source | `crates` | 5810 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/src/transfer.rs` | Application.source | `crates` | 52699 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/src/trust.rs` | Application.source | `crates` | 3463 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-nearby/tests/loopback.rs` | Tests | `crates` | 17184 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/Cargo.toml` | Configuration | `crates` | 2347 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/src/backend.rs` | Application.source | `crates` | 16730 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/src/credentials.rs` | Application.source | `crates` | 8674 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/src/error.rs` | Application.source | `crates` | 1931 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/src/ftp.rs` | Application.source | `crates` | 20460 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/src/keystore.rs` | Application.source | `crates` | 9984 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/src/lib.rs` | Application.source | `crates` | 2655 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-net/src/sftp.rs` | Application.source | `crates` | 21284 | `06-network-and-nearby` | Production/supporting |
| `crates/rfa-ops/Cargo.toml` | Configuration | `crates` | 750 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/src/conflict.rs` | Application.source | `crates` | 8039 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/src/error.rs` | Application.source | `crates` | 4919 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/src/journal.rs` | Application.source | `crates` | 24276 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/src/lib.rs` | Application.source | `crates` | 15085 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/src/operations.rs` | Application.source | `crates` | 55046 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/src/progress.rs` | Application.source | `crates` | 6223 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/src/trash.rs` | Application.source | `crates` | 17528 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/tests/bench.rs` | Tests | `crates` | 8719 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/tests/fault_injection.rs` | Tests | `crates` | 17870 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/tests/kill_recover.rs` | Tests | `crates` | 13249 | `03-file-operations` | Production/supporting |
| `crates/rfa-ops/tests/odd_names.rs` | Tests | `crates` | 12509 | `03-file-operations` | Production/supporting |
| `crates/rfa-preview/Cargo.toml` | Configuration | `crates` | 553 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-preview/src/encoding.rs` | Application.source | `crates` | 3861 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-preview/src/highlight.rs` | Application.source | `crates` | 7936 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-preview/src/image_view.rs` | Application.source | `crates` | 6276 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-preview/src/lib.rs` | Application.source | `crates` | 3952 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-preview/src/text.rs` | Application.source | `crates` | 5194 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/Cargo.toml` | Configuration | `crates` | 948 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/cache_disk.rs` | Application.source | `crates` | 24935 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/cache_mem.rs` | Application.source | `crates` | 11132 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/decode.rs` | Application.source | `crates` | 15933 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/lib.rs` | Application.source | `crates` | 9521 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/low_memory.rs` | Application.source | `crates` | 6076 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/media_bridge.rs` | Application.source | `crates` | 8624 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/metrics.rs` | Application.source | `crates` | 4632 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/placeholder.rs` | Application.source | `crates` | 14394 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/request.rs` | Application.source | `crates` | 12104 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/src/worker.rs` | Application.source | `crates` | 22396 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-thumb/tests/bench.rs` | Tests | `crates` | 9458 | `05-preview-and-media` | Production/supporting |
| `crates/rfa-ui/Cargo.toml` | UI | `crates` | 1744 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/UI_CONTRACT.md` | UI | `crates` | 18457 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/assets/images/camera_botanical_glasshouse_1797713510668.jpg` | UI | `crates` | 1093419 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/assets/images/camera_coastal_bridge_1797713510521.jpg` | UI | `crates` | 811346 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/assets/images/camera_espresso_desk_1797713506659.jpg` | UI | `crates` | 810633 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/assets/images/camera_mountain_dusk_1797713510163.jpg` | UI | `crates` | 785724 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/assets/images/photo_city_rain_1797712698236.jpg` | UI | `crates` | 1126371 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/assets/images/photo_coastal_cliff_1797712698308.jpg` | UI | `crates` | 928033 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/assets/images/photo_espresso_desk_1797712695124.jpg` | UI | `crates` | 833710 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/assets/images/photo_mountain_trail_1797712697545.jpg` | UI | `crates` | 956217 | `08-slint-ui` | Supporting/generated where stated by source |
| `crates/rfa-ui/build.rs` | UI | `crates` | 136 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/app.rs` | UI | `crates` | 1307 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/lib.rs` | UI | `crates` | 1447 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/logic.rs` | UI | `crates` | 52593 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/main.rs` | UI | `crates` | 102 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/model.rs` | UI | `crates` | 21506 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/ops.rs` | UI | `crates` | 47447 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/seed.rs` | UI | `crates` | 56372 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/store.rs` | UI | `crates` | 53945 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/src/vm.rs` | UI | `crates` | 48568 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/app.slint` | UI | `crates` | 4805 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/browser.slint` | UI | `crates` | 64965 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/collections.slint` | UI | `crates` | 16054 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/ferry.slint` | UI | `crates` | 11715 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/home.slint` | UI | `crates` | 14410 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/icons.slint` | UI | `crates` | 13792 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/inspector.slint` | UI | `crates` | 8526 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/modals.slint` | UI | `crates` | 42481 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/operations.slint` | UI | `crates` | 12942 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/preview.slint` | UI | `crates` | 28492 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/remote.slint` | UI | `crates` | 11392 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/settings.slint` | UI | `crates` | 11770 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/sidebar.slint` | UI | `crates` | 17029 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/theme.slint` | UI | `crates` | 8040 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/topbar.slint` | UI | `crates` | 6167 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/types.slint` | UI | `crates` | 11173 | `08-slint-ui` | Production/supporting |
| `crates/rfa-ui/ui/widgets.slint` | UI | `crates` | 11095 | `08-slint-ui` | Production/supporting |
| `deny.toml` | Configuration | `.` | 2363 | `11-build-and-ci` | Production/supporting |
| `design/components.md` | Documentation | `design` | 47567 | `12-prototype-and-design` | Production/supporting |
| `design/contrast-report.md` | Documentation | `design` | 9702 | `12-prototype-and-design` | Production/supporting |
| `design/previews/assets/base.css` | Documentation | `design` | 1734 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `design/previews/assets/components.css` | Documentation | `design` | 12313 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `design/previews/assets/tokens.css` | Documentation | `design` | 8217 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `design/previews/browse-grid.html` | Documentation | `design` | 3723 | `12-prototype-and-design` | Production/supporting |
| `design/previews/browse-list.html` | Documentation | `design` | 3939 | `12-prototype-and-design` | Production/supporting |
| `design/previews/ferry.html` | Documentation | `design` | 2210 | `12-prototype-and-design` | Production/supporting |
| `design/previews/home.html` | Documentation | `design` | 3281 | `12-prototype-and-design` | Production/supporting |
| `design/previews/operations.html` | Documentation | `design` | 3787 | `12-prototype-and-design` | Production/supporting |
| `design/previews/settings.html` | Documentation | `design` | 3042 | `12-prototype-and-design` | Production/supporting |
| `design/screens/01-onboarding-permissions.md` | Documentation | `design` | 9800 | `12-prototype-and-design` | Production/supporting |
| `design/screens/02-home-places.md` | Documentation | `design` | 9807 | `12-prototype-and-design` | Production/supporting |
| `design/screens/03-browser-list.md` | Documentation | `design` | 16917 | `12-prototype-and-design` | Production/supporting |
| `design/screens/04-browser-grid.md` | Documentation | `design` | 9637 | `12-prototype-and-design` | Production/supporting |
| `design/screens/05-selection-and-menus.md` | Documentation | `design` | 13370 | `12-prototype-and-design` | Production/supporting |
| `design/screens/06-tabs-and-dual-pane.md` | Documentation | `design` | 17838 | `12-prototype-and-design` | Production/supporting |
| `design/screens/07-operations.md` | Documentation | `design` | 20381 | `12-prototype-and-design` | Production/supporting |
| `design/screens/08-bulk-rename.md` | Documentation | `design` | 19218 | `12-prototype-and-design` | Production/supporting |
| `design/screens/09-archives.md` | Documentation | `design` | 18652 | `12-prototype-and-design` | Production/supporting |
| `design/screens/10-search.md` | Documentation | `design` | 16580 | `12-prototype-and-design` | Production/supporting |
| `design/screens/11-quick-preview.md` | Documentation | `design` | 24378 | `12-prototype-and-design` | Production/supporting |
| `design/screens/12-settings.md` | Documentation | `design` | 21210 | `12-prototype-and-design` | Production/supporting |
| `design/screens/13-ferry.md` | Documentation | `design` | 27353 | `12-prototype-and-design` | Production/supporting |
| `design/screens/14-global-states.md` | Documentation | `design` | 23438 | `12-prototype-and-design` | Production/supporting |
| `design/tokens.json` | Documentation | `design` | 75726 | `12-prototype-and-design` | Production/supporting |
| `design/tools/build_preview_css.mjs` | Documentation | `design` | 5858 | `12-prototype-and-design` | Production/supporting |
| `design/tools/verify_tokens.mjs` | Documentation | `design` | 11786 | `12-prototype-and-design` | Production/supporting |
| `docs/AGENT_GUIDANCE.md` | Documentation | `docs` | 27005 | `00-repository-foundation` | Production/supporting |
| `docs/CASE_STUDY_RUSTYFILES.md` | Documentation | `docs` | 17584 | `00-repository-foundation` | Production/supporting |
| `docs/CONTRACTS.md` | Documentation | `docs` | 5885 | `00-repository-foundation` | Production/supporting |
| `docs/FIREBASE_TESTLAB.md` | Documentation | `docs` | 2366 | `00-repository-foundation` | Production/supporting |
| `docs/cr/README.md` | Documentation | `docs` | 283 | `00-repository-foundation` | Production/supporting |
| `docs/cr/TEMPLATE.md` | Documentation | `docs` | 509 | `00-repository-foundation` | Production/supporting |
| `docs/design/DESIGN_BRIEF.md` | Documentation | `docs` | 5559 | `00-repository-foundation` | Production/supporting |
| `docs/gates/G1.md` | Documentation | `docs` | 3032 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/ARCHITECTURE.md` | Documentation | `docs` | 22181 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/AUDIT.md` | Documentation | `docs` | 51371 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/BASELINE.md` | Documentation | `docs` | 14932 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/MASTER_PROMPT.md` | Documentation | `docs` | 8960 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/MIGRATION.md` | Documentation | `docs` | 37381 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/PHASE_TEMPLATE.md` | Documentation | `docs` | 625 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/PROGRESS.md` | Documentation | `docs` | 9066 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/README.md` | Documentation | `docs` | 4756 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/REVIEW.md` | Documentation | `docs` | 672 | `00-repository-foundation` | Production/supporting |
| `docs/refactoring/RISKS.md` | Documentation | `docs` | 20609 | `00-repository-foundation` | Production/supporting |
| `docs/wp/README.md` | Documentation | `docs` | 677 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-0.md` | Documentation | `docs` | 8545 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-1.md` | Documentation | `docs` | 27547 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-10.md` | Documentation | `docs` | 10963 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-11.md` | Documentation | `docs` | 4500 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-12.md` | Documentation | `docs` | 15310 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-13.md` | Documentation | `docs` | 5285 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-2.md` | Documentation | `docs` | 18272 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-3.md` | Documentation | `docs` | 9381 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-4.md` | Documentation | `docs` | 18175 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-5.md` | Documentation | `docs` | 18171 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-6.md` | Documentation | `docs` | 11725 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-7.md` | Documentation | `docs` | 8401 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-8.md` | Documentation | `docs` | 11587 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-9.md` | Documentation | `docs` | 4873 | `00-repository-foundation` | Production/supporting |
| `docs/wp/WP-D.md` | Documentation | `docs` | 2945 | `00-repository-foundation` | Production/supporting |
| `plan/ORCHESTRATE.md` | Documentation | `plan` | 3030 | `00-repository-foundation` | Production/supporting |
| `plan/tasks.json` | Documentation | `plan` | 12376 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-0.md` | Documentation | `plan` | 3107 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-1.md` | Documentation | `plan` | 2233 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-10.md` | Documentation | `plan` | 2142 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-11.md` | Documentation | `plan` | 1750 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-12.md` | Documentation | `plan` | 2156 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-13.md` | Documentation | `plan` | 1476 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-2.md` | Documentation | `plan` | 2163 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-3.md` | Documentation | `plan` | 2010 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-4.md` | Documentation | `plan` | 1844 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-5.md` | Documentation | `plan` | 2667 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-6.md` | Documentation | `plan` | 1772 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-7.md` | Documentation | `plan` | 1749 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-8.md` | Documentation | `plan` | 2082 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-9.md` | Documentation | `plan` | 2374 | `00-repository-foundation` | Production/supporting |
| `plan/tasks/WP-D.md` | Documentation | `plan` | 4128 | `00-repository-foundation` | Production/supporting |
| `prototype/index.html` | Experimental.code | `prototype` | 1216 | `12-prototype-and-design` | Experimental |
| `prototype/metadata.json` | Experimental.code | `prototype` | 313 | `12-prototype-and-design` | Experimental |
| `prototype/package.json` | Experimental.code | `prototype` | 887 | `12-prototype-and-design` | Experimental |
| `prototype/public/assets/aistudio/image_77d3ba20.png` | Experimental.code | `prototype` | 11400 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/public/assets/aistudio/rustyfiles-pro-1-home_7922a6f2.png` | Experimental.code | `prototype` | 144318 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/public/assets/aistudio/rustyfiles-pro-2-browser-selection_3360bec3.png` | Experimental.code | `prototype` | 97350 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/public/assets/aistudio/rustyfiles-pro-3-tablet-workspace_16b523c6.png` | Experimental.code | `prototype` | 199316 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/public/assets/aistudio/rustyfiles-pro-design-prompt_62c6e1b9.md` | Experimental.code | `prototype` | 4851 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/App.tsx` | Experimental.code | `prototype` | 41209 | `12-prototype-and-design` | Experimental |
| `prototype/src/assets/images/camera_botanical_glasshouse_1797713510668.jpg` | Experimental.code | `prototype` | 1093419 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/assets/images/camera_coastal_bridge_1797713510521.jpg` | Experimental.code | `prototype` | 811346 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/assets/images/camera_espresso_desk_1797713506659.jpg` | Experimental.code | `prototype` | 810633 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/assets/images/camera_mountain_dusk_1797713510163.jpg` | Experimental.code | `prototype` | 785724 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/assets/images/photo_city_rain_1797712698236.jpg` | Experimental.code | `prototype` | 1126371 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/assets/images/photo_coastal_cliff_1797712698308.jpg` | Experimental.code | `prototype` | 928033 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/assets/images/photo_espresso_desk_1797712695124.jpg` | Experimental.code | `prototype` | 833710 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/assets/images/photo_mountain_trail_1797712697545.jpg` | Experimental.code | `prototype` | 956217 | `12-prototype-and-design` | Supporting/generated where stated by source |
| `prototype/src/components/BrowserPane.tsx` | Experimental.code | `prototype` | 45076 | `12-prototype-and-design` | Experimental |
| `prototype/src/components/FileIcon.tsx` | Experimental.code | `prototype` | 1837 | `12-prototype-and-design` | Experimental |
| `prototype/src/components/InspectorPanel.tsx` | Experimental.code | `prototype` | 6288 | `12-prototype-and-design` | Experimental |
| `prototype/src/components/Modals.tsx` | Experimental.code | `prototype` | 23147 | `12-prototype-and-design` | Experimental |
| `prototype/src/components/ProNavigation.tsx` | Experimental.code | `prototype` | 12145 | `12-prototype-and-design` | Experimental |
| `prototype/src/components/QuickPreviewModal.tsx` | Experimental.code | `prototype` | 17882 | `12-prototype-and-design` | Experimental |
| `prototype/src/components/SecondaryViews.tsx` | Experimental.code | `prototype` | 69888 | `12-prototype-and-design` | Experimental |
| `prototype/src/components/StorageBreakdownChart.tsx` | Experimental.code | `prototype` | 5584 | `12-prototype-and-design` | Experimental |
| `prototype/src/data/seedFs.ts` | Experimental.code | `prototype` | 13446 | `12-prototype-and-design` | Experimental |
| `prototype/src/index.css` | Experimental.code | `prototype` | 6440 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/bigFiles.test.ts` | Experimental.code | `prototype` | 2118 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/bigFiles.ts` | Experimental.code | `prototype` | 1690 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/bulkRename.ts` | Experimental.code | `prototype` | 4832 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/favorites.test.ts` | Experimental.code | `prototype` | 1727 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/favorites.ts` | Experimental.code | `prototype` | 1934 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/fileChips.test.ts` | Experimental.code | `prototype` | 1682 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/fileChips.ts` | Experimental.code | `prototype` | 4734 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/fsLogic.test.ts` | Experimental.code | `prototype` | 6799 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/fsOps.ts` | Experimental.code | `prototype` | 26244 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/fsTypes.ts` | Experimental.code | `prototype` | 4634 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/preview.ts` | Experimental.code | `prototype` | 5586 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/search.ts` | Experimental.code | `prototype` | 2832 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/seedData.ts` | Experimental.code | `prototype` | 21176 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/storageBreakdown.test.ts` | Experimental.code | `prototype` | 1774 | `12-prototype-and-design` | Experimental |
| `prototype/src/lib/storageBreakdown.ts` | Experimental.code | `prototype` | 2494 | `12-prototype-and-design` | Experimental |
| `prototype/src/main.tsx` | Experimental.code | `prototype` | 159 | `12-prototype-and-design` | Experimental |
| `prototype/src/types/fs.ts` | Experimental.code | `prototype` | 1742 | `12-prototype-and-design` | Experimental |
| `prototype/src/utils/fsLogic.test.ts` | Experimental.code | `prototype` | 5027 | `12-prototype-and-design` | Experimental |
| `prototype/src/utils/fsLogic.ts` | Experimental.code | `prototype` | 16833 | `12-prototype-and-design` | Experimental |
| `prototype/tsconfig.json` | Experimental.code | `prototype` | 561 | `12-prototype-and-design` | Experimental |
| `prototype/vite.config.ts` | Experimental.code | `prototype` | 1776 | `12-prototype-and-design` | Experimental |
| `rust-toolchain.toml` | Configuration | `.` | 147 | `11-build-and-ci` | Production/supporting |
| `scripts/cs-slint-check.ps1` | Build.infrastructure | `scripts` | 2443 | `11-build-and-ci` | Production/supporting |
| `scripts/gen-icons.mjs` | Build.infrastructure | `scripts` | 5923 | `11-build-and-ci` | Production/supporting |
| `spikes/.gitignore` | Experimental.code | `spikes` | 175 | `13-experimental-code` | Experimental |
| `spikes/README.md` | Experimental.code | `spikes` | 6338 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/Cargo.lock` | Experimental.code | `spikes` | 140792 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/Cargo.toml` | Experimental.code | `spikes` | 1141 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/app/build.gradle.kts` | Experimental.code | `spikes` | 707 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/app/src/main/AndroidManifest.xml` | Experimental.code | `spikes` | 920 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/app/src/main/res/values/strings.xml` | Experimental.code | `spikes` | 114 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/build.gradle.kts` | Experimental.code | `spikes` | 74 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/gradle.properties` | Experimental.code | `spikes` | 107 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/gradle/wrapper/gradle-wrapper.jar` | Experimental.code | `spikes` | 43583 | `13-experimental-code` | Supporting/generated where stated by source |
| `spikes/s1-slint-hello/android/gradle/wrapper/gradle-wrapper.properties` | Experimental.code | `spikes` | 253 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/gradlew` | Experimental.code | `spikes` | 8762 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/gradlew.bat` | Experimental.code | `spikes` | 2872 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/android/settings.gradle.kts` | Experimental.code | `spikes` | 334 | `13-experimental-code` | Experimental |
| `spikes/s1-slint-hello/src/lib.rs` | Experimental.code | `spikes` | 2981 | `13-experimental-code` | Experimental |
| `spikes/s2-virtual-list/Cargo.lock` | Experimental.code | `spikes` | 140947 | `13-experimental-code` | Experimental |
| `spikes/s2-virtual-list/Cargo.toml` | Experimental.code | `spikes` | 1191 | `13-experimental-code` | Experimental |
| `spikes/s2-virtual-list/src/arena.rs` | Experimental.code | `spikes` | 6746 | `13-experimental-code` | Experimental |
| `spikes/s2-virtual-list/src/bin/s2_bench.rs` | Experimental.code | `spikes` | 6282 | `13-experimental-code` | Experimental |
| `spikes/s2-virtual-list/src/lib.rs` | Experimental.code | `spikes` | 8272 | `13-experimental-code` | Experimental |
| `spikes/s2-virtual-list/src/model.rs` | Experimental.code | `spikes` | 4088 | `13-experimental-code` | Experimental |
| `spikes/s3-storage/Cargo.lock` | Experimental.code | `spikes` | 372 | `13-experimental-code` | Experimental |
| `spikes/s3-storage/Cargo.toml` | Experimental.code | `spikes` | 369 | `13-experimental-code` | Experimental |
| `spikes/s3-storage/src/main.rs` | Experimental.code | `spikes` | 9993 | `13-experimental-code` | Experimental |
| `spikes/s4-bridge/Cargo.lock` | Experimental.code | `spikes` | 4768 | `13-experimental-code` | Experimental |
| `spikes/s4-bridge/Cargo.toml` | Experimental.code | `spikes` | 465 | `13-experimental-code` | Experimental |
| `spikes/s4-bridge/java/dev/rustyfiles/spike/s4/BridgeSpike.java` | Experimental.code | `spikes` | 1486 | `13-experimental-code` | Experimental |
| `spikes/s4-bridge/src/bin/s4_bench.rs` | Experimental.code | `spikes` | 2297 | `13-experimental-code` | Experimental |
| `spikes/s4-bridge/src/lib.rs` | Experimental.code | `spikes` | 4896 | `13-experimental-code` | Experimental |
