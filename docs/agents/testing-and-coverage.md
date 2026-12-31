# Testing and coverage

## Test changes alongside code

Follow the [shared test rules](https://github.com/thedavidweng/.github/blob/main/AGENTS.md#tests-and-ci). In this repository:

- New behavior: extend an existing test first. Add one only for a bug that no other test would catch.
- Bug fixes: keep one regression test that fails on the old behavior.
- Logic refactors: keep or relocate tests that still describe the behavior.
- Security limits, caps, error paths, and early returns: exercise each changed branch.
- Process cancellation, forced termination and backend exit: exercise each exit path and assert backend child processes are reaped before dropping handles.

## Every change

Run before committing/pushing:

```sh
cargo fmt
cargo fmt -- --check
cargo clippy -- -D warnings
cargo test
```

## Changes to `src/`

Do not add tests only to raise a coverage percentage, and do not treat a coverage number as a merge or push requirement. Add or update tests that describe behavior: new features, bug regressions, error paths, and process lifecycle.

An optional local report is available if you want to see which lines the tests touch:

```sh
./scripts/coverage.sh html
./scripts/coverage.sh report
```

CI runs clippy and tests on Linux for a pull request that changes code. macOS (Intel/Apple Silicon), Windows and the AppImage run once a day, and on a pull request that changes dependencies, packaging or platform files. Validate available platforms, and at minimum run local fmt/clippy/test.
