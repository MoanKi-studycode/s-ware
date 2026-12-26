<kbd>**English**</kbd> <kbd>[Tiếng Việt](RELEASING-vi.md)</kbd>

# Releasing

Nothing has been released yet. Building and drafting a release is automated in `.github/workflows/release.yml`; publishing is always done by hand.

## Version numbers

Following [Semantic Versioning](https://semver.org/): `vMAJOR.MINOR.PATCH`.

| Change | Example |
|---|---|
| Test version before a final release | `v0.1.0-rc.1` |
| New features | `v0.1.0` to `v0.2.0` |
| Only bug fixes or fewer false alarms | `v0.2.0` to `v0.2.1` |
| Stable enough to recommend for daily use | `v1.0.0` |

The version number lives only in `internal/server/server.go` and must match the tag, apart from the `-rc.1` part of a test version. A tag that doesn't match is rejected. The packaging command copies it into the version information of the `.exe`.

## What each release contains

| File | Purpose |
|---|---|
| `S-ware-Setup.exe` | Installs S-ware in the folder you choose, with a Start menu shortcut and an uninstaller |
| `S-ware.exe` | Runs directly, no installation |
| `SHA256SUMS.txt` | Hashes for checking the download |
| GitHub provenance attestation | Proves the file was built from the code in this repository |
| Release notes | In English, with a link to the Vietnamese changelog on the first line |

The `.exe` is only ever built by GitHub Actions from a tag, never uploaded from a personal machine. To try a package on your own machine first, run `go run ./scripts/dong-goi`; the result is in the `dist` folder.

## Steps

1. Close every issue in the milestone, or move it to the next version.
2. Create a `phat-hanh/vX.Y.Z` branch, update the version number and the [changelog](../CHANGELOG.md), and merge into `main` through a pull request.
3. Create a test tag `vX.Y.Z-rc.1`. GitHub Actions checks that the tag is on `main`, runs every test, builds the file and creates a draft.
4. Download the test version and complete the checklist below on real Windows.
5. If there are problems, fix them and create `rc.2`. If not, create the `vX.Y.Z` tag.
6. Review the draft, then publish it.

## Checklist

- [ ] CI is green on `main`.
- [ ] The hash of the downloaded file matches `SHA256SUMS.txt`.
- [ ] Opens on Windows 10 and Windows 11, with a standard account and an administrator account.
- [ ] No system file is reported as suspicious.
- [ ] Disable and then undo one startup item and one service (from v0.3.0).
- [ ] Install, install again over it, then uninstall from Windows Settings.
- [ ] CPU and RAM are within the [targets](DESIGN.md#performance-targets).
- [ ] Scanned with Microsoft Defender. If it is flagged by mistake, submit the file to Microsoft for review before publishing.

## Code signing

Until the file is signed, Windows SmartScreen may show a warning when it is opened. The release notes must say so and explain how to check the hash.

The planned route is to apply to the [SignPath Foundation](https://signpath.org/), which signs approved open source projects for free. Signing is a requirement for v1.0.0.

## When a published release has a problem

- Never change or move a published tag. Release a new patch version, such as `v0.2.1`.
- If the problem damages machines or is a vulnerability, add a warning at the top of the old release and remove its `.exe`.
- Record the cause in the [changelog](../CHANGELOG.md).
