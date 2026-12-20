# Code signing policy

Windows releases are not code-signed yet. Free code signing by [SignPath.io](https://signpath.io/), with a certificate from [SignPath Foundation](https://signpath.org/), is planned and starts once SignPath Foundation approves the project. Until then, the installer is unsigned and Windows SmartScreen warns on first run.

## Team roles

All team members use multi-factor authentication (MFA) for GitHub and SignPath access.

- **Authors / Committers**: [@wizlijun](https://github.com/wizlijun)
- **Reviewers**: [@wizlijun](https://github.com/wizlijun) — all external pull requests and build/CI workflow changes are reviewed before merging.
- **Approvers**: [@wizlijun](https://github.com/wizlijun) — every release signing request requires explicit manual approval.

## Build and signing process

- Windows release artifacts are built automatically from this public repository via GitHub Actions (`.github/workflows/windows-release.yml`) using the repository's build scripts (`scripts/package-windows.ps1`, `scripts/stage-windows.ps1`, and `installer/windows/rapp.iss`). The SignPath signing step is already in that workflow and stays switched off until SignPath Foundation approves the project.
- Once signing is on, only rApp's own binaries compiled from this repository and the rApp Windows installer (`rapp-<version>-windows-x64-setup.exe`) will be signed with the project certificate.
- Upstream open-source runtimes and system libraries bundled inside the installer (including Microsoft ConPTY, ONNX Runtime, Flutter Windows engine, and Visual C++ runtime DLLs) are never re-signed by rApp.

## Privacy policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

rApp is a personal distributed console application for managing the user's own AI development machines and local agents. It does **not** operate a hosted remote-access service, has no user accounts, no telemetry, no advertising, and no crash-reporting SDKs. Full details are published in the [rApp Privacy Policy](https://rapphub.com/privacy.html). Specifically:

- **User-owned device-to-device console sessions**: All session traffic (terminal/app views, input, clipboard, and files) travels strictly between the user's own paired machines (directly on the LAN or via a self-hosted/user-configured relay), end-to-end encrypted, and requires explicit local pairing and password authentication. rApp does not provide third-party remote-support or hosted remote-access services.
- **Update checks**: When automatic updates are enabled (or when the user runs `rapp update`), rApp queries GitHub Releases (`github.com/wizlijun/rapp`) to check for and download newer versions. GitHub may log standard HTTP request metadata (such as IP addresses) under GitHub's privacy policy.
- **Optional user-initiated services**: Downloading offline speech models (from GitHub, Hugging Face, or ModelScope) or configuring a custom LLM endpoint occurs only when explicitly enabled or configured by the user.

## System changes and uninstallation

The Windows installer offers two explicit installation modes:

- **Current user only**: Installs under `%LOCALAPPDATA%\Programs\rapp\` with no administrator privileges and no system-wide configuration changes.
- **System service**: Installs under `%ProgramFiles%\rapp\`, registers the `rapp` Windows service (required for pre-login desktop access, lock-screen unlock, and UAC interaction), and enables the Windows Software SAS (`Ctrl+Alt+Del`) policy.

Both modes include a standard Windows uninstaller (available in Windows Settings / Apps) that cleanly removes installed files, stops and removes the service, and restores the Software SAS policy to its pre-install value.

## Security and abuse reporting

- To report a security vulnerability in rApp, see [SECURITY.md](SECURITY.md).
- To report a suspected violation of the SignPath Foundation Code of Conduct, contact `support@signpath.io`.
