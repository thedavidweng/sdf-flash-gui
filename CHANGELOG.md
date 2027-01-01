# Changelog

All notable changes to this project are documented here.
Entries are generated from [Conventional Commits](https://www.conventionalcommits.org/).
## [Unreleased]

### 🚀 Features

- **updates:** In-app updates with cargo-packager-updater (#116)

### 🐛 Bug Fixes

- Improve website accessibility and performance (#98)
- **deps:** Bump url to 2.5.9 for RUSTSEC-2026-0592 (#109)
- **ui:** Drop decorative icons, idle READY bar and stack talk (#124)

### 💼 Other

- **deps:** Bump the github-actions group with 2 updates (#89)
- **deps:** Bump the github-actions group with 2 updates (#101)
- **deps:** Bump rfd from 0.17.2 to 0.18.0 (#104)
- **deps:** Bump the github-actions group with 5 updates (#105)
- **deps:** Bump the github-actions group with 2 updates (#108)
- **deps:** Bump the github-actions group with 4 updates (#111)
- **deps:** Bump sha2 from 0.11.1 to 0.11.3 (#114)
- **deps:** Bump the github-actions group with 3 updates (#115)
- **deps:** Bump serde_json from 1.0.154 to 1.0.157 (#125)
- **deps:** Bump libc from 0.2.190 to 0.2.191 (#126)
- **deps:** Bump the github-actions group with 3 updates (#127)
- **deps:** Bump dtolnay/rust-toolchain from 683b588c487a69d01f6c6ddf40f036ff682cc2c8 to d915a31d3cb64096b97269d1c7dd6373c82e7d31
- **deps:** Bump serde from 1.0.229 to 1.0.230 (#131)
- **deps:** Bump the github-actions group with 4 updates (#132)
- **deps:** Bump libc from 0.2.191 to 0.2.192 (#138)
- **deps:** Bump the github-actions group with 5 updates (#139)
- **deps:** Bump jdx/jactionlint from 2.7.1 to 3.0.0
- **deps:** Bump jdx/jactionlint from 3.0.0 to 3.1.0 in the github-actions group (#142)

### 📚 Documentation

- Drop the pre-push gate from the contributing notes (#97)

### ⚡ Performance

- Optimize firmware identification and binary scanning (#120)
- **gui:** Cache log lines and split main panel (#123)
- **gui:** Amortize log trimming and cache frame strings (#135)
- Fuse firmware binary scan and zero-copy drive parsing (#134)
- **gui:** Cut per-frame validation syscalls and allocations (#143)
- Stream SDF0 parsing and trim CLI allocations (#145)
- **core:** Optimize command planning and drive classification (#147)
- Single-pass probe and indexed firmware lookup (#146)

### 🧪 Testing

- Give each start gate test a unique directory (#151)

### ⚙️ Miscellaneous Tasks

- **changelog:** Sync CHANGELOG.md (#83)
- **deps:** Auto-merge eligible non-major updates and approve when review is required (#85)
- **changelog:** Sync CHANGELOG.md (#86)
- **deps:** Auto-merge Actions pin refreshes (#87)
- **changelog:** Sync CHANGELOG.md (#88)
- **ci:** Align appimage rust-toolchain pin with current v1 commit (#92)
- **changelog:** Sync CHANGELOG.md (#91)
- Bump action pins and install prebuilt dev tools (#94)
- Migrate git hooks to hk (#96)
- **changelog:** Sync CHANGELOG.md (#95)
- Let the tap update the Homebrew cask (#100)
- **deps:** Use the shared Dependabot auto-merge workflow (#102)
- **changelog:** Sync CHANGELOG.md
- Correct the action-gh-release pin comment to v3.0.4 (#106)
- **changelog:** Sync CHANGELOG.md (#107)
- **changelog:** Sync CHANGELOG.md (#110)
- Align repo with engineering standards (#112)
- **changelog:** Sync CHANGELOG.md (#113)
- **updates:** Sync minisign public key with BWS signing key (#118)
- **changelog:** Sync CHANGELOG.md (#117)
- **changelog:** Sync CHANGELOG.md (#122)
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md (#130)
- **changelog:** Sync CHANGELOG.md (#137)
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- Run lightweight jobs on ubuntu-slim (#149)
- **changelog:** Sync CHANGELOG.md (#150)
- Test pull requests in a fast lane and the rest daily (#152)
- **changelog:** Sync CHANGELOG.md (#153)
- Require one check that covers every CI job (#154)
## [1.1.4] - 2026-10-17

### 🐛 Bug Fixes

- **packaging:** Enable AppImageUpdate delta updates (#84)
## [1.1.3] - 2026-10-17

### 🐛 Bug Fixes

- **packaging:** Keep generated Homebrew cask audit clean (#81)
- **packaging:** Validate executable AppImage and offline startup (#82)

### 💼 Other

- **deps:** Bump dtolnay/rust-toolchain (#74)

### ⚙️ Miscellaneous Tasks

- **changelog:** Sync CHANGELOG.md (#76)
## [1.1.2] - 2026-10-17

### 🐛 Bug Fixes

- **release:** Build notarized Intel packages on Apple Silicon (#80)
## [1.1.1] - 2026-10-17

### 🚀 Features

- Add GitHub Pages site with in-browser web demo (#53)
- **site:** Add one-line install scripts and show the command above Download
- **site:** Serve the site at sdf-flash-gui.blahaj.uk

### 🐛 Bug Fixes

- **site:** Point Download at the install section and rebalance the hero
- **release:** Upload the AppImage with the packager's .AppImage case
- **packaging:** Use postflight_steps in homebrew cask template
- **release:** Require Developer ID notarized macOS artifacts (#71)

### 💼 Other

- **deps:** Bump serde_json from 1.0.151 to 1.0.154 (#73)
- **deps:** Bump sha2 from 0.11.0 to 0.11.1 (#72)

### 📚 Documentation

- Refactor agent guide with progressive disclosure (#70)

### 🎨 Styling

- **site:** Match the app's egui look and drop decorative accents

### 🧪 Testing

- Synchronize exited probe child fixtures (#75)

### ⚙️ Miscellaneous Tasks

- **changelog:** Sync CHANGELOG.md for v1.1.0
- Land changelog updates through a pull request (#49)
- Drop checks permission from changelog workflows (#50)
- Quote the changelog workflow command (#51)
- **changelog:** Sync CHANGELOG.md (#52)
- Adopt jactionlint 1.8.2 for workflow linting
- Validate workflows with jactionlint v1.8.2
- **changelog:** Sync CHANGELOG.md (#62)
- Land changelog updates on one long-lived branch (#63)
- **changelog:** Sync CHANGELOG.md (#64)
- Migrate official workflow audit v2 and harden release policies (#67)
- Align official lint with the latest stable release (#69)
- **changelog:** Sync CHANGELOG.md (#68)
- Skip draft checks and cancel stale runs (#77)
- **release:** Prepare signed 1.1.1 release (#78)
## [1.1.0] - 2026-10-04

### 🚀 Features

- Upgrade eframe to 0.35

### 🐛 Bug Fixes

- **release:** Keep #{version} in Homebrew cask URLs

### 💼 Other

- **deps:** Bump thiserror from 2.0.19 to 2.0.20
- **deps:** Bump softprops/action-gh-release (#43)
- **deps:** Bump Swatinem/rust-cache (#41)
- **deps:** Bump codecov/codecov-action (#42)
- **deps:** Bump the github-actions group with 2 updates (#44)
- **deps:** Bump thiserror from 2.0.20 to 2.0.21 (#45)
- **deps:** Bump eframe and egui to 0.36.2 (#47)

### ⚙️ Miscellaneous Tasks

- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md for v1.0.0
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- Move Node to 24 LTS and bump GitHub Actions (#34)
- **changelog:** Sync CHANGELOG.md
- Run lightweight jobs on ubuntu-slim (#35)
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- Pin GitHub Actions to immutable SHAs (#39)
- **changelog:** Sync CHANGELOG.md
- Add Dependabot auto-merge (pull_request_target + secure policy)
- **deps:** Dependabot cooldown + grouped actions for safer auto-merge
- **deps:** Normalize Dependabot config (dedupe, cooldown, groups)
- **deps:** Fix Dependabot cooldown (github-actions only supports default-days)
- Restrict checkout credentials and token permissions (#46)
- **release:** 1.1.0 (#48)
## [1.0.0] - 2026-07-25

### 🚀 Features

- Persist settings and quiet empty-drive idle UI

### 🐛 Bug Fixes

- Detect firmware encryption from binary content + ADRs 0001/0002 (#23)
- Cover plan_block defensive branches and test assertion patterns
- **ui:** Harden accessibility, theming, and empty-state density
- **ui:** Refine density, log panel, and settings window sizing
- **ui:** Show Start shortcut tooltip when the button is enabled
- Release-hardening audit fixes across process, GUI, and firmware paths

### 💼 Other

- **deps:** Bump thiserror from 2.0.18 to 2.0.19
- **deps:** Bump serde from 1.0.228 to 1.0.229
- **deps:** Bump serde_json from 1.0.150 to 1.0.151
- **deps:** Refresh lockfile to clear quick-xml RUSTSEC-2026-0194/0195

### 🚜 Refactor

- Deepen firmware_db, start_gate, and WorkerMsg interfaces
- Derive product name from Cargo.toml packager metadata
- **i18n:** Drop dead key, English-identical arms, and if/else prefix chain
- Apply verified simplification audit across domain modules
- Consolidate deep modules per architecture review

### 📚 Documentation

- Adopt uppercase AGENTS.md as the canonical agent rulebook
- Fix stale architecture tree, security version table, and triage labels
- Correct AGENTS module list and amend ADR 0003 for private helpers

### 🧪 Testing

- Hit remaining patch lines for 100% codecov
- Cover quiet list-drives match skip arm for patch gate

### ⚙️ Miscellaneous Tasks

- **changelog:** Sync CHANGELOG.md for v0.4.0
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- Gate explanatory comments on added lines per ADR 0002
- Enforce coverage-threshold sync and drop dead release glob
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- **release:** Per-target checksum assets and clean changelog group headers
- **release:** 1.0.0 — version bump, supported-versions table, safe-use reality
## [0.4.0] - 2026-07-10

### 🚀 Features

- Detect LibreDrive support from sdftool --info output
- Show SDF.bin version in Drive Properties panel
- Robust optical drive detection and MakeMKV-style properties

### 🐛 Bug Fixes

- Auto-detect respects user-selected backend
- Forward sdf_version through ProbeComplete to GUI state
- Use explicit f32 suffix for Stroke width literal
- Sync mock tool file before exec to avoid ETXTBSY on Linux
- Correct LibreDrive not-possible parsing and cover status paths
- Eliminate Linux ETXTBSY flake in orchestration tests
- Align probe invalidate rules and enforce local Codecov gates
- Harden patch coverage gate and close residual project gaps
- Invalidate probe cache when drive identity changes
- Validate recovery token graphics; restore PathBuf for Linux OS
- Compile pure macOS drive parsers on all targets
- Move pure macOS drive parsers into drive/parse
- Cfg-gate mac drive parsers for test or macos
- Import mac drive parsers only on macOS
- Cover mac drive parser edge cases for patch gate
- Run parse_drive_list_four_fields on all platforms
- Un-nest codecov comment so yaml validates

### 🚜 Refactor

- Drop dead i18n keys and duplicate helpers
- Deepen modules per architecture review

### 📚 Documentation

- Fix sdftool is not standalone, both backends bundled with MakeMKV
- Note absolute coverage floor matches Codecov + gate
- Refresh README for post-refactor architecture
- Drop binary size note from README

### 🧪 Testing

- Close workers.rs Codecov patch gaps from dead match arms

### ⚙️ Miscellaneous Tasks

- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md for v0.3.0
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- Stop tracking generated lcov.info
- **changelog:** Sync CHANGELOG.md
- Align Codecov project status with coverage-gate absolute floor
- **release:** V0.4.0
## [0.3.0] - 2026-07-09

### 🚀 Features

- Add user-facing safety warnings for firmware flashing
- Identify firmware by binary content + SHA-256 hash database
- Replace first-run modal with settings-button nudge
- Link MakeMKV in About and no-backend banner

### 🐛 Bug Fixes

- Address PR review on shared flash pipeline
- Suppress no-manifest warnings on recover flash
- Harden coverage ignore join and validate_flash log
- Restore exit code 1 for dry-run flash without --confirm
- Reset encrypted_write on firmware load and fix Recover mode reason
- Align encrypted auto-detect threshold with probe and soften two-step text
- Downgrade filename-based encrypted detection to advisory hint
- Firmware_db binary search bugs from review
- Serde default for mt1939 + remove dead classify_firmware

### 🚜 Refactor

- Share flash/probe pipeline between CLI and GUI
- Drop dead SDF0 offset errors after structured-header gate
- Remove unused manifest system
- Fix PR review cleanup items

### 📚 Documentation

- Align agents.md Codecov patch target with 100% gate

### 🧪 Testing

- Raise coverage and harden worker spawn waits
- Fix duplicate test attribute and dead-code warning
- Cover OutcomeRunner streaming and Failed list path
- Close remaining patch gaps and pin Codecov thresholds
- Cover remaining patch gaps in ops and workers
- Cover ops/workers patch residual branches
- Cover firmware_db resolve_model/resolve_form_factor_with_sdf branches
- Cover settings_nudge edge branches for 100% patch

### ⚙️ Miscellaneous Tasks

- **changelog:** Sync CHANGELOG.md for v0.2.0
- Ignore legacy SDFFlashGUI DMGs when updating homebrew tap
- **changelog:** Sync CHANGELOG.md
- Centralize coverage ignores and re-home NativeRunner
- Pin Codecov patch to 100% and project to 99%
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- Bump version to 0.3.0 and fix flaky process tests
## [0.2.0] - 2026-06-26

### 🚀 Features

- **i18n:** Complete GUI internationalization with 30 languages
- **gui:** Firmware safety, cancellable flash, egui 0.34, and v0.2.0

### 🐛 Bug Fixes

- Cargo fmt and clippy lint
- Address greptile review comments
- Reset progress_indeterminate in DrivesListed handler
- Address greptile review comments
- Tighten l10n key count assertion to exact bound
- Give can_start_read_invalid_sdf_path a valid tool_path
- Eliminate uncovered closing-brace line in refresh_drives_empty
- Correct misleading comment in sdf.rs and contradictory test name in orchestration.rs
- Remove unused pick_file from FileDialog trait — clippy dead_code
- Address greptile review — restore initial-dir hint in browse_firmware, trim combined() consistently
- **gui:** Mark probe handled after force-kill to stop auto-reprobe loop
- Set product display name to SDF Flash GUI
- Unify SDF Flash GUI display name across all platforms

### 💼 Other

- **deps:** Bump env_logger from 0.11.10 to 0.11.11
- **deps:** Bump sha2 from 0.10.9 to 0.11.0
- **deps:** Bump codecov/codecov-action from 5 to 7
- **deps:** Bump actions/download-artifact from 7 to 8

### 🚜 Refactor

- Resolve all architecture review candidates
- Remove dead code, deduplicate AppState, simplify combined()
- **gui:** Extract views module and responsive layout

### 📚 Documentation

- Add Homebrew install command to README
- Restructure README — icon, title, badges, then divider
- Center title and badges, remove divider
- Keep agent guide lifecycle testing guidance generic

### 🎨 Styling

- Apply cargo fmt to gui modules

### 🧪 Testing

- Maximize coverage — 265 tests, 93.9% line coverage
- Maximize coverage — 324 tests, 99.04% line coverage
- Add firmware pack e2e suite and restore codecov patch coverage

### ⚙️ Miscellaneous Tasks

- Simplify homebrew tap, add codecov config and badges
- Replace deprecated macos-13 with macos-15-intel
- Exclude drive.rs from coverage — platform-specific code untestable on Linux
- Git-cliff release automation, codecov, and workflow fixes
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md for v0.2.0
- Match x64 DMG filename in homebrew tap release step
- **changelog:** Sync CHANGELOG.md
- Split fmt/clippy checks and update GitHub Actions
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
- Extract Homebrew cask template with quarantine postflight
- **changelog:** Sync CHANGELOG.md
- **changelog:** Sync CHANGELOG.md
## [0.1.0] - 2026-06-24

### 🚀 Features

- Create GitHub Release + auto-update Homebrew tap on tag push

### 🐛 Bug Fixes

- Cargo-packager format (msi→wix), cargo fmt, linguist-vendored for Credits.html

### 🚜 Refactor

- Split UI into toolbar, status bar, and central content panels
- Align gui with egui native patterns

### ⚙️ Miscellaneous Tasks

- Add Codecov coverage reporting via cargo-llvm-cov
- Each build uploads to Release directly, codecov token, homebrew downloads from release
- Split macOS build, homebrew tap only waits for macOS
- Homebrew tap progressive update - arm first, intel silently added later
