<kbd>**English**</kbd> <kbd>[Tiếng Việt](SECURITY-vi.md)</kbd>

# Security

## Reporting a vulnerability

**Please don't open a public issue for a vulnerability.** Send it through [GitHub private reporting](https://github.com/MoanKi-studycode/s-ware/security/advisories/new). Only the project maintainer can read it.

A report should include:

- The S-ware version and the Windows version.
- Steps to reproduce.
- What an attacker can do, and what access they need first.

The project is small, so no response time is promised yet. Vulnerabilities take priority over new features. When a fix is released, you will be credited if you wish.

## Supported versions

Nothing has been released yet. Later, only the latest version will receive security fixes.

## What counts as a vulnerability

These count:

- Another program makes S-ware change the computer without the user confirming it.
- S-ware can be used to gain higher privileges.
- A process name, command line or file content crashes S-ware, runs foreign code or makes it show something false.
- S-ware accepts an impostor program as coming from Microsoft.
- S-ware sends data out without the user clicking.

These don't count as vulnerabilities; please [open an issue](https://github.com/MoanKi-studycode/s-ware/issues/new/choose):

- A safe program is flagged by mistake.
- Malware is not detected, unless it gets around a verification layer. Please don't attach malware files; send only the SHA-256 hash.

## What S-ware can protect against

S-ware runs at user level and has no kernel driver. Malware that already has administrator rights or runs in the kernel can hide from it. See also [limits](docs/DESIGN.md#limits).
