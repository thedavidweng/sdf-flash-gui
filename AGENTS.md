# SDF Flash GUI

Cross-platform Rust GUI and CLI for dumping and flashing optical-drive firmware.

- Add a test only when it catches a product bug that no existing test catches: [shared test rules](https://github.com/thedavidweng/.github/blob/main/AGENTS.md#tests-and-ci).
- Before committing/pushing, run `mise run gate` (`cargo fmt -- --check`, `cargo clippy -- -D warnings`, `cargo test`, workflow lint, and conventions).
- Keep this single root `AGENTS.md`; never add `CLAUDE.md`, `GEMINI.md`, `.cursorrules`, `.windsurfrules`, or `.clinerules`.
- Standards baseline: `thedavidweng/home` (`docs/standards.md`).
- Hooks are managed by hk via mise; run `mise install` to install them. The pre-commit format check is mandatory: never bypass it with `--no-verify` or `HK=0`. CI runs clippy on Linux. It runs tests on Linux for a pull request that changes code, and on every platform once a day.
- Before non-trivial changes, read all existing [ADRs](docs/adr/).

Read the relevant detail:

- [Tests and coverage](docs/agents/testing-and-coverage.md) — tests and lifecycle checks.
- [Rust conventions](docs/agents/rust-conventions.md) — parser and comment rules.
- [Contribution workflow](docs/agents/contributing.md) — hooks, commits, ADR policy.
- [Domain guide](docs/agents/domain.md) and [Issue tracker](docs/agents/issue-tracker.md).
