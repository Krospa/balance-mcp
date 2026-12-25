# Code signing policy

**Status:** releases are not signed yet. The project is preparing an application for free code signing by [SignPath.io](https://about.signpath.io), with a certificate from the [SignPath Foundation](https://signpath.org). This page describes how signing will work once it is accepted.

- Only the Windows programs of this project are signed: `balance-mcp.exe` and `balance-mcp-gui.exe`.
- They are built from a version tag of this repository by the public [release workflow](../.github/workflows/release.yml), never on a personal computer.
- Every signing request needs a person's approval.

## Roles

| Role | Who |
|---|---|
| Committers and reviewers | [Krospa](https://github.com/Krospa) |
| Approvers | [Krospa](https://github.com/Krospa) |

Changes from anyone else are reviewed in a pull request before they are merged.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

The programs work on files on your computer and have no telemetry or update check. If you connect balance-mcp to an AI agent, the agent receives the models and results it asks for, and its own privacy policy applies to them.
