<kbd>**English**</kbd> <kbd>[Tiếng Việt](README-vi.md)</kbd>

# S-ware

S-ware is a Windows app that shows you what is running on your PC, whether each program really comes from the company it claims, and lets you turn off what you don't need. It also warns about unusual behavior such as coin mining, hidden services, or something quietly disabling Windows protection.

S-ware is written in Rust and calls Win32 directly, with no embedded browser and no external libraries. The whole program is one `.exe` under 2 MB, and it uses about 26 MB of RAM with the window open. Task Manager uses about 80 MB on the same computer.

> [!IMPORTANT]
> v0.6.0 is the first public version. S-ware has been tested on Windows 11 but not on Windows 10. Progress is tracked in the [roadmap](docs/ROADMAP.md).

## Download

Get it from the [releases page](https://github.com/MoanKi-studycode/s-ware/releases/latest):

- `S-ware-Setup.exe` installs S-ware into a folder you choose, and can be removed in Windows Settings.
- `S-ware.exe` runs right away without installing.

These files are not digitally signed yet, so Windows SmartScreen may show a warning when you open them. The release notes explain how to check that your download was built from this repository.

## What works today

The layout follows Task Manager and shows real numbers from the running machine. The interface is in Vietnamese by default. Select the button with the globe icon at the bottom left to switch to English.

| Tab | Shows |
|---|---|
| PC check | Programs slowing the computer, what can be turned off and what you lose, signs of malware, items that just added themselves to startup, slowdowns over the last 7 days, and game mode |
| Scan and clean | Strange files in the places malware likes to hide, and junk files that can be removed. S-ware only lists them; nothing is removed until you choose. The result of the last scan is remembered |
| Disk space | How much room each drive has left, which folders and files take the most, and things that can usually be reduced, with a safe way to do it. This tab is only for viewing and deletes nothing |
| Processes | Apps, background processes and Windows processes, grouped by the program that opened them or by start time, with the publisher taken from the digital signature, CPU, GPU, RAM, how much of the drive's time each program takes, and network speed |
| Performance | 60-second charts for CPU, each CPU thread, RAM, each disk and each network card |
| Startup apps | Items in the registry, the Startup folders, app packages and WMI event consumers, with an on/off switch and whether the app is running now. Entries whose program is gone can be deleted |
| Scheduled tasks | Every task, including hidden ones: when it runs, with what rights, and the real file it runs |
| Details | PID, account, CPU time, threads, handles, architecture, administrator rights |
| Services | What each service does, state, startup type, group and the real file inside `svchost.exe` |
| Safety | Unusual signs found on the machine, with reasons, and what could not be checked. One button also checks the parts that need administrator rights |
| Hardware | Health and remaining life of drives, the date an SSD may reach its end of life, battery, RAM and graphics cards, and the hardware errors Windows logged in the last 30 days |
| Changes | What you have turned on, turned off or changed, with an undo button for each change |

Every item belongs to one of [seven groups](docs/DESIGN.md#groups), with an explanation of what happens if you turn it off. Remote control software that is running is always pointed out at the top of the window.

Click the icon in the notification area for a quick view of CPU, RAM, GPU, temperature, disk and network. Right-click it to choose which numbers the quick view shows, and to make the icon show the CPU, RAM or GPU percentage.

When a program adds itself to startup, services or scheduled tasks, S-ware tells you next to the clock. Turn this off in the PC check tab.

Select a row to see its command line, signature, version, network connections and the program that opened it. Every action goes through a Windows confirmation dialog.

Turning startup items on and off uses the same mechanism as Task Manager, so nothing is deleted. Core parts of Windows are view only. S-ware saves the previous state to `%LOCALAPPDATA%\S-ware\thay-doi.json` before each change, so it can still be undone after a restart.

## What S-ware does

- **Show** every process, service, scheduled task and startup item in one place, in easy-to-read groups.
- **Verify** where each program comes from using digital signatures, not its name or icon.
- **Warn** about unusual signs, with specific reasons you can check yourself.
- **Manage** services and startup items: stop, start, enable, disable, with undo.

S-ware does not replace antivirus software. Keep Microsoft Defender or your current product running.

## Principles

1. Flagging a system file by mistake is a serious bug. If something can't be checked, S-ware says "unknown" and does not call it bad.
2. S-ware never stops, deletes or changes anything on its own. You click every change.
3. S-ware sends nothing to the internet unless you click, and it opens no network port.
4. Light on the machine: heavy work runs in the background, and the sampling loop never waits for disk or network.

## Verification layers

An impostor has to get past every layer, not just one.

| Layer | What is checked |
|---|---|
| Digital signature | Is the file signed, and unchanged since signing? Includes signatures stored in Windows catalogs |
| Root certificate | Does the certificate chain lead to a real Microsoft root? The name "Microsoft" in a certificate counts for nothing |
| Location | Is a system file in the real system folder? The path comes from Windows, not from environment variables |
| Parent process and command line | What opened this program, and with which arguments? |
| Store package | Does a Store app's content match its package manifest? |
| Memory | Does the running code match the file on disk? |

## Scoring

Each sign adds points. The total decides the level shown:

| Total | Level |
|---|---|
| Below 35 | Normal |
| 35 to 69 | Suspicious |
| 70 and above | Dangerous |

The table below holds the values used in the code. They will be tuned as more results from real machines come in. A weak sign on its own always stays below 35. "Hard" marks evidence that does not disappear when you click "trust".

| Sign | Points | Hard |
|---|---:|:---:|
| Not signed, or signed with a certificate Windows does not trust | 10 | |
| Runs from a temporary or downloads folder | 15 | |
| Runs in place of another program, but is signed or could not be checked | 20 | |
| Unsigned program moving data steadily for over 10 minutes with no window | 20 | |
| Unsigned program using a lot of CPU or GPU for over 5 minutes with no window | 25 | |
| Unsigned program file sitting directly in a data folder such as `AppData\Roaming` | 25 | |
| Unsigned program file marked hidden inside a user folder | 25 | |
| Program with no window sending about as much as it receives for over 10 minutes, checked only while you split sent and received | 25 | |
| CPU or GPU use drops the moment Task Manager opens, twice in a row | 30 | |
| Per-user COM registration points to an unsigned file | 30 | |
| A signed app loads an unsigned DLL next to it, in a user folder | 30 | |
| Software that resells your internet connection (proxyware), recognized by file name | 40 | |
| Item that starts by itself downloads code or hides its command | 45 | |
| Defender turned off, an overly broad exclusion, or security sites blocked in the hosts file | 50 | |
| Unknown program attached to IFEO, Winlogon, AppInit_DLLs, or overriding Windows COM | 50 | |
| File name contains text-reversing characters, or two extensions such as `.pdf.exe` | 50 | |
| Driver on Microsoft's block list | 50 | Yes |
| The Run box ran a command that downloads code | 60 | |
| File is a program but has a picture or document extension | 60 | |
| Service or task exists in the registry but Windows does not list it | 60 | Yes |
| Broken signature: the file changed after signing, or the certificate was revoked | 70 | Yes |
| The running code does not match the file on disk | 70 | Yes |
| Uses a system file's name but is not from Microsoft | 80 | Yes |

## Running from source

You need Windows and stable [Rust](https://rustup.rs/), with the Visual Studio C++ build tools that rustup tells you to install. The packaging command runs in Git Bash.

```
cargo run --release
bash scripts/package.sh
```

The first command runs S-ware on your machine. The second creates `dist/S-ware-Setup.exe`, which installs S-ware, and `dist/S-ware.exe`, which runs without installing, plus a hash file. While running, S-ware sits in the system tray next to the clock.

Developers can run `cargo run -- --demo` to try the interface with made-up data, without touching the real machine.

## Documents

| Document | Contents |
|---|---|
| [Design](docs/DESIGN.md) | Why Rust, performance targets, how apps are grouped and managed |
| [Roadmap](docs/ROADMAP.md) | Planned versions and what goes into each |
| [Releasing](docs/RELEASING.md) | How a new version is published |
| [Contributing](CONTRIBUTING.md) | Branches, sending changes, writing new rules |
| [Security](SECURITY.md) | How to report a vulnerability |
| [Changelog](CHANGELOG.md) | Changes in each version |

## Known limits

S-ware draws everything in its window itself, so screen readers cannot read the contents yet. The keyboard works. See also [limits](docs/DESIGN.md#limits).

## License

[MIT](LICENSE)
