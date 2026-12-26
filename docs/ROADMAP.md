<kbd>**English**</kbd> <kbd>[Tiếng Việt](ROADMAP-vi.md)</kbd>

# Roadmap

Each version is a [GitHub milestone](https://github.com/MoanKi-studycode/s-ware/milestones), and the individual tasks are issues in that milestone. A version starts only when the previous one meets its completion criteria. No release dates have been set.

## v0.1.0: Foundation

- Code skeleton, shared data types and a `--demo` simulation mode.
- Processes, Performance and Details tabs, laid out like Task Manager.
- View services and startup items, including the DLLs inside `svchost.exe`, sorted into groups.
- Check each file's signature, signature catalog and root certificate.
- Local server that listens only on `127.0.0.1`, with sessions and caller checks.
- Vietnamese interface, light and dark themes.

**Done when:** it runs on a real Windows 11 machine, and CPU and RAM have been measured against the [targets](DESIGN.md#performance-targets).

## v0.2.0: Know where things come from

- Compare Store apps with their package manifest.
- View scheduled tasks.
- Use all seven groups from the [design](DESIGN.md#groups), with an explanation of whether each item is safe to turn off. This version is view only.

**Done when:** no system file is flagged by mistake on one freshly installed Windows 10 machine and one Windows 11 machine.

## v0.3.0: Management

- Enable and disable startup items and tasks.
- Stop, start and change the startup type of services, showing dependent services.
- Confirmation before each change and undo for each item.

**Done when:** disabling and then undoing returns the machine to its exact previous state, tested in a virtual machine.

## v0.4.0: Detect unusual behavior

- Scoring, with an explanation for every sign.
- Four priority rules: hidden services and tasks, paste-this-command scams, registry persistence, weakened protection.
- Coin mining detection, including miners that stop when Task Manager opens.

**Done when:** every rule has tests for cases it must catch and cases that are easy to flag by mistake.

## v0.5.0: Go deeper

- Fake DLLs next to real apps, vulnerable drivers, memory inspection.
- Network traffic per app, UDP connections, bandwidth reselling apps.
- Hardware tab: drives, battery, RAM, GPU.
- English interface.
- Seamless window, PC check tab, processes grouped by the program that opened them, quick view in the notification area.
- Notifications for new items that run by themselves, a 7-day slowdown record, game mode, turning off several items at once, SSD end-of-life prediction.
- Scan and clean tab.

## v0.6.0: Much lighter

- Everything rewritten in Rust and Win32, without Go and WebView2.
- No local server and no network connections.
- Every feature, text and saved file of the old version is kept.

**Done when:** the readings match the old version on the same computer, and it uses less RAM than Task Manager.

## v1.0.0: Stable

- Digitally signed `.exe`.
- Performance targets met, tested on real Windows 10 and Windows 11 machines.
- Published on winget.
- Screen readers can read the window contents.
