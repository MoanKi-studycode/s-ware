<kbd>**English**</kbd> <kbd>[Tiếng Việt](CHANGELOG-vi.md)</kbd>

# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and version numbers follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- Interface laid out like Task Manager with ten tabs: PC check, Processes, Performance, Startup apps, Scheduled tasks, Details, Services, Safety, Hardware, Changes.
- PC check tab: which programs are slowing the computer, based on averages over a few minutes, which services and startup items can be turned off and what you lose, and the results of looking for signs of malware. A WSL virtual machine is named after the app that uses it.
- The Processes tab groups each program with everything it started and shows who opened it. Switch to "By start time" to see what started together.
- Name, icon, publisher and version of each program. The publisher comes from a checked digital signature.
- Charts of CPU, each CPU thread, RAM, disks and network over the last 60 seconds.
- Details panel: command line, signature, account, administrator rights, hosted services, network connections.
- View services, scheduled tasks, startup items and WMI event consumers.
- Turn startup items and tasks on and off without deleting them. Stop, start and change the startup type of services, naming the other services that stop with them.
- On/off switches on every row, with what is on and what is off in separate sections. Groups, startup types and states have coloured labels that always include text.
- Startup items show whether the app is running right now.
- Changes tab: undo each change back to the exact previous state, even after restarting the computer.
- Ask for administrator rights only for the one action Windows requires them for. The main window never runs as administrator.
- Seven groups for every item, with an explanation of what happens if you turn it off. Running remote control software is always pointed out.
- Finds the real file being run by `rundll32.exe`, `powershell.exe`, `cmd.exe` and similar programs.
- Checks files of Store apps against the signed block map of their package.
- Scores every unusual sign, with the reason and the evidence. You can trust an item, except for hard evidence.
- Safety tab: hidden services and tasks, commands you were tricked into pasting in the Run box, programs attached to IFEO, Winlogon, AppInit_DLLs and COM, and weakened protection. It says what could not be checked.
- Recognizes miners that use the CPU or GPU for a long time, including those that stop when Task Manager opens.
- Recognizes unsigned DLLs placed next to a signed app, processes whose code was replaced, and drivers on Microsoft's block list.
- Network speed of each process, open UDP ports, and a warning about software that resells your connection.
- GPU column for each process.
- Hardware tab: health of drives, battery, RAM and graphics cards, with the hardware errors Windows logged in the last 30 days.
- Stop, suspend and resume programs, with a Windows confirmation dialog. Core Windows parts are view only.
- Interface in Vietnamese (default) and English, with light and dark themes. Your choices are kept after S-ware closes. Served by a local server that listens only on `127.0.0.1`.
- Icon in the notification area that can show the CPU, RAM or GPU percentage. Click it for a quick view; you choose which numbers it shows.
- Seamless window with no separate title bar. The top always shows CPU, RAM, disk and network use.
- Remaining life of SSDs, as a percentage.
- Installer with its own window. It lets you choose the folder, locks that folder so other programs cannot change S-ware, and adds a Start menu shortcut and an uninstaller. A version that runs without installing is also available.
- Packaging command `go run ./scripts/dong-goi`: creates `S-ware.exe` with its icon and version information, plus `SHA256SUMS.txt`.
- Simulated machine: `--demo`, plus `--sach` to leave out the unusual programs.
- Design, roadmap and release process documents, in Vietnamese and English.
