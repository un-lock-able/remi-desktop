Remi is a desktop pet that shows what your coding agent is doing — on this machine, or on a server you reach over ssh, **including while you are detached from the session**. She thinks, reads, writes, and stands there unmistakably waiting when the agent is blocked on your approval.

Remi is harness-neutral by design: adapters report neutral events and one reducer turns those into poses. **Claude Code, Codex, Oh My Pi, and Google Antigravity have adapters**; OpenCode is next.

## Changes since v0.1.6

- **Character packs and Closure ([#14](https://github.com/un-lock-able/remi-desktop/pull/14)).** Added character-pack support (with Spine 3.8 and 4.2 runtimes) and a built-in **Closure** pack alongside **Remi**. Switch characters from the tray or right-click menu. Removed the legacy GIF fallback renderer.
- **Oh My Pi support ([#15](https://github.com/un-lock-able/remi-desktop/pull/15)).** Connect [Oh My Pi](https://github.com/can1357/oh-my-pi) sessions via `remi-hook setup --harness oh-my-pi` on macOS, Linux, and Windows. Installs a native extension in `~/.omp/agent/extensions` that tracks turns, read/edit tools, streamed replies, questions, and approval prompts.
- **Google Antigravity support ([#13](https://github.com/un-lock-able/remi-desktop/pull/13)).** Connect Google Antigravity sessions via `remi-hook setup --harness antigravity` on macOS, Linux, and Windows. Adds a `remi` hook group to `~/.gemini/config/hooks.json` tracking invocations, read/edit tools, and background tasks.
- **Launch at login and submenu layout ([#17](https://github.com/un-lock-able/remi-desktop/pull/17)).** Added a **Launch at login** toggle and folded hosts, characters, and sizes into submenus.
- **Linux Wayland resizing fix.** Resizing via keyboard shortcuts (`Cmd/Ctrl +` / `-`) or menu presets now works under GTK on native Wayland.
- **Updated documentation and previews.** Refreshed READMEs and regenerated state preview GIFs.

## Install the pet

Download packages from the [public GitHub releases page](https://github.com/un-lock-able/remi-desktop/releases).

**macOS** (11+, Intel and Apple Silicon) — download `Remi-*-macos-universal.app.tar.gz`, unpack it, and move `Remi.app` to `/Applications`. The build is **not signed**, so Gatekeeper will refuse it on first launch. Clear the quarantine flag:

```sh
xattr -dr com.apple.quarantine /Applications/Remi.app
```

On macOS 15 and later the old right-click → Open bypass is gone; the alternative to the command above is System Settings → Privacy & Security → Open Anyway.

Remi has no Dock icon. Her session menu is in the **menu bar**, and a **right-click on her** opens the same thing — pick a session, connect to a host, switch character packs, change her size, toggle Launch at login, hide her, quit.

**Windows 10/11** — download either `Remi-*-windows-x86_64.msi` or `Remi-*-windows-x86_64-setup.exe`. Also unsigned, so SmartScreen will warn: *More info* → *Run anyway*.

**Linux x86_64** — download `Remi-*-linux-x86_64.deb` or `.AppImage`. Install the deb with
`sudo apt install ./Remi-*-linux-x86_64.deb`, or `chmod +x` the AppImage and run it. Remi uses
native Wayland, which leaves positioning and always-on-top to compositor window rules; run with
`GDK_BACKEND=x11` to use XWayland instead. GNOME needs AppIndicator support for the tray.

## Teach a machine to talk to her

Every machine running an agent — including your laptop — needs `remi-hook`, which writes what
the agent is doing to a small state file. To install the latest **stable** release on that machine:

```sh
curl -fsSL https://github.com/un-lock-able/remi-desktop/releases/latest/download/install.sh \
  | sh -s -- --harness claude-code --check
```

It downloads the right binary for the machine, verifies it against `SHASUMS256.txt`, installs it to `~/.local/bin/remi-hook`, and configures the harness you named — for Claude Code, merging into `~/.claude/settings.json` alongside your own hooks and keeping a `.bak`. Then it prints what the pet will see. `--harness` has no default: name `claude-code`, `codex`, `oh-my-pi`, or `antigravity`, and run setup once for each agent you use on that machine. Run this any time to check:

```sh
~/.local/bin/remi-hook check --harness claude-code
```

- **Codex:** Use `remi-hook setup --harness codex --check`. Restart Codex and review/trust the
  new hooks with `/hooks` in the CLI. Setup preserves `config.toml`, other hooks and `notify`.
  Use a Codex runtime with lifecycle-hook support. Reply streaming and arbitrary shell-command
  classification are not available through this adapter.
- **Oh My Pi:** Use `remi-hook setup --harness oh-my-pi --check`. Installs a native extension in
  `~/.omp/agent/extensions` (respecting `PI_CONFIG_DIR`, `PI_CODING_AGENT_DIR`, and `OMP_PROFILE`).
- **Google Antigravity:** Use `remi-hook setup --harness antigravity --check`. Adds a `remi` hook
  group to `~/.gemini/config/hooks.json`.

**On Windows**, use PowerShell to install and configure the hook (for `codex`, `oh-my-pi`, or `antigravity`):

```powershell
& ([scriptblock]::Create((Invoke-RestMethod `
  https://github.com/un-lock-able/remi-desktop/releases/latest/download/install.ps1))) `
  --harness codex --check
```

Everything after the script is forwarded to `remi-hook setup`, so `--harness` is required here
too. It installs `%USERPROFILE%\.local\bin\remi-hook.exe`, fetching
`remi-hook-windows-x86_64.exe` — the only Windows build, which an ARM64 machine runs under
emulation. If you install by hand instead, keep the binary named `remi-hook.exe`, which is how
setup recognises its own hooks, and put it somewhere **without a space in the path**: on
Windows a Codex hook command has no working form for a path containing one.

**To install a specific release**, including a beta, download `install.sh` or `install.ps1` from
that release's assets and set `REMI_VERSION` to its exact tag. These commands install `v0.1.7`:

```sh
REMI_VERSION=v0.1.7 sh ./install.sh --harness claude-code --check
```

```powershell
$env:REMI_VERSION = 'v0.1.7'
& ([scriptblock]::Create((Get-Content -Raw -Encoding UTF8 ./install.ps1))) --harness codex --check
Remove-Item Env:REMI_VERSION
```

Replace the example tag with the release you downloaded. Use `--harness codex`, `oh-my-pi`, or
`antigravity` as needed. If the install directory is not on `PATH`, run `check` or `uninstall` using
`~/.local/bin/remi-hook` or `& "$env:USERPROFILE\.local\bin\remi-hook.exe"` on Windows.

To undo setup for a harness: `remi-hook uninstall --harness <harness>`. `--purge` is not implemented.

## Known limits

- **Linux rendering requires transparent WebGL compositing.** The pet can be invisible if WebKitGTK cannot composite its canvas.
- **Nothing is code-signed.** See the quarantine and SmartScreen notes above.
- **The pet does not install the hook for you.** Even for your own machine, run the script above.
- **Claude Code interruption tracking is incomplete.** Ctrl+C may leave Remi showing the previous working state. Codex interruption was manually verified to return her to Idle; the Claude Code fix is deferred ([#5](https://github.com/un-lock-able/remi-desktop/issues/5)).
- **Claude Code hooks do not run on Windows.** Its settings schema rejects unknown keys in a hook entry, so Remi cannot write the `commandWindows` override there; a file that fails that schema stops Claude Code with a dialog at session start. Use Codex, Oh My Pi, or Google Antigravity on a Windows agent machine for now.
- **OpenCode is not implemented.** `--harness opencode` is accepted by the CLI but its plugin is not written yet.

## Credits

The source code is licensed under the MIT License. Character art assets are **not covered by MIT** and are for **personal, non-commercial use only**:

- **Remi:** Character from [*Zenless Zone Zero*](https://zenless.hoyoverse.com/) (miHoYo / HoYoverse); the GIF and Spine animations are by [森哈_Yeah](https://space.bilibili.com/2021405481) on bilibili.
- **Closure:** Character assets from [*Arknights*](https://ak.hypergryph.com/), copyright © Shanghai Hypergryph Network Technology Co., Ltd. (Hypergryph) and its affiliates.

Remi is an unofficial fan project — **not affiliated with, endorsed, or sponsored by miHoYo / HoYoverse / COGNOSPHERE or Hypergryph**. It sells nothing and accepts no payment.
