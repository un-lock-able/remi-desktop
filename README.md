# Remi

A lightweight desktop pet that shows your coding agent's live status.

Remi runs as a transparent, always-on-top window and animates as your agent thinks, reads files, edits code, finishes a turn, or pauses for approval, making it easy to notice when an agent needs input without watching the terminal.

Supports **Claude Code**, **Codex**, **Oh My Pi**, and **Google Antigravity**, both locally and over SSH (including detached sessions). Ships with built-in **Remi** and **Closure** character packs.

## States

Each session maps to one of nine states (Writing and Replying share an animation on Remi):

| Preview                                                      | State                      | Description                                                                                      |
| ------------------------------------------------------------ | -------------------------- | ------------------------------------------------------------------------------------------------ |
| <img src="assets/preview/thinking.gif" width="110">          | **Thinking**               | Processing a prompt or deciding the next tool call.                                              |
| <img src="assets/preview/viewing.gif" width="110">           | **Viewing**                | Reading files, searching, or listing directories.                                                |
| <img src="assets/preview/writing.gif" width="110">           | **Writing** / **Replying** | Editing files or streaming a response.                                                           |
| <img src="assets/preview/waiting-for-input.gif" width="110"> | **Waiting for input**      | Paused for tool approval or user input.                                                          |
| <img src="assets/preview/proud.gif" width="110">             | **Proud**                  | Turn completed. Transitions to Idle after a few seconds.                                         |
| <img src="assets/preview/idle.gif" width="110">              | **Idle**                   | Between turns or after an interrupted turn.                                                      |
| <img src="assets/preview/background.gif" width="110">        | **Background**             | Turn ended, with background tasks or subagents still running *(Claude Code, Google Antigravity)*. |
| <img src="assets/preview/offline.gif" width="110">           | **Offline**                | No active session, or the remote host is disconnected (dimmed).                                  |

The previews above are downscaled GIFs; the desktop app renders Spine skeletons.

## Quick Start

Remi consists of two components: the **desktop app** (installed where you want to display the pet) and **`remi-hook`** (installed on each local or remote machine running an agent).

### 1. Install the desktop app

Download the installer or archive for your platform from [GitHub Releases](https://github.com/un-lock-able/remi-desktop/releases/latest):

| Platform | Installation |
| --- | --- |
| **macOS 11+** (Universal) | Extract `Remi-*-macos-universal.app.tar.gz`, move `Remi.app` to `/Applications`, and run `xattr -dr com.apple.quarantine /Applications/Remi.app` before first launch. |
| **Windows 10/11** | Run `Remi-*-windows-x86_64.msi` or `Remi-*-windows-x86_64-setup.exe`. If SmartScreen prompts, click **More info → Run anyway**. |
| **Linux (x86_64)** | Install `Remi-*-linux-x86_64.deb` with `sudo apt install ./Remi-*-linux-x86_64.deb`, or `chmod +x` and run the `.AppImage`. |

*Note: macOS and Windows binaries are currently unsigned, so the first-launch steps above are required.*

### 2. Install `remi-hook`

Run the install script on each machine where your agent runs (including remote SSH hosts):

**macOS / Linux:**

```sh
curl -fsSL https://github.com/un-lock-able/remi-desktop/releases/latest/download/install.sh \
  | sh -s -- --harness claude-code --check
```

**Windows (PowerShell):**

```powershell
& ([scriptblock]::Create((Invoke-RestMethod `
  https://github.com/un-lock-able/remi-desktop/releases/latest/download/install.ps1))) `
  --harness codex --check
```

Pass the `--harness` value for your agent: `claude-code`, `codex`, `oh-my-pi`, or `antigravity`. Run setup once for each agent you use.

**After installation:**

- Restart your agent to load the newly configured hooks.
- **Codex:** Run `/hooks` in the Codex CLI to review and trust the Remi hooks (`--check` only validates the config file).
- Start a session and select it from the tray icon or right-click menu.

## Supported Agents

Sessions are tagged by agent, so multiple tools can run on the same machine without conflicts.

| Agent | `--harness` | Platforms | Notes |
| --- | --- | --- | --- |
| **Claude Code** | `claude-code` | macOS, Linux | Configured via `~/.claude/settings.json`. Supports background task tracking. Windows hooks are not currently supported. |
| **Codex** | `codex` | macOS, Linux, Windows | Configured via `$CODEX_HOME/hooks.json`. Requires a Codex runtime with lifecycle hooks and `/hooks` approval. Reply streaming and shell-command classification are not exposed. |
| **[Oh My Pi](https://github.com/can1357/oh-my-pi)** | `oh-my-pi` | macOS, Linux, Windows | Installs a native extension in `~/.omp/agent/extensions`. Tracks turns, read/edit tools, streamed replies, questions, and approval prompts. |
| **Google Antigravity** | `antigravity` | macOS, Linux, Windows | Adds a `remi` hook group to `~/.gemini/config/hooks.json`. Tracks invocations, read/edit tools, and background tasks. |
| **OpenCode** | `opencode` | — | Planned (not yet implemented). |

## Configuration & Notes

<details>
<summary><strong>Usage, character packs, shortcuts, and SSH</strong></summary>

- **Menu:** Remi does not show a Dock icon on macOS. Use the system tray icon or right-click the pet to select sessions, connect to SSH hosts, switch character packs (**Remi** / **Closure**), resize, toggle **Launch at login**, hide, or quit.
- **Shortcuts:** Focus the pet window and press `Cmd/Ctrl +` or `Cmd/Ctrl -` to resize.
- **Remote SSH hosts:** Install `remi-hook` on the remote host using the default `~/.local/bin` prefix (the path Remi checks over SSH), then connect using an entry from your SSH config via the menu.

</details>

<details>
<summary><strong>CLI reference, harness details, and installer options</strong></summary>

Add `~/.local/bin` (macOS/Linux) or `%USERPROFILE%\.local\bin` (Windows) to your `PATH` to run `remi-hook` directly. Configured hooks always invoke the full binary path.

```sh
remi-hook setup --harness claude-code --check  # Configure hooks (idempotent)
remi-hook check --harness codex                # Verify hooks and state directory
remi-hook snapshot                             # Output active session records as JSON
remi-hook uninstall --harness codex            # Remove Remi hooks for a harness
```

**Harness notes:**

- `setup` preserves existing hooks and writes a `.bak` backup before modifying config files. `uninstall` removes only Remi's hooks for the specified harness; pass `--purge` to also remove the binary and state directory.
- **Codex:** Preserves `config.toml` and `notify`. Desktop and IDE clients must point to the same `CODEX_HOME`.
- **Windows:** The prebuilt `remi-hook.exe` targets x86_64 (runs under emulation on ARM64) and must keep the filename `remi-hook.exe`. Install it to a path **without spaces**, as Codex's Windows hook runner cannot execute paths containing spaces (e.g., set `$env:REMI_PREFIX = 'C:\remi\bin'` before running the installer).
- **Oh My Pi:** If you use `PI_CONFIG_DIR`, `PI_CODING_AGENT_DIR`, or a named profile (`OMP_PROFILE`), run `remi-hook setup` with the same environment variables as `omp`.

**Installer environment variables:**
Both `install.sh` and `install.ps1` verify checksums against `SHASUMS256.txt` and support:

- `REMI_VERSION`: Release tag to install (e.g., `v0.1.7`; required for pre-releases).
- `REMI_REPO`: GitHub `owner/repo` override for forks.
- `REMI_PREFIX`: Custom install directory (keep `~/.local/bin` on remote SSH hosts).
- `REMI_HOOK_BIN`: Path to a local binary to install instead of downloading.

</details>

<details>
<summary><strong>Linux and Wayland notes</strong></summary>

Remi defaults to **native Wayland** when available and falls back to X11. To force XWayland (for X11 position restoration and always-on-top behavior), launch with `GDK_BACKEND=x11 remi-desktop`.

Under native Wayland, window placement, stacking, and taskbar visibility are managed by the compositor. On **KDE Plasma**, you can add a window rule (*System Settings → Window Management → Window Rules*) matching Remi's window class:

| Property | Setting |
| --- | --- |
| Position | Remember |
| Keep above other windows | Apply initially · Yes |
| Skip taskbar / pager / switcher | Apply initially · Yes |

- **System tray:** Requires AppIndicator (`libayatana-appindicator3-1` on Debian/Ubuntu, `libayatana-appindicator` on Arch). KDE Plasma supports it out of the box; GNOME requires an AppIndicator extension. Right-clicking the pet provides the same menu.
- **WebGL compositing:** On Linux, the pet may not appear if WebKitGTK cannot composite a transparent WebGL canvas.

</details>

<details>
<summary><strong>Building from source</strong></summary>

**Prerequisites:**

- Rust toolchain
- **macOS:** Xcode Command Line Tools
- **Windows:** MSVC C++ build tools and WebView2
- **Linux (Debian/Ubuntu):**

  ```sh
  sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev \
    libayatana-appindicator3-dev librsvg2-dev patchelf
  ```

- **Linux (Arch):**

  ```sh
  sudo pacman -S --needed base-devel rust pkgconf webkit2gtk-4.1 \
    libayatana-appindicator librsvg patchelf
  ```

**Build and run:**

```sh
git clone https://github.com/un-lock-able/remi-desktop.git
cd remi-desktop

cargo test --workspace
cargo run -p remi-desktop
cargo build -p remi-hook --release
```

**Install `remi-hook` from source:**

```sh
# macOS / Linux
cargo install --path crates/remi-hook --locked --root ~/.local
~/.local/bin/remi-hook setup --harness claude-code --check
```

```powershell
# Windows (PowerShell; use --root C:\remi if your user profile path contains spaces)
cargo install --path crates/remi-hook --locked --root "$env:USERPROFILE\.local"
& "$env:USERPROFILE\.local\bin\remi-hook.exe" setup --harness codex --check
```

The frontend uses plain ES modules under `crates/remi-desktop/ui/` (with `spine-webgl` vendored), so no Node.js or frontend build step is needed. `build.rs` copies character assets into `ui/assets/` automatically.

**Bundle release packages:**

```sh
cargo install tauri-cli --version "^2.11" --locked
cd crates/remi-desktop
cargo tauri build --bundles app            # macOS (merges Info.plist to hide Dock icon)
# cargo tauri build --bundles msi,nsis     # Windows
# cargo tauri build --bundles deb,appimage # Linux
```

For architecture and design documentation, see [docs/PROJECT-BRIEF.md](docs/PROJECT-BRIEF.md) and [docs/IMPLEMENTATION-PLAN.md](docs/IMPLEMENTATION-PLAN.md).

</details>

## License & Art Credits

The source code is licensed under the MIT License — see [LICENSE](LICENSE).

Character art assets are **not covered by MIT** and are for **personal, non-commercial use only** — see [assets/README.md](assets/README.md):

- **Remi**: Character from [*Zenless Zone Zero*](https://zenless.hoyoverse.com/) (miHoYo / HoYoverse). GIFs and Spine skeleton by [森哈_Yeah](https://space.bilibili.com/2021405481).
- **Closure**: Character assets from [*Arknights*](https://ak.hypergryph.com/), copyright © Shanghai Hypergryph Network Technology Co., Ltd. (Hypergryph) and its affiliates.

This is an unofficial, non-commercial fan project and is not affiliated with or endorsed by miHoYo / HoYoverse or Hypergryph.
