<p align="center">
  <img src="apps/desktop/app-icon.svg" alt="PortPilot logo" width="96" height="96">
</p>

<h1 align="center">PortPilot</h1>

<p align="center">
  Run, watch and stop every local project from one place, with no port clashes.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-green.svg"></a>
  <img alt="Version" src="https://img.shields.io/badge/version-1.1.0-blue.svg">
  <img alt="Platforms" src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg">
  <img alt="Built with Rust and React" src="https://img.shields.io/badge/built%20with-Rust%20%2B%20React-orange.svg">
</p>

<p align="center">
  <img src="assets/demo.gif" alt="PortPilot demo: projects, ports, scan, run with a command, and the ports widget" width="800">
</p>

---

PortPilot is an open-source local project manager for developers. It finds the projects in your code folders, gives every service a free port that cannot clash with another one, and starts, stops and monitors them all from one web UI, a desktop tray app or the terminal.

It runs entirely on your machine. There is no account, no cloud service and no telemetry.

The [documentation app](docs/README.md) is a quick guide to installation, first run, commands, architecture, and contributing.

## Table of contents

- [Features](#features)
- [Installation](#installation)
- [Running PortPilot](#running-portpilot)
- [Usage](#usage)
- [Command-line reference](#command-line-reference)
- [Configuration](#configuration)
- [Security](#security)
- [Development](#development)
- [Project structure](#project-structure)
- [Contributing](#contributing)
- [License](#license)

## Features

- **Project detection.** Recognises Node (Vite, Next.js, CRA, Angular, Express, Fastify, Koa, NestJS), Python (Django, FastAPI, Flask), Rust, Go, Spring Boot, Rails and Laravel. Monorepos are supported (`frontend/` + `backend/`, `apps/*`, `packages/*`), and the package manager comes from the lockfile.
- **Manual run commands.** If a project can't be detected, enter its run command yourself (for example `python -m http.server {port}`). It is saved with the project.
- **Conflict-free ports.** Each service keeps its port across restarts. New ports are checked against the database, the blocklist and a live probe, and Windows reserved port ranges are skipped.
- **Port conflict handling.** When a port is taken, PortPilot names the process holding it and offers a free port. If a command has a hard-coded port, it is rewritten to `{port}` so the new port takes effect.
- **Wrong-port detection.** If a service listens on a different port from the one it was given, PortPilot says so and tells you how to fix it.
- **Linked services.** Scans propose links found in `.env` files (for example `VITE_API_URL` → backend). Accepted links are passed as environment variables at start.
- **Lifecycle control.** Start, stop or restart a service or a whole project, in dependency order. Stopping ends the whole process tree and checks that the port is free again. Optional restart on failure with backoff.
- **Monitoring.** Live logs, TCP/HTTP health checks, CPU and memory, run history, and real-time updates over WebSocket.
- **Ports view.** Lists every listening port on the machine with its process, PID and folder, plus **Open** and **Kill** actions.
- **Kill switch.** Kill per port, free a port by number, or **Stop all**: it is confirmed by typing `STOP`, stops services gracefully, and respects protected services.
- **Desktop widget.** A small fixed-size, always-on-top ports widget, toggled with **Ctrl+Alt+L**.
- **Terminal UI.** `lpm` opens a live ports widget in the terminal, and `lpm ui` opens a full-screen manager.
- **Recovery.** After a restart, services that are still running are adopted again; PID and start time are verified.
- **Docker mode.** Optionally runs each service in its own container, so no language toolchains are needed on the host.

## Installation

> The command-line tool is called `lpm`, and its environment variables use the `LPM_` prefix.

### Prerequisites

| To | You need |
|---|---|
| Use a prebuilt installer | Windows 10/11, macOS 12+ or a recent Linux |
| Build from source | [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 18+ |
| Use Docker mode | [Docker Desktop](https://www.docker.com/products/docker-desktop/) |
| Run your projects natively | The toolchains your projects use (Node, Python, Go, …) |

Every release on the [Releases](https://github.com/RajatThakral01/PortPilot/releases) page has the desktop installers, the `lpm` archives for each platform, `SHA256SUMS` and the install scripts.

### Option 1: Desktop app (recommended)

The desktop app bundles the background service, the web UI, a tray icon and the ports widget (**Ctrl+Alt+L**).

Download the installer for your platform from the latest release and run it:

| Platform | File |
|---|---|
| Windows | `PortPilot_<version>_x64-setup.exe` (per-user, no admin needed) or `PortPilot_<version>_x64_en-US.msi` |
| macOS | `PortPilot_<version>_<arch>.dmg` |
| Linux | `.deb`, `.rpm` or `.AppImage` |

PortPilot then appears in the Start menu (or Applications) and in the system tray. Installing a newer version over an older one keeps your projects and settings.

### Option 2: Command-line tool (`lpm`, web UI included)

Windows (PowerShell):

```powershell
irm https://github.com/RajatThakral01/PortPilot/releases/latest/download/install.ps1 | iex
```

macOS / Linux:

```sh
curl -fsSL https://github.com/RajatThakral01/PortPilot/releases/latest/download/install.sh | sh
```

npm (any platform with Node.js 16+):

```sh
npm install -g @rajatthakral01/portpilot
```

Each of these downloads the `lpm` binary for your OS and CPU, verifies its SHA-256 checksum, and puts `lpm` on your `PATH`. Open a new terminal and run `lpm`. Installing the command-line tool next to the desktop app is fine: both use the same service and data.

[INSTALL.md](INSTALL.md) covers winget, Scoop, Homebrew, offline install folders, updating and uninstalling.

### Option 3: Build from source

```sh
git clone https://github.com/RajatThakral01/PortPilot.git portpilot
cd portpilot
cd web && npm ci && npm run build && cd ..
cargo install --locked --path crates/lpm-server --features embed-ui
```

This installs `lpm` with the web UI built in. To build the desktop installers instead: `cd apps/desktop && npm install && npm run build` (output in `apps/desktop/src-tauri/target/release/bundle/`).

### Option 4: Docker

```sh
cp .env.example .env
# Edit .env and set LPM_HOST_WORKSPACE_PATH to your code folder,
# for example /Users/you/code or C:\Users\you\code
docker compose up -d --build
```

> **Note:** The compose file mounts the Docker socket, which gives the container control of your Docker host. PortPilot only creates, stops and removes containers labelled `lpm.managed=true`.

## Running PortPilot

| How you installed it | How to start it | Where to open it |
|---|---|---|
| Desktop app | Open **PortPilot** from the Start menu or Applications | The app window, or press **Ctrl+Alt+L** for the widget |
| Command-line tool | `lpm daemon start` (or just `lpm`) | <http://127.0.0.1:7878> |
| From source | `./target/release/lpm serve` from the repository root | <http://127.0.0.1:7878> |
| Docker | `docker compose up -d` | <http://127.0.0.1:7878> |

If another program already uses port 7878, PortPilot starts on the next free port (7879, 7880, …) instead. The desktop app and `lpm` find it automatically, and `lpm daemon status` shows the address. Only one PortPilot service runs per data folder.

The background service keeps your projects running after you close the window or the terminal. To stop it, run `lpm daemon stop`, or choose **Quit** from the tray menu.

## Usage

### Run a project

1. Open the **Projects** section and click **▶ Run a folder…**.
2. Choose your project folder.
3. PortPilot detects the services, gives each one a free port and starts them. The **Runner** panel at the bottom shows live output.
4. Click **Open ↗** to open the running service in your browser.

### Add your code folder and scan

1. Open the **Scan** section.
2. Under **Workspace folders**, click **Choose folder…** or type a path, then click **Add folder**.
3. Click **Scan now**. New projects appear on the **Projects** page, ready to run.

The scan looks up to 3 folder levels deep (configurable), and it never overwrites services you have edited.

### Run with your own command

If PortPilot can't tell how to run a project, or you want to use a different command:

1. Click **Run with a command…** (or **Add run command…** on a project with no services).
2. Choose the project folder and enter the command, for example `npm run dev` or `python -m http.server {port}`.
3. Leave **Port** empty to get a free port automatically, or enter one.

Write `{port}` in the command wherever the port belongs; PortPilot replaces it with the port it assigns. The port is also passed as the `PORT` environment variable.

### Handle a port conflict

If a port is already in use, PortPilot shows which process holds it and offers to:

- **Use a free port**: if the command has a hard-coded port, it is replaced with `{port}` before restarting.
- **Kill the process** holding the port and retry.

### Manage ports

The **Ports** section lists every listening port on the machine. Use the filter to show dev servers only or PortPilot services only. Each row has **Open** and **Kill**; **Free port** frees a port by number.

### Ports widget

In the desktop app, press **Ctrl+Alt+L** to show or hide a small always-on-top list of the ports in use, each with **Open** and **Kill**. In a terminal, run `lpm` for the same view.

### Stop everything

Click **⏻ Stop all** in the header, type `STOP` and confirm. Services stop gracefully in reverse dependency order. Services marked as protected (🛡) keep running unless you select them.

## Command-line reference

| Command | Description |
|---|---|
| `lpm` | Live ports widget in the terminal. Keys: `x` kill, `X` force-kill, `t` filter, `/` search, `o` open, `f` full view, `q` quit |
| `lpm ui` | Full terminal UI: `1` Ports, `2` Projects, `3` Logs |
| `lpm ports [--all] [--json]` | List listening ports |
| `lpm kill <port> [--force]` | End the process holding a port |
| `lpm daemon start\|stop\|restart\|status\|logs` | Manage the background service |
| `lpm serve` | Run the service in the foreground (Docker, service managers) |
| `lpm config [get\|set] <key> [value]` | Read or change settings |

## Configuration

Change settings with `lpm config set <key> <value>`. The **⚙** menu in the web UI shows the current values.

| Setting | Default | Description |
|---|---|---|
| `port-range` | `3100-3999` | Ports assigned to services |
| `scan-depth` | `3` | Folder levels a workspace scan searches (1–6) |
| `stop-on-exit` | `on` | Stop all services when the background service stops |
| `max-running` | `20` | Maximum services running at the same time |
| `startup-timeout` | `60` | Seconds a service may take to become ready |
| `health-interval` | `5` | Seconds between health checks |
| `log-lines` | `2000` | Log lines kept in memory per service |
| `theme` | `system` | `system`, `light` or `dark` |

Startup options are environment variables:

| Variable | Description |
|---|---|
| `LPM_PORT` | Port of the web UI and API. Without it PortPilot prefers `7878` and moves to a free port if that one is taken; with it PortPilot uses exactly that port, or stops with an error if it is busy |
| `LPM_HOST` | Bind address (default `127.0.0.1`; loopback only outside Docker) |
| `LPM_DATA_DIR` | Data folder (database, token, logs) |
| `LPM_WORKSPACE_ROOTS` | Workspace folders to add on first start (`;`-separated on Windows, `:` elsewhere) |
| `LPM_WEB_DIR` | Serve the web UI from this folder instead of the built-in copy |
| `LPM_RUNTIME` | `native` (default) or `docker` |
| `LPM_STOP_GRACE_SECS` | Seconds a service gets to exit before it is killed (default `10`) |
| `LPM_LOG_LEVEL` | PortPilot's own log level, `RUST_LOG` syntax (default `info`) |
| `LPM_ENV_PASSTHROUGH` | Comma-separated environment variables passed to services |
| `LPM_ALLOW_NON_LOOPBACK`, `LPM_ALLOWED_HOSTS` | Docker mode only: bind `0.0.0.0` inside the container (published on `127.0.0.1`) |

The settings in the table above (`port-range`, `scan-depth`, …) can also be seeded with `LPM_PORT_RANGE_START`/`END`, `LPM_SCAN_MAX_DEPTH`, `LPM_STOP_ON_EXIT`, `LPM_MAX_RUNNING_SERVICES`, `LPM_STARTUP_TIMEOUT_SECS`, `LPM_HEALTH_INTERVAL_SECS` and `LPM_LOG_BUFFER_LINES`.

Data is stored in:

| OS | Location |
|---|---|
| Windows | `%APPDATA%\lpm` |
| macOS | `~/Library/Application Support/lpm` |
| Linux | `~/.local/share/lpm` |

## Security

PortPilot can run commands on your machine, so its API is locked down by default:

- **Local only.** The service listens on `127.0.0.1`.
- **API token.** Every API request needs a per-install token, which is sent in the `X-LPM-Token` header.
- **Request checks.** A `Host` allowlist blocks DNS rebinding, and `Origin` checks block cross-site requests.
- **No shell.** Commands run as argument lists, never through a shell.
- **Safe kills.** Operating-system processes (system processes, well-known OS services, ports below 1024), PortPilot itself and containers it doesn't manage are never killed. Every kill asks for confirmation in the UI.
- **Browser hardening.** The UI page is sent with a strict Content Security Policy, `X-Frame-Options: DENY`, `nosniff` and `no-referrer`.

To report a security issue, see [SECURITY.md](SECURITY.md).

## Development

```sh
# Rust
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Web UI
cd web
npm ci
npm test
npm run typecheck
npm run lint:console
```

To run the UI with hot reload against a local service:

```sh
LPM_DEV_CORS_ORIGIN=http://localhost:5173 LPM_API_TOKEN=<32+ characters> cargo run -p lpm-server -- serve
cd web && VITE_LPM_API_URL=http://127.0.0.1:7878 VITE_LPM_DEV_TOKEN=<same token> npm run dev
```

To run the desktop app from source:

```sh
cd apps/desktop && npm install && npm run dev
```

End-to-end tests drive the real UI in Chromium against a real `lpm serve` with temporary data and fixture projects:

```sh
cd web && npm ci && npm run build && cd ..
cargo build -p lpm-server
cd e2e && npm ci && npx playwright install chromium && npx playwright test
```

## Project structure

```text
crates/lpm-domain        Entities, state machine, port and env policies (no I/O)
crates/lpm-application   Use cases, supervisor actors, port traits
crates/lpm-adapters      SQLite, detection, port probes, native and Docker runtimes, logs, health
crates/lpm-api           REST + WebSocket API and static UI (axum)
crates/lpm-server        Configuration, composition root, `lpm` binary
crates/lpm-tui           Terminal UI
crates/lpm-testbin       Small HTTP server used by runtime tests
web/                     Web UI (React, TypeScript, Vite)
e2e/                     End-to-end tests (Playwright)
install/                 One-line install scripts (PowerShell, sh)
packaging/               npm, Scoop, winget and Homebrew templates
apps/desktop/            Desktop app (Tauri 2)
```

The Rust code follows a hexagonal (ports and adapters) architecture: the domain and application layers do not depend on the adapters.

## Contributing

Contributions are welcome.

1. Fork the repository and create a branch: `feature/<short-description>` or `fix/<short-description>`.
2. Make your change and add tests for it.
3. Make sure `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `npm test` (in `web/`) pass.
4. Write commit messages as `type(scope): description`, for example `feat(ports): add port filter`.
5. Open a pull request that describes what changed and why.

## License

PortPilot is released under the [MIT License](LICENSE).
