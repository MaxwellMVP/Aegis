<div align="center">

<img src="frontend/brand.png" alt="Aegis" width="110" />

# Aegis

**Your passwords, local and encrypted.**<br>
A lightweight Windows password manager & Chromium browser extension built in Rust — native, fast, and zero cloud.

[![Release](https://img.shields.io/github/v/release/MaxwellMVP/Aegis?style=for-the-badge&color=eba269&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/MaxwellMVP/Aegis/total?style=for-the-badge&color=5a8dee&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/MaxwellMVP/Aegis/build.yml?branch=main&style=for-the-badge&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/actions/workflows/build.yml)

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?style=flat-square&labelColor=201510)
![Made with Rust](https://img.shields.io/badge/made%20with-Rust-dea584?style=flat-square&logo=rust&logoColor=white&labelColor=201510)
![Crypto](https://img.shields.io/badge/crypto-Argon2id%20%2B%20XChaCha20-eba269?style=flat-square&labelColor=201510)
![Browsers](https://img.shields.io/badge/browsers-Chrome%20%C2%B7%20Edge%20%C2%B7%20Brave%20%C2%B7%20Vivaldi%20%C2%B7%20Opera-4c8bf5?style=flat-square&labelColor=201510)
[![Stars](https://img.shields.io/github/stars/MaxwellMVP/Aegis?style=flat-square&color=f4bc7d&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/stargazers)

[Download](https://github.com/MaxwellMVP/Aegis/releases/latest) · [Install](#installation) · [Features](#features) · [Security](#security) · [Build](#building-from-source)

**English** · [Українська](README.uk.md)

<br>

<img src="docs/preview-vault.png" alt="Aegis Vault Preview" width="880" />

</div>

---

## Overview

Aegis is a local-first password manager for Windows x64 with a Ukrainian-language UI and a companion extension for all Chromium-based browsers (**Chrome, Brave, Edge, Vivaldi, Opera, Chromium**). Built with **Rust** and **Microsoft Edge WebView2**, it keeps your credentials in a single encrypted vault with zero cloud dependencies or telemetry.

<details>
<summary>More screenshots (Unlock screen, Password Generator, Browser Extension)</summary>

<br>

| Unlock Screen | Password Generator | Browser Extension |
|---|---|---|
| ![Unlock](docs/preview-unlock.png) | ![Generator](docs/preview-generator.png) | ![Extension](docs/preview-extension.png) |

</details>

---

## Installation

Download the latest release from [**GitHub Releases**](https://github.com/MaxwellMVP/Aegis/releases/latest):

### Option 1: Installer (Recommended)
Run **`Aegis-*-Windows-x64-Setup.exe`**:
- Installs to `%LOCALAPPDATA%\Programs\Aegis` (no admin rights required).
- Stores your vault in `%LOCALAPPDATA%\Aegis\vault.aegis` (preserved across upgrades and uninstalls).
- Automatically runs `Connect-Browser` and opens your browser's extensions page with the `extension/` folder ready to load via **Load unpacked** (or drag & drop).

### Option 2: Portable
Extract **`Aegis-*-Windows-x64-Portable.zip`** to any folder or USB drive:
- Includes a `.portable` marker file next to `aegis.exe`, storing the vault locally in `.\data\vault.aegis`.
- To connect browser integration, run `Connect-Browser.cmd` and load `extension/` in `chrome://extensions` (or `brave://extensions`, `edge://extensions`).

---

## Features

- **Vault Management:** Instant search, one-click favorites, view/edit modes, collapsible notes, clickable site origins, and automatic reload on external changes.
- **Password Generator:** Configurable length (`12–64`), character sets, ambiguous/similar character filters, and a one-click **Copy & Use** workflow.
- **Chromium Browser Integration:** Native Messaging (`app.aegis.vault`) works across Chrome, Edge, Brave, Vivaldi, Opera, and Chromium — supporting one-step & two-step login autofill and registration password generation.
- **Local CSV Import:** Import exported browser passwords (CSV) with automatic duplicate detection (`origin + username + password`).
- **Auto-Lock:** Locks automatically after 5 minutes of inactivity or manual lock.

---

## Security

- **Cryptography:** `Argon2id` key derivation (`128 MiB`, `t=3`, `p=2` for v2 vaults; backward-compatible with v1) + `XChaCha20-Poly1305` authenticated encryption with header AAD.
- **Memory & Clipboard:** Best-effort zeroization of keys and buffers in Rust (`zeroize`). Copied passwords are excluded from Windows clipboard history (`Win+V` / cloud sync) and automatically cleared after a configurable delay (default **20s**) or upon locking/closing.
- **Auto-Lock & Brute-Force Protection:** Locks automatically on inactivity, Windows session lock (`Win+L`), or system sleep, with stepped rate-limiting on failed unlock attempts.
- **Updates:** Checks GitHub Releases over HTTPS and verifies download integrity against `SHA256SUMS.txt` before launching the update.
- **Atomic Writes & Backups:** Vault updates write to a temporary file, `sync_all()`, back up the previous vault to `vault.aegis.bak`, and atomically persist.
- **Strict WebView2 Isolation:** Custom `aegis://localhost/` protocol, strict CSP (`default-src 'none'`), incognito WebView2 mode, and `deny_unknown_fields` on all IPC commands.

---

## Building from Source

Requires **Windows x64**, **Rust**, and **MSVC / Windows SDK** (for `embed-resource`).

```powershell
cargo test --locked
cargo build --locked --release
```

To package both release artifacts locally:

```powershell
.\scripts\package-portable.ps1
# And with Inno Setup 6 installed:
iscc .\installer\aegis.iss
```
