# Installing PortPilot

PortPilot is one small program, `lpm` (`lpm.exe` on Windows), for Windows, macOS and
Linux (x64 and ARM64). After installing, open a terminal and run:

```text
lpm          ports widget: every port in use, x kills, f full page, q quits
lpm ui       full page: ports, projects, services, logs
lpm help     all commands
```

There is also a **desktop app** (Windows `.msi`/setup `.exe`, macOS `.dmg`, Linux
`.deb`/`.rpm`/`.AppImage`): a tray icon, a small always-on-top **ports widget** that
**Ctrl+Alt+L** (⌘⌥L on macOS) shows and hides, and the full PortPilot window. See
[Desktop app](#desktop-app). The terminal tool and the desktop app can be installed
together; they share the same background service and data.

---

## 1. Install from the install folder (default)

PortPilot is installed from an **install folder**: a normal folder holding the program
and the installers. It can sit on your PC, on a USB stick, or on a network share
such as `\\server\tools\lpm`. No internet or GitHub is needed.

```text
release\
  lpm-x86_64-pc-windows-msvc.zip   the program for Windows x64 (one archive per OS/CPU)
  SHA256SUMS                       checksums; the installer refuses a changed file
  install.ps1                      installer for Windows (and PowerShell 7 on macOS/Linux)
  install.sh                       installer for macOS / Linux
  README.txt                       these steps
```

### Install (Windows)

Open PowerShell **in the install folder** (or anywhere, and give its path):

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

```powershell
powershell -ExecutionPolicy Bypass -File \\server\tools\lpm\install.ps1
```

It copies `lpm.exe` to `%LOCALAPPDATA%\Programs\lpm`, adds that folder to your user
PATH (no admin needed) and prints the next steps. **Open a new terminal**, then run `lpm`.

Options: `-NoPath` (don't touch PATH), `-InstallDir D:\tools\lpm`, `-Uninstall`.

### Install (macOS / Linux)

```sh
sh ./install.sh
```

It installs `~/.local/bin/lpm` (`--dir /usr/local/bin` to change). The folder needs the
`lpm-<cpu>-apple-darwin.tar.gz` or `lpm-<cpu>-unknown-linux-musl.tar.gz` archive for that
machine; see *Making the install folder*.

### Where the installer looks for files

1. `-DownloadUrl` / `LPM_DOWNLOAD_URL`: a web URL **or** a folder path
2. the folder the installer is in, then the current folder ← the default
3. GitHub-style releases (`-Releases` / `LPM_RELEASES`), only if you set that up

---

## 2. Making the install folder (for whoever maintains PortPilot)

On Windows, from the repository:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package-local.ps1
```

It builds `lpm.exe` in release mode (needs Rust) and creates or updates `release\`.
Copy that folder wherever people should install from.

To also serve macOS / Linux from the same folder, run `scripts/package-local.sh
<that folder>` on a Mac and on a Linux machine (or copy their `lpm-*.tar.gz` into the
folder and run the Windows script again). `SHA256SUMS` always covers every archive
in the folder.

Add `-Desktop` to also build the desktop app and copy its installers
(`LPM_<version>_x64-setup.exe`, `LPM_<version>_x64_en-US.msi`) into the folder. That
needs the Tauri prerequisites (Rust, Node, and on Windows the WebView2 runtime, which
Windows 10/11 already has).

Releasing a new version: bump `version` in `Cargo.toml`, run the script again, and
replace the folder. People update by running the installer again.

---

## 3. Other ways to install

These are optional. They need the install folder's files on a **web server** (any
static host, or a GitHub release made by `.github/workflows/release.yml` when you push
a tag such as `v1.2.0`). Replace `https://YOUR_HOST/lpm` with that address.

| Method | Install command |
|---|---|
| PowerShell one-liner | `irm https://YOUR_HOST/lpm/install.ps1 \| iex` (set `$env:LPM_DOWNLOAD_URL='https://YOUR_HOST/lpm'` first) |
| Shell one-liner | `curl -fsSL https://YOUR_HOST/lpm/install.sh \| LPM_DOWNLOAD_URL=https://YOUR_HOST/lpm sh` |
| winget | `winget install YourOrg.Lpm` |
| Scoop | `scoop bucket add your-org <bucket repo>` then `scoop install lpm` |
| Homebrew | `brew install your-org/tools/lpm` |
| npm | `npm install -g @rajatthakral01/portpilot` (always the scoped name; **don't** use `npx lpm`, which is an unrelated public package) |
| Cargo (from source) | In a checkout: `cd web && npm ci && npm run build && cd ..` then `cargo install --locked --path crates/lpm-server --features embed-ui`. (`cargo install --git <repo url> lpm-server` also works but gives the terminal UI only, without the web UI.) |

`npm` also works offline: `LPM_DOWNLOAD_URL=\\server\tools\lpm npm install -g @rajatthakral01/portpilot`.
The winget, Scoop and Homebrew manifests are filled in by
`scripts/render-packages.sh <version> <url> <homepage> SHA256SUMS <out>`; the release
workflow does this for you.

---

## Update and uninstall

| Installed with | Update | Uninstall |
|---|---|---|
| install folder (Windows) | run `install.ps1` again | `install.ps1 -Uninstall` |
| install folder (macOS/Linux) | run `install.sh` again | `sh install.sh --uninstall` |
| winget | `winget upgrade YourOrg.Lpm` | `winget uninstall YourOrg.Lpm` |
| Scoop | `scoop update lpm` | `scoop uninstall lpm` |
| npm | `npm install -g @rajatthakral01/portpilot@latest` | `npm uninstall -g @rajatthakral01/portpilot` |
| Homebrew | `brew upgrade lpm` | `brew uninstall lpm` |
| Cargo | the install line again with `--force` | `cargo uninstall lpm-server` |

Installers stop a running PortPilot before replacing it. Uninstalling keeps your PortPilot data
(projects, logs): `%APPDATA%\lpm` on Windows, `~/Library/Application Support/lpm` on
macOS, `~/.local/share/lpm` on Linux.

---

## Desktop app

Install it by running `LPM_<version>_x64-setup.exe` (per-user, no admin needed) or the
`.msi` from the install folder. Start **PortPilot** from the Start menu.

| What | How |
|---|---|
| Ports widget (always on top, bottom-right) | **Ctrl+Alt+L** or left-click the tray icon. Same key hides it. |
| Kill a port | **Kill** on its row, then **Kill** again to confirm. |
| Open a port in the browser | Click the port number. |
| Full PortPilot window (projects, ports, scan, logs; ⚙ shows settings) | **Open PortPilot ↗** in the widget, or tray menu → Open PortPilot. |
| Start with Windows / at login | Tray menu → Start at login (starts in the tray, widget hidden). |
| Quit | Tray menu → Quit (the service and your projects keep running), or Stop PortPilot service and quit. |

Closing a window only hides it; the app stays in the tray. If an older `lpm` (terminal
tool, before 1.1) is already running the service, the widget says so and offers
**Restart the PortPilot service**, which swaps in the service bundled with the app.

---

## How it works

```text
 terminal window                         background (no window)
┌──────────────────────┐   HTTP on      ┌──────────────────────────────┐
│ lpm        (widget)  │  127.0.0.1:7878│ lpm serve   (the PortPilot daemon) │
│ lpm ui     (full)    │ ─────────────▶ │  - lists every listening port│
│ lpm ports / kill     │  + secret token│  - kills process trees       │
└──────────────────────┘                │  - starts/stops your projects│
                                        │  - keeps logs, SQLite state  │
                                        └──────────────────────────────┘
```

- `lpm.exe` is both parts. Typing `lpm` checks whether the daemon answers (on
  `127.0.0.1:7878`, or on the port it recorded in `server.json` in the data folder);
  if not, it starts `lpm serve` hidden in the background, waits for it, then opens
  the widget. The widget asks the daemon for the port list every
  2 seconds; pressing `x` asks the daemon to end that process tree.
- Closing the widget (or the terminal) leaves the daemon and the projects it started
  running. `lpm daemon stop` stops it; `lpm daemon status` shows it.
- The daemon only listens on this computer (`127.0.0.1`) and every request needs the
  per-install token stored in the data folder, so other machines and web pages can't
  use it. It never kills OS processes (PID ≤ 4), itself, or containers it didn't start.
- Data lives in `%APPDATA%\lpm` (Windows), `~/Library/Application Support/lpm` (macOS)
  or `~/.local/share/lpm` (Linux): `lpm.db`, `token`, `logs\`, `daemon.log`.
- The desktop app is the same thing with windows instead of a terminal: it runs its
  own executable as the background service (`lpm-desktop serve`) if none is running,
  then shows the service's pages `http://127.0.0.1:7878/widget` (ports widget) and
  `http://127.0.0.1:7878/` (full window) in native windows (WebView2 / WebKit, no
  browser). Tray icon and Ctrl+Alt+L are native. Only pages from `127.0.0.1` may call
  the app, and only to open the full window or an http(s) link.
- Settings (port range, scan depth, …) are changed with `lpm config set <setting> <value>`;
  see "Configuration" in the README. The ⚙ in the corner of
  the PortPilot window shows the current values.
- If another program holds port 7878, the daemon takes the next free port
  (7879, 7880, …, then any free port) and writes it to `server.json` in the data
  folder; `lpm` and the desktop app read it from there. Only one daemon runs per
  data folder (`server.lock`).
- Startup options are `LPM_*` environment variables, e.g. `LPM_PORT` to pin the daemon
  to one port, with no fallback (see "Configuration" in the README).
