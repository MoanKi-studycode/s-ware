<kbd>**English**</kbd> <kbd>[Tiếng Việt](DESIGN-vi.md)</kbd>

# Design

This document records decisions and the reasons behind them. Coding rules are in [CLAUDE.md](../CLAUDE.md) (Vietnamese), and scoring is in the [README](../README.md#scoring).

## Why Rust and Win32

Versions up to v0.5.0 were written in Go, with a web page inside WebView2 as the interface. From v0.6.0 the whole program is rewritten in Rust and draws its own interface.

| | Go and WebView2 | Rust and Win32 |
|---|---|---|
| RAM with the window open | About 97 MB, mostly WebView2 | About 26 MB |
| Network | WebView2 sends its own diagnostic data to Microsoft and cannot be told not to | No connections at all |
| Attack surface | A local server and a web page | No network port, no JavaScript |
| The `.exe` | About 9 MB, and needs WebView2 on the machine | Under 2 MB, needs nothing else |
| Dependencies | Standard library only | Standard library only |
| Screen readers | Work because it is a web page | Not yet, S-ware has to provide this itself |

The main reason is RAM: with its window open, the old version used more than Task Manager, and there was nothing left to save as long as WebView2 stayed. In return, S-ware has to do everything a browser did for it: text, tables, scrolling, keyboard.

Win32 functions are declared by hand instead of using the `windows` library, because a security tool with fewer dependencies is easier to audit. JSON, XML and Base64 are written by hand too, with only what is needed.

## Performance targets

| Metric | In the background | With the interface open |
|---|---|---|
| CPU target, average across the whole machine | below 0.5% | below 1% |
| Measured | 0.006% | 0.07% |
| Private RAM target | below 20 MB | below 40 MB |
| Measured | 13 MB | 26 MB, about 31 MB right after visiting every tab |
| Sampling interval | 5 seconds | 2 seconds |

Measured on 26 December 2026 on one Windows 11 machine (build 26300, 12 CPU threads, about 260 processes) with the v0.6.0 code, over 15 to 20 seconds in each case, after the first round of signature checks was done. That round costs about 4 seconds of CPU on one thread, spread over less than a minute, because it covers services, tasks and startup items too. Every version must be measured again.

RAM here means the part that is actually in memory (Private Working Set), the same number Task Manager shows. On the same computer Task Manager uses about 80 MB.

How to stay within the targets:

- Check each file's signature once and remember the result by path, size and modified time.
- Reuse memory between samples instead of allocating again.
- Draw with the CPU instead of the graphics card, because loading the driver alone costs tens of MB. Each repaint takes about 6 ms and only happens when there is new data or you do something.
- Tables draw only the rows in view.
- Closing the window drops everything needed for drawing. Every 30 to 75 seconds S-ware returns memory it has finished with to Windows.
- Run memory inspection and signature checks in the background, with a limit on concurrent work.
- While nobody has the interface open, check signatures in Windows background mode so other apps always get the CPU and disk first. The service list is read less often too, and nothing is computed for the interface.

## Installation

Users choose where to install, and Program Files is the default. Wherever it goes, S-ware sits in its own folder named `S-ware`. Only Windows and administrators can write to that folder, so the installer asks for administrator rights once. Without this lock, malware running with normal rights could replace `S-ware.exe` and wait for the user to grant administrator rights to the fake one. The version that runs without installing does not have this protection.

One weakness remains outside Program Files: the folder around `S-ware` can usually be changed by any program, so it could be renamed and replaced with a fake one. The installer says so when the user chooses another place. It refuses network drives, USB drives, drives without permissions, and folders that contain other files, because Windows also loads DLLs placed next to a program.

The installer is the same program as `S-ware.exe`; the only difference is that opening it installs it. No extra packaging tool is needed.

Uninstalling keeps `%LOCALAPPDATA%\S-ware`, because the history there records what was changed on the computer. A running `.exe` cannot delete itself, so a temporary copy in the Windows Temp folder does it. Windows deletes that copy at the next restart.

## Window and notification area

S-ware draws the whole window with Direct2D and DirectWrite, two libraries that come with Windows. There is no separate title bar, but moving, resizing, shadows and the Windows 11 snap layouts are still handled by Windows itself.

The search box is a standard Windows text box, so Vietnamese input tools work as in any other app.

The quick view in the notification area is drawn with GDI and does not load Direct2D, so it appears at once and uses no extra RAM in the background. The graphics card temperature is only read while the quick view is open, because reading it all the time could wake the separate graphics card of a laptop.

S-ware opens no network port and makes no outside connection. It accepts only two messages from other programs of the same account: show the window, and quit. The installer needs them to replace a running copy.

Text that comes from other programs, such as process names and command lines, is always cleaned before it is drawn. Characters that reverse the text direction are replaced with the `�` symbol, so a file name cannot fake its extension.

## Process groups and the PC check

Each group starts at the program that the user or Windows opened and holds every process it started. Groups are remembered from the first time they are seen, because many launchers open an app and exit at once. A group is named after the app with a window, but only when that app has the same signer as the first program, so an unknown file cannot borrow the name of another app.

The PC check is a set of rules that run on the computer, not a language model:

- **Slowing your PC** looks at the 5-minute average of the whole group: CPU from 5% of the machine, GPU from 30%, RAM from 8%, disk from 10 MB/s, network from about 5 Mbps. It gives no result before 20 seconds of readings.
- **Can be turned off** only covers installed software and a short list of Windows services that home computers rarely need. It never suggests core parts, security software, suspicious items, or services of an app that is open.
- **The WSL virtual machine** is opened by a Windows service, so its parent process doesn't tell who is using it. S-ware names the groups that hold a `wsl.exe` signed by Microsoft. The memory of the machine (`vmmemWSL`) has no file whose signature could be checked, so it is only accepted when the real `vmwp.exe` of Windows started it. When no user is found, S-ware says so and does not guess. Once `vmwp.exe` has exited, S-ware shows it as unknown and explains how to stop the virtual machine.

## PC care

### New items that run by themselves

S-ware asks Windows to report changes to the registry keys, Startup folders, service list and task tree, so it does not have to read them over and over. If a key does not exist yet, such as the `Run` key of a new Windows account, S-ware watches its parent until the key appears. The known items are kept in `tu-chay.json`, so something added while S-ware was closed is still reported the next time it opens. The very first run only remembers and reports nothing.

Not reported: parts of Windows and security software, items the user just turned on with S-ware, and new versions of a known program with the same signer.

### Slowdown record

A slowdown is recorded when CPU, RAM or a disk is nearly full for more than 30 seconds. The three programs named are averages over the whole slowdown, not its peak. The file `may-nang.json` is written only when a slowdown starts and ends, not with every sample.

### Game mode

The list holds only programs that belong to the user, have no window, and can be suspended without administrator rights. Keyboard input tools, mouse and keyboard software, game launchers, anti-cheat and WebView2 are left out: suspending them delays key presses, crashes games or freezes the windows of other apps. The list of suspended programs is saved to disk first, so if S-ware is killed, it lets them run again the next time it opens.

Suspending frees CPU, disk and network but does not return RAM. The interface says so.

### Scanning for strange files

The scan covers folders that programs can write to without administrator rights. S-ware looks at program files, files with two extensions, and programs that have a picture or document extension. Scores come from the same rules as the other tabs, so an unsigned installer you just downloaded is not suspicious by itself. A `.tmp` file is not treated as a disguise, because many genuine installers run from one.

S-ware does not open files that exist only in OneDrive, because that would make the computer download them. A chosen file goes to the Recycle Bin, is never deleted outright, and only moves if it has not changed since the scan.

### Cleaning up junk files

There are five kinds. The first three are selected for you. The last two come at a cost, so you select them yourself:

| Kind | Where | Condition |
|---|---|---|
| Old temporary files | The account's `Temp` folder | Older than 7 days |
| Old crash reports | `CrashDumps`, stored and queued WER reports | Older than 7 days |
| Graphics cache | DirectX, NVIDIA, AMD, Intel | Older than 30 days |
| Browser cache | Chrome, Edge, Brave, Coc Coc, Firefox | The browser is closed |
| Recycle Bin | All drives | Unchanged since the scan |

A wrong deletion cannot be undone, so this part prefers to miss things:

- Only a few fixed folders are cleaned, with paths taken from Windows. The interface can only choose the name of a kind, never a path.
- Each item in the temporary folder is removed whole or kept whole. It is removed only when everything inside is older than 7 days, by both creation and modified date, and no file in it is open. It is also kept when it holds a read-only file or a program is working inside that folder.
- Links are not followed. A folder that contains a link pointing elsewhere is left alone. If the place to clean, or a folder above it, has been redirected, the whole place is skipped.
- The Recycle Bin is emptied only while it still has the number of files and the size you saw. If anything was added after the scan, you have to scan again.
- Browsers lose only their cache, and only while they are closed.
- The registry and Prefetch are not cleaned, because that does not make a PC faster and can break things.

### What fills the drive

S-ware only reads folder listings with the user's own rights. It opens no files and has no delete button: only you know what you still need, and safe cleaning already lives in the Scan and clean tab.

- **Sizes are what is really on the drive.** Compressed files and files that only exist on OneDrive count for the room they take. A file with several names counts once; otherwise the Windows folder would look many GB larger than it is. Outside the Windows folder, only files of 1 MB or more are checked for a second name.
- **Links are not followed**, and folders that only exist online are not listed, because that makes the sync program contact its server. Network drives are not measured.
- **Low memory use.** Only folders and files of 10 MB or more are kept; anything smaller is merged into one number. Measured on 2026-12-27 on a C: drive with 825,000 files, S-ware rose to 73 MB while measuring and returned to about 35 MB. The first run took 28 seconds, later ones about 5 seconds because Windows remembers the listing.
- **The part that is not visible** is the difference between what Windows reports as used and what was measured. It covers restore points, file system data and folders that need administrator rights. It is always shown so the total matches the drive.
- **Explanations go by name and location**, and are not a reason to delete anything. System folders are only recognized on the drive that holds Windows, and a `target` folder only counts as build output when it contains `debug` or `release`.

### SSD life

Once a day S-ware records the amount written and the wear percentage that the drive reports. After 7 days it averages the writes over up to 30 recent days and works out when the drive reaches its end of life. Before that it only gives the remaining hours of use, judging by the whole life of the drive. This is an estimate, not the day the drive fails: it may last much longer or fail earlier.

### Turning off the WSL virtual machine

The `vmmemWSL` process belongs to Windows and cannot be stopped directly, not even with administrator rights. The right way is `wsl --shutdown`, which needs no special rights. S-ware names the Linux distributions that will be stopped before it runs the command.

Sometimes every distribution is off and `vmwp.exe` has exited, yet Windows still holds the RAM of the virtual machine. S-ware waits 15 seconds to see whether the RAM comes back. If not, it asks once more and restarts the WSL service with administrator rights. If that does not help either, it says that the computer must be restarted and does not claim success.

## Managing apps and services

### Groups

Every item belongs to exactly one group. Check from top to bottom and stop at the first match.

| Group | Condition | Allowed actions |
|---|---|---|
| Unknown origin | Unsigned, broken signature, can't be checked, or an inline command for PowerShell, `cmd`, `mshta`... | Stop, disable startup. Not called bad |
| Windows core | Real Microsoft signature and on the essential list | View only |
| Security and drivers | Antivirus registered with Windows, driver services | Disable, after a strong warning |
| Remote control | Valid signature and on the list: AnyDesk, TeamViewer, ScreenConnect, Quick Assist... | Stop, disable. Always highlighted while running |
| Windows, optional | Real Microsoft signature, not essential | Stop, disable, with consequences explained |
| Background, rarely needed | Valid signature; updaters, launchers | Stop, disable. Suggested for disabling |
| Your apps | Valid signature, everything else | Stop, disable |

Remote control software has its own group because scammers often use these same legitimate tools. Their signatures are always valid, so the right question is "did you install this yourself?". This group is checked before "Windows, optional" because Quick Assist, which ships with Windows, is often abused too.

A task can run several commands. S-ware checks each one and sorts the task by its most notable command. Checking only the first would miss malware that adds a command to a Windows task.

### Programs that run other things

`rundll32.exe`, `powershell.exe`, `cmd.exe` and similar programs always carry a Microsoft signature but run whatever they are given. S-ware finds the file being run and checks the signature of that file. If it can't point to exactly one file, the item belongs to "Unknown origin".

### Store apps

Many Store apps don't sign each `.exe`. The signature is in `AppxSignature.p7x`, which signs the hash of `AppxBlockMap.xml`, and that file lists the hash of every 64 KB block of every file in the package. S-ware checks all three steps, so a file replaced inside the package folder won't match.

The startup entry of a Store app only names the package. S-ware reads `AppxManifest.xml` to learn which file will run, then checks that file like any other. A manifest that points outside the package folder is ignored. The package folder changes with every version, so alerts about new entries go by the package name to avoid a false alarm after each update.

### Actions

| Item | How it is enabled and disabled |
|---|---|
| Startup item | Change its state in `StartupApproved`, as Task Manager does. The item is not deleted |
| Service | Ask the Windows service manager to stop, start or change the startup type |
| Scheduled task | Enable or disable the task. It is not deleted |
| Process | Stop or suspend, after confirming that the PID still belongs to the same process |

General rules:

- Every action needs confirmation.
- The switch on each row only moves after the state has been read back from Windows, not at the click. Items that can't be changed have a dotted outline and give the reason.
- Before stopping a service, list the other services that depend on it.
- Save the previous state before each change, so every item can be undone.
- Ask for administrator rights only for actions that need them. The app as a whole does not run as administrator. S-ware starts itself again with just the steps to perform, and that copy exits when they are done. The one that [splits sent and received](#traffic-per-app) runs until the person turns it off.
- If the current state differs from what it was when you agreed, stop, so that another program's change is not overwritten.
- The undo log is stored in the user's folder, so other programs can edit it. That is why the confirmation names the exact item to be changed, and undo can't turn off core parts of Windows either.
- A startup entry can only be deleted when its program is certainly gone: the path is complete, it is on a drive fixed in the computer, and no other program runs it. Shortcuts in the Startup folder can't be deleted yet, because that means deleting a file.
- An entry deleted from the part shared by the whole computer is copied to `HKLM\SOFTWARE\S-ware`, where only administrators can write. Undo has to match that copy. If S-ware only trusted its log, another program could edit the log and use the undo button to add a startup entry for every account.
- The copy with administrator rights checks for core parts again before doing anything. A program that borrows S-ware to ask for those rights can't turn them off either.
- Services protected by Windows will refuse changes. S-ware explains why and does not try to work around it.

### Services inside `svchost.exe`

Many services share `svchost.exe`, which is always a Microsoft file. S-ware must read `ServiceDll` from the registry and check the signature of that DLL. Otherwise a malicious service would look like part of Windows.

A service writes its own name and description, so anyone can pick a name that looks like Windows. S-ware only uses its own explanation and picture when the file's signature has been checked against Microsoft's root certificate. Other services are shown in their own words, and "Describes itself as" is added when the signature is not valid.

## Detecting malware

| Technique | How it is recognized | Likely false alarms |
|---|---|---|
| Hidden services and tasks | Compare the registry with the list Windows returns | A service was just removed and is waiting for a restart |
| Paste-this-command scams (ClickFix) | The Run box opens PowerShell or `mshta` with a network address | A technical user running an install command |
| Registry persistence | IFEO Debugger, Winlogon, AppInit_DLLs, per-user COM | Process Explorer replacing Task Manager, debugging tools |
| Weakening protection | Defender exclusions, hosts file | A developer excluding a source code folder |
| Evasive coin mining | CPU or GPU drops exactly when Task Manager opens, repeatedly | A game reducing its load when it loses focus |
| Fake DLL next to a real app | A signed program loads an unsigned DLL from a user folder | A small app that does not sign its own DLLs |
| Vulnerable driver | Compare hash, original name, version and certificate with Microsoft's block list | Older fan control and overclocking tools |
| Replaced process code | The start of the program in memory differs from the file on disk | An app that just updated itself, copy protection that erases the header |
| Bandwidth reselling (proxyware) | File name of known software, steady traffic from an unsigned program with no window, or sending about as much as it receives while the user splits the two directions | Sync and file sharing apps, VPNs |

A few details learned on a real machine:

- Windows also hides some of its own services from standard accounts, for example `ZTHELPER`. So a hidden service is reported only when its file is not from Microsoft.
- A registry key left behind by an uninstalled program is not a hidden service. Windows answers "no such service" instead of "access denied".
- Only administrators can read Defender exclusions and part of the task list. The Safety tab says these were not checked instead of treating them as clean, and has a button to check them. A second copy of S-ware then runs with administrator rights, only reads the registry, answers through an [unnamed memory section](#traffic-per-app) and exits. The result stays in RAM: Windows hides the exclusions so that malware can't tell where to hide, so S-ware does not write them to a file.
- Games slow down when they lose focus, so a program that has a window is not considered to be avoiding Task Manager.

### Vulnerable drivers

Microsoft's block list is already on the machine in `System32\CodeIntegrity\driversipolicy.p7b` and is kept current by Windows Update, so S-ware downloads nothing. Rules with conditions S-ware cannot check are skipped: missing one is better than a false alarm. If the file cannot be read, the Safety tab says so.

### Reading the memory of other processes

- The protection level is asked first, with the lowest access right. Processes protected by Windows, `lsass.exe` and the Windows core are never opened for reading.
- Only the address and the first 4 KB of the main program are read, never the application's data.
- The list of DLLs comes from the kernel's memory map, not from the list inside the process, because malware can edit that list.
- If the file changed after the program started, no conclusion is drawn, because that is usually an update.

### Traffic per app

Windows already counts the bytes each process moves over the network, to estimate battery use. It is the only way that needs no administrator rights, but it is one total and does not split sent from received. Measured on a real machine for 20 seconds, the processes added up to the network card's total within 1%. Processes of other accounts stay blank, because Windows does not allow reading them.

People can split sent from received in the details panel. That means listening to the kernel's network events (ETW), which Windows allows only for administrators:

- Administrator rights are requested at the moment the person turns this on, never when S-ware starts, and the choice is not remembered for next time.
- A second copy of S-ware runs with administrator rights and only adds up bytes. It does not read packet contents, and it exits when the person turns this off or when the main S-ware closes.
- The counts travel through an unnamed memory section created by the side with normal rights. The administrator side only duplicates that one handle, so nobody can use it to write somewhere they could not already write. It also refuses if the caller is not the same `S-ware.exe` file.
- Traffic that loops back inside the computer is not counted.

Software that sells a connection sends out nearly as much as it takes in. Downloads, uploads and syncing lean heavily one way. When the smaller direction is at least 70% of the larger one for over 10 minutes and the program has no window, S-ware records a sign. A VPN can look the same, so this sign alone is not enough to be suspicious.

### Drive use per app

The bytes that Windows counts as read and written by each process include pipes, devices and data served from the cache. On a real machine, a screen recorder showed 950 MB/s while the drive was only 3.4% busy. Windows shows the bytes that really reach a drive only to administrators.

So the Disk column shows the share of time the drive works for each program, worked out from numbers Windows keeps to estimate battery use. Microsoft does not document these numbers, so S-ware only treats them as an estimate:

- Measured on two NVMe drives with blocks from 4 KB to 1 MB, they grow by 1.2 to 2 units for each microsecond the drive works. S-ware assumes 2, so that it reports too little rather than too much. Compared with bytes they vary by a factor of 35, so they are not turned into MB/s. Hard disks have not been measured.
- The value for one process is never higher than the real activity of the busiest drive.
- Processes of other accounts show "–", because Windows does not allow reading them. The record of slowdowns still names them, using what is left of the drive's activity after subtracting the programs that can be read.

### Hardware

Read only, using what a standard account may see. Missing data is shown as unknown, never as good.

| Part | Source | Warns when |
|---|---|---|
| NVMe drives | Health log kept by the drive | The drive reports failure, runs out of spare area, has data errors, has used 90% of its life, or reaches 75 °C. From 60% used, or an expected end within a year, it says "Keep an eye on it" |
| SATA and USB drives | Windows' own assessment. Detailed data needs administrator rights | Windows reports a problem; hard disks from 60 °C |
| Battery | Battery driver | Capacity is below 70% of when it was new; below 40% counts as failing |
| RAM | Table written by the motherboard maker and the Windows error log | Windows logged a memory error in the last 30 days |
| Graphics card | Display driver | From 95 °C, or 3 or more hangs in 30 days |

Most RAM does not report its own errors, so "good" only means that Windows has not logged any.

### Testing

Every rule needs tests for both the "How it is recognized" and the "Likely false alarms" columns.

`src/guard.rs` watches the safety boundaries on every `cargo test`: only a few files may delete, start programs, write to the registry or stop processes, nothing may use the network, and the interface never does those things directly. Contributors find out on their own machine, before anyone reviews the change.

## Limits

- Screen readers cannot read the window contents yet, because S-ware draws them itself and does not provide UI Automation information. The confirmation dialogs and the search box belong to Windows and can be read.
- S-ware has no kernel driver, so it can't know for certain which process is reading a given file, such as a browser's password store. These cases are only reported as possible.
- Malware running in the kernel can hide from any user-level tool, including S-ware.
- Without administrator rights, some processes and services show only part of their information.
