# Security Policy

Security, privacy, and strict respect for third-party Terms of Service are foundational to `gemini-dock`.

## Security & Privacy Architecture

1. **Official API & CLI Only, Transparent Local Credential Handling**
   - `gemini-dock` never extracts unofficial OAuth tokens, never reverse-engineers private APIs, and never hooks into editors or browsers.
   - Google OAuth sign-in happens exclusively inside Google's official [`@google/gemini-cli`](https://github.com/google-gemini/gemini-cli) (or `agy`), launched directly by the user — `gemini-dock` never handles or sees your Google account password or OAuth session.
   - If you enter an official `GEMINI_API_KEY` (or a local OpenAI-compatible server API key) in **Settings → Account & Backends**, it is saved strictly locally in your user-only `settings.conf` (mode `0600` on Unix) and used solely to call Google's official Gemini API endpoint (`generativelanguage.googleapis.com`), passed via environment variable (`GEMINI_API_KEY`) to the official Gemini CLI, or sent to your configured local endpoint — never sent anywhere else.
2. **Pre-Send Secret Guard**
   - Before dispatching a prompt or headless `gemini-dock ask` query, outgoing prompt text, inline attachments (`@clipboard`, `@error_snap`), and attached text files are scanned locally for common API key and secret token patterns. Clicking **Mask & Send** redacts detected secrets across both prompt text and flagged text file attachments before anything leaves the machine.
3. **OS-Level Process Sandboxing & No Hidden Focus Stealing**
   - Subprocesses spawned by `gemini-dock` run with OS process-group/job cleanup (so child processes terminate cleanly on cancel or exit) and without flashing terminal windows.
4. **100% Local & Zero Telemetry**
   - `gemini-dock` contains zero analytics, crash-reporting beacons, or hidden network requests. Chat history, FTS5 search indexes, and settings remain strictly on your local machine.
5. **Verifiable Release Artifacts (Fail-Closed Installers)**
   - Official GitHub Releases include `SHA256SUMS.txt` generated directly in GitHub Actions. Both `scripts/install.ps1` and `scripts/install.sh` resolve `/releases/latest` once to avoid version skew and verify checksums before installing (including `gemini-dock.png` on Linux) — failing closed if `SHA256SUMS.txt` is missing, unmatched, or mismatched (unless `GEMINI_DOCK_ALLOW_UNVERIFIED=1` is explicitly set for missing checksum metadata).

## Supported Versions

| Version | Supported |
| :--- | :---: |
| Latest release (`0.1.x`) | :white_check_mark: |

## Reporting a Vulnerability

If you discover a security vulnerability (such as a Secret Guard bypass, command-injection risk, or unsafe path handling):

1. **Please do not open a public GitHub issue** with exploit details.
2. Report it privately using **GitHub Security Advisories** (`Security` → `Advisories` → `Report a vulnerability` on this repository).
3. Include:
   - Affected version and operating system
   - Clear reproduction steps or proof-of-concept
   - Potential impact and any suggested remediation

We aim to acknowledge reports within **72 hours** and coordinate a fix and disclosure timeline with you.
