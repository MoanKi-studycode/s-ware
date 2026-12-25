<kbd>**English**</kbd> <kbd>[Tiếng Việt](CHANGELOG-vi.md)</kbd>

# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and version numbers follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- Interface laid out like Task Manager with six tabs: Processes, Performance, Startup apps, Scheduled tasks, Details, Services.
- Name, icon, publisher and version of each program. The publisher comes from a checked digital signature.
- Charts of CPU, each CPU thread, RAM, disks and network over the last 60 seconds.
- Details panel: command line, signature, account, administrator rights, hosted services, network connections.
- View services, scheduled tasks, startup items and WMI event consumers. They can't be enabled or disabled yet.
- Seven groups for every item, with an explanation of what happens if you turn it off. Running remote control software is always pointed out.
- Finds the real file being run by `rundll32.exe`, `powershell.exe`, `cmd.exe` and similar programs.
- Checks files of Store apps against the signed block map of their package.
- Stop, suspend and resume programs, with a Windows confirmation dialog. Core Windows parts are view only.
- Vietnamese interface with light and dark themes, served by a local server that listens only on `127.0.0.1`.
- System tray icon.
- Packaging command `go run ./scripts/dong-goi`: creates `S-ware.exe` with its icon and version information, plus `SHA256SUMS.txt`.
- Simulated machine: `--demo`, plus `--sach` to leave out the unusual programs.
- Design, roadmap and release process documents, in Vietnamese and English.
