<p align="center">
  <img src="app-icon.svg" width="96" height="96" alt="" />
</p>

<h1 align="center">ShellFerry</h1>

<p align="center">
  <strong>An SSH terminal and a dual-pane SFTP client in one window.</strong><br />
  Open source, no account, for Windows, macOS and Linux.
</p>

<p align="center">
  <a href="https://github.com/rzkfyn/shellfery/releases/latest"><img src="https://img.shields.io/github/v/release/rzkfyn/shellfery?style=flat-square&label=ShellFerry" alt="Latest ShellFerry release" /></a>
  <a href="https://github.com/rzkfyn/shellfery/releases?q=gpui-v&expanded=true"><img src="https://img.shields.io/github/v/release/rzkfyn/shellfery?style=flat-square&label=Native%20preview&include_prereleases&filter=gpui-v*&color=orange" alt="Latest ShellFerry Native preview" /></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-blue?style=flat-square" alt="Windows, macOS and Linux" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-yellow?style=flat-square" alt="Apache 2.0 license" /></a>
</p>

<p align="center">
  <a href="#download">Download</a> ·
  <a href="#features">Features</a> ·
  <a href="#keyboard-shortcuts">Shortcuts</a> ·
  <a href="#security-and-privacy">Security</a> ·
  <a href="#development">Development</a>
</p>

<p align="center">
  <img src="docs/native-split.png" alt="ShellFerry Native in Split view: a terminal on the left, local and remote files on the right" width="100%" />
</p>

## Two apps, one workspace

ShellFerry comes in two versions with the same layout and the same SSH and SFTP code.

| | ShellFerry | ShellFerry Native |
| --- | --- | --- |
| **Status** | Stable | Preview |
| **Interface** | Tauri 2, React, xterm.js | [GPUI](https://www.gpui.rs/), drawn on the GPU without a WebView |
| **Memory, one open session** ¹ | about 160 MB | about 45 MB |
| **Terminal, SFTP, editor, vault** | Yes | Yes |
| **Server monitor, shell history, security check** | No | Yes |
| **Themes** | 5 | 8 |
| **Future** | Fixes | New features |

**New here?** Take ShellFerry if you want the proven one, and ShellFerry Native if you want the lighter one with more tools and do not mind a preview. They can be installed side by side: each keeps its own settings, connections and updates. On first launch, Native offers to copy your connections and leaves the originals untouched.

¹ Private memory of all the app's processes on Windows 11, connected and idle. ShellFerry was measured at v0.8.7, Native at v0.1.0, in separate tests. Your numbers will differ.

## Download

| | ShellFerry | ShellFerry Native (preview) |
| --- | --- | --- |
| **Windows** (x64) | `.exe` installer, `.msi` | `setup.exe`, portable `.zip` |
| **macOS** (Apple silicon) | `.dmg` | `.dmg` |
| **macOS** (Intel) | – | `.dmg`, never started by us yet |
| **Linux** (x64) | `.deb`, `.rpm`, `.AppImage` | `.deb`, `.tar.gz` |
| | **[Latest release](https://github.com/rzkfyn/shellfery/releases/latest)** | **[Native releases](https://github.com/rzkfyn/shellfery/releases?q=gpui-v&expanded=true)** |

Both apps offer new versions themselves and check the update's signature before installing it.

The Native packages are not code-signed, so Windows SmartScreen and macOS Gatekeeper warn on first start. On macOS, allow the app under **System Settings > Privacy & Security**.

## Features

### Terminal
- Several sessions in tabs, with find, zoom, clickable links and saved quick commands per connection.
- Terminal, SFTP or both side by side, switched with one click.
- Reconnects by itself after a dropped network or VPN: five attempts with growing waits, then a button.
- The terminal's folder and the remote file pane can follow each other. This needs a small shell setting (OSC 7), and the app shows the lines to add.

### Files
- Local and remote panes with folder trees, as in FileZilla. Drag files between them, or in from your file manager.
- Transfers run on their own connection channels, so browsing stays responsive. On a conflict, choose to overwrite, overwrite if newer or if the size differs, rename, or skip.
- Edit remote files in the built-in editor or in your own; saved changes are uploaded.
- Search, bookmarks and visual permission (chmod) editing.
- Import connections from FileZilla.

### Only in ShellFerry Native

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>Monitor</strong><br />
      CPU, memory, disk, network and the busiest processes. Needs a Linux server.<br /><br />
      <img src="docs/native-monitor.png" alt="Monitor panel with CPU, memory, disk and network" width="100%" />
    </td>
    <td width="50%" valign="top">
      <strong>History</strong><br />
      Search the server's bash or zsh history and star commands. A click only fills the prompt; you press Enter.<br /><br />
      <img src="docs/native-history.png" alt="History panel with starred commands" width="100%" />
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>Security check</strong><br />
      A read-only look for signs of intrusion, compared with the previous check. It cannot prove that a server is safe. Needs a Linux server.<br /><br />
      <img src="docs/native-security.png" alt="Security check results" width="100%" />
    </td>
    <td width="50%" valign="top">
      <strong>Themes</strong><br />
      Eight themes, including the light theme Daylight and a high-contrast one.<br /><br />
      <img src="docs/native-daylight.png" alt="The Daylight theme" width="100%" />
    </td>
  </tr>
</table>

## Keyboard shortcuts

### Files, in both apps

| Shortcut | Action | Shortcut | Action |
| --- | --- | --- | --- |
| `F5` / `Ctrl+R` | Refresh | `Ctrl+F` | Search this folder |
| `F2` | Rename | `Ctrl+L` / `Alt+D` | Go to the address bar |
| `Delete` | Delete | `Enter` | Open folder or edit file |
| `Ctrl+N` | New file | `Backspace` / `Alt+Up` | Parent folder |
| `Ctrl+Shift+N` | New folder | `Alt+Left` / `Alt+Right` | Back / forward |

### Terminal, in ShellFerry Native

They follow your PC's system, not the server's. Change this under **Settings > Keyboard**.

| Action | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Copy | `Ctrl+Shift+C`, or `Ctrl+C` with text selected | `Ctrl+Shift+C` | `Cmd+C` |
| Paste | `Ctrl+V` / `Ctrl+Shift+V` | `Ctrl+Shift+V` | `Cmd+V` |
| Find | `Ctrl+F` / `Ctrl+Shift+F` | `Ctrl+Shift+F` | `Cmd+F` |
| Select a letter / a row | `Shift+Arrow` | `Shift+Arrow` | `Shift+Arrow` |
| Select a word | `Ctrl+Shift+Left/Right` | `Ctrl+Shift+Left/Right` | `Option+Shift+Left/Right` |
| Move by word | `Ctrl+Left/Right` | `Ctrl+Left/Right` | `Option+Left/Right` |
| Next session tab | `Ctrl+Tab` | `Ctrl+Tab` | `Ctrl+Tab` |
| **Show all shortcuts** | `Ctrl+Shift+/` | `Ctrl+Shift+/` | `Cmd+/` |

Full-screen programs such as vim and tmux receive the select and word keys themselves.

## Security and privacy

- **App lock.** Before you save your first connection, you choose Windows Hello, Touch ID or an authenticator app (2FA) to lock the app. You can also connect without saving.
- **Vault.** Set a master password to encrypt your saved connections with AES-256-GCM and a key from PBKDF2-HMAC-SHA256. **Without one, saved passwords are stored unencrypted on your disk**; the app lock alone does not encrypt them.
- **Host keys are checked** against `~/.ssh/known_hosts`, the same file OpenSSH uses. A changed key stops the connection.
- **No account and no cloud sync.** The apps ask GitHub for new versions. ShellFerry sends crash reports only if you agree; Native sends only the reports you write yourself. See [PRIVACY.md](PRIVACY.md).

## Development

```text
crates/shellferry-core/     SSH, SFTP, vault and storage, shared by both apps
crates/shellferry-native/   ShellFerry Native: GPUI, alacritty_terminal
src-tauri/                  ShellFerry: Tauri commands around the core
src/                        ShellFerry: React 19, TypeScript, Tailwind CSS 4, xterm.js, Zustand
```

```bash
git clone https://github.com/rzkfyn/shellfery.git
cd shellfery
```

### ShellFerry

Needs [Bun](https://bun.sh/), stable [Rust](https://rustup.rs/) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
bun install
bun run tauri dev      # run
bun run test           # frontend tests
bun run tauri build    # installers
```

### ShellFerry Native

Needs only Rust and a C compiler; `rust-toolchain.toml` picks the Rust version. The packages to install on Linux are listed in [`native.yml`](.github/workflows/native.yml).

```bash
cd crates/shellferry-native
cargo run              # run
cargo test             # tests
cargo build --release
```

After changing `crates/shellferry-core`, run `cargo test` there and in both apps. [ARCHITECTURE.md](crates/shellferry-native/ARCHITECTURE.md) explains how Native is organised, and [GLOSSARY.md](GLOSSARY.md) the terms used in the code.

Releases: a `v*` tag builds ShellFerry, a `gpui-v*` tag builds ShellFerry Native. Both start as drafts.

## Feedback

[Report a bug](https://github.com/rzkfyn/shellfery/issues/new?template=bug_report.yml) · [Request a feature](https://github.com/rzkfyn/shellfery/issues/new?template=feature_request.yml) · [Discussions](https://github.com/rzkfyn/shellfery/discussions)

For Native, reports from Linux and macOS are especially welcome. Never post private keys, passwords or server addresses.

## License

[Apache License 2.0](LICENSE). Copyright 2026 ShellFerry contributors. Formerly OpenTerm, renamed in v0.8.0; old data moves over automatically.
