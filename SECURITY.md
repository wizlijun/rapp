# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability in rApp, please report it privately using [GitHub Private Vulnerability Reporting](https://github.com/wizlijun/rapp/security/advisories/new) rather than opening a public issue.

Please include:

- Affected platform(s) and rApp version
- Steps to reproduce or proof of concept
- Expected security boundary and actual behavior

We will acknowledge reports promptly and coordinate a fix before public disclosure.

## Security Model

rApp is a personal distributed console app for orchestrating and monitoring AI coding agents across the user's own machines. It does **not** provide a hosted remote-access or remote-support service:

- **Explicit pairing & authentication**: Remote access requires explicit setup and password authentication on the controlled device.
- **End-to-end encryption**: Direct and relay connections between devices are end-to-end encrypted.
- **Local visibility & auditability**: Remote connections are visible in the local UI/tray and recorded in the local access log; macOS/Windows show native recording/session indicators.
- **App Lock**: Supports password/biometric locking, idle auto-lock, and public-computer wipe-on-exit.
- **Windows privilege separation**: Users can choose **Current user only** (no administrator privileges) or **System service** (explicitly documented security trade-offs in `README.md`, with clean uninstallation).

## Code Signing

See our [Code signing policy](CODE_SIGNING.md).
