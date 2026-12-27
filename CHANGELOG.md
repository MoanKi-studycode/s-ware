<kbd>**English**</kbd> <kbd>[Tiếng Việt](CHANGELOG-vi.md)</kbd>

# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and version numbers follow [Semantic Versioning](https://semver.org/).

## 0.6.1

### Fixed

- S-ware and its installer did not open on computers without the Microsoft Visual C++ runtime, and Windows said `VCRUNTIME140.dll` was missing. The runtime is now part of the `.exe`, so nothing else has to be installed.
- When installing with winget, winget asks for administrator rights before it runs the installer, so the installer no longer has to ask by itself.

### Not tested yet

- S-ware has still not been tested on Windows 10. If you use Windows 10 and something goes wrong, please [report it](https://github.com/MoanKi-studycode/s-ware/issues/new/choose).

## 0.6.0

### Not tested yet

- S-ware has been tested on Windows 11 but **not on Windows 10**. If you use Windows 10 and something goes wrong, please [report it](https://github.com/MoanKi-studycode/s-ware/issues/new/choose).

### Changed since the test versions up to v0.5.0-rc.1

- Everything is rewritten in Rust and Win32, with no embedded browser. An open window takes about 26 MB of RAM instead of 97 MB, and the `.exe` is under 2 MB. Settings, the trust list and the undo history of the old version keep working.
- S-ware no longer makes any network connection. WebView2 used to send its own diagnostic data to Microsoft.
- The `--in-url` option is gone, because there is no web page left to open in another browser.
- Screen readers cannot read the contents of the new window yet.

### Added

- Silent install and uninstall with `--silent`, so that winget can be used. Windows still asks for administrator rights.
- The Disk space tab shows which folders and files take the most room on each drive, and what can usually be reduced, with a safe way to do it.
- The Services tab says what each service does in one plain sentence, with a picture for its kind of work.
- Store apps in the Startup apps tab have an icon, a publisher, and show whether they are running.
- The Safety tab lists what was checked. The Scan and clean tab says where it will look and remembers the last scan.
- The Disk column shows what share of its time the drive works for each program. The PC check tab and the record of slowdowns use the same number to name programs.
- An SSD with 40% or less of its life left, or expected to reach its end within a year, says "Keep an eye on it".
- Delete a startup entry in the registry when its program is no longer on the computer, with undo.
- A "Check as administrator" button that also checks Defender exclusions and hidden tasks.
- Show sent and received speed separately for each program, turned on in the details panel. Windows asks for administrator rights at that moment. While this is on, S-ware can also recognize more programs that sell your connection: they send out about as much as they take in.
- Interface laid out like Task Manager with twelve tabs: PC check, Scan and clean, Disk space, Processes, Performance, Startup apps, Scheduled tasks, Details, Services, Safety, Hardware, Changes.
- PC check tab: which programs are slowing the computer, based on averages over a few minutes, which services and startup items can be turned off and what you lose, and the results of looking for signs of malware. A WSL virtual machine is named after the app that uses it.
- A notification next to the clock when a program adds itself to startup, services or scheduled tasks. You can turn the item off right in the PC check tab.
- A 7-day record of slowdowns: CPU, RAM or disk, when, and which programs caused them.
- Game mode: suspends the background programs you pick and lets them run again with one button. It can also be switched from the notification area. Quitting S-ware lets everything run again too.
- Turn off several items at once in the PC check tab, with one confirmation and one undo for the whole batch.
- Scan and clean tab: finds strange files in temporary folders, Downloads, the desktop, AppData and shared folders, and moves them to the Recycle Bin if you want. Cleans old temporary files, old crash reports, caches and the Recycle Bin, always keeping files that are recent or in use.
- Predicts when an SSD reaches its end of life, based on daily writes.
- Turn off the WSL virtual machine to get its RAM back, without administrator rights. S-ware shows which Linux distributions run in it and which apps use it. If Linux is off but Windows still holds the RAM, S-ware says so and tries restarting the WSL service.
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
- Interface in Vietnamese (default) and English, with light and dark themes. The language and theme buttons show the current choice. Your choices are kept after S-ware closes.
- Icon in the notification area that can show the CPU, RAM or GPU percentage. Click it for a quick view; you choose which numbers it shows.
- Seamless window with no separate title bar. The top always shows CPU, RAM, disk and network use.
- Remaining life of SSDs, as a percentage.
- Installer with its own window. It lets you choose the folder, locks that folder so other programs cannot change S-ware, and adds a Start menu shortcut and an uninstaller. A version that runs without installing is also available.
- Packaging command `bash scripts/package.sh`: creates `S-ware.exe` with its icon and version information, plus `SHA256SUMS.txt`.
- Simulated machine: `--demo`, plus `--sach` to leave out the unusual programs.
- Design, roadmap and release process documents, in Vietnamese and English.
