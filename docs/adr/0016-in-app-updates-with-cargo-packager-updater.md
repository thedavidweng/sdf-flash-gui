# ADR 0016: In-app updates with cargo-packager-updater

- **Status**: Accepted
- **Date**: 2026-12-06

## Context

Users on macOS, Windows and Linux AppImage installs had no in-app update path:
each release required manually downloading and installing the new artifact.
The project already releases through cargo-packager 0.11.8, so its companion
updater crate fits the existing signing and packaging toolchain without adding
a webview or a second framework.

## Decision

The app checks for updates on launch with `cargo-packager-updater = "=0.2.3"`,
pinned exactly because the crate's main branch carries unreleased behavior
changes; a newer release is only adopted once it is at least two weeks old.
Update payloads are verified with a minisign signature against a public key
embedded in `src/updater.rs`; the private key lives only in the
`CARGO_PACKAGER_SIGN_PRIVATE_KEY` GitHub Actions secret and an offline
password-manager backup, never in the repository.

Each release job writes one manifest per platform it builds
(`update-{macos,windows,linux}-{arch}.json`) and uploads it to the release;
there is no merge job. The update endpoint is the `releases/latest/download`
URL of each manifest, with `{{target}}` and `{{arch}}` substituted by the
updater crate. Payload formats are `app` (tarball of the notarized macOS app,
signed after notarization so the signature matches the shipped bytes), `wix`
(the existing MSI) and `appimage` (the existing AppImage). The macOS app
payload is deliberately not signed during the initial `cargo packager` run,
because notarization changes the app afterwards.

Linux `.deb` installs never self-update (the system package manager owns
them), so the updater only runs on Linux when `$APPIMAGE` is set. The existing
AppImage zsync update information is kept unchanged: it serves AppImageUpdate
and is independent of the in-app path.

On Windows, the updater crate runs `msiexec` and relaunches the installed
executable itself; on macOS and Linux the app relaunches the current
executable (the `$APPIMAGE` path on Linux) after a successful install. The MSI
`UpgradeCode` is stable across releases because cargo-packager derives it as a
UUIDv5 of the main binary name, so Windows upgrades install in place rather
than side by side.

The update prompt is a non-modal bar with an explicit **Install and Relaunch**
click; nothing installs without it. Network or parse errors (including the
temporary 404 while a release is still uploading) are logged and surface no
UI.

## Consequences

- Releases must upload all four manifests and payloads or some platforms
  silently never update.
- Rotating the signing key invalidates updates for all older installs, which
  can no longer verify new payloads; the key backup in the offline password
  manager is therefore release-critical.
- End-to-end update behavior is verified manually once per OS because it
  requires signed release artifacts on the real release channel.
