# S-ware

[Tiếng Việt](README.md) · **English**

S-ware is a Windows app that shows you what is running on your PC, whether each program really comes from the company it claims, and lets you turn off what you don't need. It also warns about unusual behavior such as coin mining, hidden services, or something quietly disabling Windows protection.

> [!IMPORTANT]
> The project is in the design stage. There is no code and nothing to download yet. This document describes what will be built; progress is tracked in the [roadmap](docs/ROADMAP.en.md).

## What S-ware will do

- **Show** every process, service, scheduled task and startup item in one place, in easy-to-read groups.
- **Verify** where each program comes from using digital signatures, not its name or icon.
- **Warn** about unusual signs, with specific reasons you can check yourself.
- **Manage** services and startup items: stop, start, enable, disable, with undo.

S-ware does not replace antivirus software. Keep Microsoft Defender or your current product running.

## Principles

1. Flagging a system file by mistake is a serious bug. If something can't be checked, S-ware says "unknown" and does not call it bad.
2. S-ware never stops, deletes or changes anything on its own. You click every change.
3. Nothing is sent to the internet unless you click.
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

The table below holds **planned starting values**, to be tuned on real machines. A weak sign on its own always stays below 35. "Hard" marks evidence that does not disappear when you click "trust".

| Sign | Points | Hard |
|---|---:|:---:|
| Not signed | 10 | |
| Runs from a temporary or downloads folder | 15 | |
| Unsigned program with sustained high CPU use | 25 | |
| CPU or GPU use drops the moment Task Manager opens | 30 | |
| Signed program loads an unsigned DLL from a user folder | 30 | |
| Per-user COM registration points to an unsigned DLL | 30 | |
| Adds a Defender exclusion, or blocks antivirus sites in the hosts file | 50 | |
| A debugger is attached to a program (IFEO), or Winlogon keys were changed | 50 | |
| Driver is on Microsoft's block list | 50 | Yes |
| Run box opens PowerShell or `mshta` to download code | 60 | |
| Service or task exists in the registry but Windows does not list it | 60 | Yes |
| Broken signature: the file changed after signing | 70 | Yes |
| Uses a system file's name but is not from Microsoft | 80 | Yes |

## Documents

| Document | Contents |
|---|---|
| [Design](docs/DESIGN.en.md) | Why Go, performance targets, how apps are grouped and managed |
| [Roadmap](docs/ROADMAP.en.md) | Planned versions and what goes into each |
| [Releasing](docs/RELEASING.en.md) | How a new version is published |
| [Contributing](CONTRIBUTING.en.md) | Branches, sending changes, writing new rules |
| [Security](SECURITY.en.md) | How to report a vulnerability |
| [Changelog](CHANGELOG.en.md) | Changes in each version |

## License

[MIT](LICENSE)
