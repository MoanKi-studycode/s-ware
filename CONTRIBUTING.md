<kbd>**English**</kbd> <kbd>[Tiếng Việt](CONTRIBUTING-vi.md)</kbd>

# Contributing

Thank you for your interest. Issues and pull requests can be written in Vietnamese or English.

## Before you start

- Read the [project rules](CLAUDE.md) (Vietnamese) and the [design](docs/DESIGN.md).
- For large changes, open an issue to discuss them first.
- For security vulnerabilities, follow [SECURITY.md](SECURITY.md) and don't open an issue.

## Branches

`main` always builds and only accepts changes through pull requests. Create short-lived branches from `main`:

| Prefix | Used for |
|---|---|
| `tinh-nang/` | New features |
| `sua-loi/` | Bug fixes, fewer false alarms |
| `tai-lieu/` | Documentation |
| `phat-hanh/` | Preparing a release |

Pull requests are squashed into one commit, and the branch is deleted after merging.

## Sending changes

1. Each pull request does one thing.
2. Run `bash scripts/check.sh` in Git Bash. It checks documents, formatting, common mistakes and tests, the same way CI does. If `src/guard.rs` fails, your change touches a safety boundary: explain in the pull request why it has to. Don't run the tests marked `#[ignore]` on a machine you use, because they change real Windows settings.
3. Say which parts were tested on real Windows and which were not.
4. Write the description in one language, English or Vietnamese. For the Vietnamese form, add `?expand=1&template=vi.md` to the address of the page where you open the pull request.
5. Wait for CI to pass.

## New detection rules

A pull request that adds a rule must include:

- Tests for cases it must catch and cases that are easy to flag by mistake.
- A title and details that let users check the finding themselves.
- The points in the README table, in both Vietnamese and English.

Never add malware files to the repository, even in a password-protected archive.

## Documentation

Each language has its own file: `NAME.md` is English and `NAME-vi.md` is Vietnamese. Never mix both in one file. The Vietnamese version is the original; when you change one, change the other. Check with:

```
bash scripts/check-docs.sh
```
