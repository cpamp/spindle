# Agent Organizer

A Windows-first desktop app for running AI coding-agent CLIs in embedded terminals.
Organize agents by project, feature, and workspace; use Git worktrees, review diffs,
and keep multiple terminals visible in split panes. The app uses Tauri 2, Rust,
Svelte 5, TypeScript, and xterm.js.

Claude Code, Codex CLI, Cursor Agent, and custom commands run as separate local processes. Install
and authenticate any provider CLI you want to use separately; the app does not
bundle them or manage their accounts. Git features require `git` on `PATH`.

Windows and Linux build instructions are below. Native desktop notifications are
currently implemented only on Windows; Linux uses the in-app attention badges.

## Prerequisites

Install these on the OS where you will run or build the app:

- **Node.js 24.x and npm.** This satisfies the Node engine requirements in the
  current lockfile. Node 22.13+ within the 22.x line is also supported by those
  requirements.
- **Rust and Cargo**, installed through [rustup](https://rustup.rs/). Use an
  up-to-date stable toolchain: the crate declares Rust 1.89 as its minimum, but
  locked dependencies may require a newer compiler.
- **Git**, available on `PATH`.

The Tauri CLI is a local npm development dependency; `npm ci` installs it.

### Windows

Use Windows 10/11 with the native Windows toolchain. Windows 11 is the project's
documented Windows test environment.

1. Install Microsoft C++ Build Tools with the **Desktop development with C++**
   workload, including the MSVC compiler and Windows SDK.
2. Ensure the Microsoft Edge WebView2 Runtime is installed.
3. Install Rust using the **MSVC** toolchain, rather than the GNU toolchain.
4. To build MSI installers, enable the Windows **VBSCRIPT** optional feature if
   it is missing.

See the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows)
for installer links and setup details. Open a new PowerShell window after installing
tools so it picks up the updated `PATH`.

Keep the Windows build checkout on a local Windows drive, such as
`C:\dev\agent-organizer`. Running Windows npm from `\\wsl.localhost\...` or
`\\wsl$\...` fails because npm's `cmd.exe` subprocess cannot use a UNC path as
its working directory. If your source lives in WSL, use the
[WSL helper](#optional-windows-development-from-wsl) below. Install dependencies
with Windows npm in the Windows copy; do not reuse Linux `node_modules`.

### Linux

The commands below target Ubuntu 24.04 / Debian-based systems. Install the native
build and WebKitGTK dependencies before compiling:

```bash
sudo apt update
sudo apt install -y build-essential pkg-config curl wget file git \
  libwebkit2gtk-4.1-dev libxdo-dev libssl-dev \
  libayatana-appindicator3-dev librsvg2-dev
```

Install Node.js and Rust separately as described above. For other distributions,
use the package list in the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux).
Running the app requires a graphical desktop session (or WSLg when running a Linux
build under WSL).

## Run in development

Clone this repository and open a terminal in its root directory, where `package.json`
is located. The commands are the same in Windows PowerShell and Linux Bash:

```sh
npm ci
npm run tauri -- dev
```

Tauri starts the Vite server at `http://localhost:1420`, compiles the Rust backend,
and opens the desktop window. The first compilation can take several minutes.
Keep the terminal open while developing; press `Ctrl+C` to stop development mode.

`npm run dev` starts only Vite. Use `npm run tauri -- dev` for the working desktop
app, because terminals, persistence, and Git operations require the Rust backend.

Once the window opens:

1. Create a project pointing to a local folder or Git repository.
2. Choose its workspace and add a Claude Code, Codex, Cursor, or custom-command agent.
3. Use **New session** to start it. For a simple shell, use a custom command such as
   `powershell.exe` on Windows or `/bin/bash` on Linux.

If a provider cannot be found, set its executable path in **Settings**. An app
launched from the desktop may have a different `PATH` from your terminal.

### Resuming conversations

Claude sessions receive an ID at launch. Both Claude and Codex report conversation
changes through a `SessionStart` hook, so `/clear`, interactive resume, and forks
can update the saved ID used by **Resume**. Codex emits this event on the first
prompt of the new conversation, rather than when `/clear` resets the terminal.

For Codex, open `/hooks` in its terminal and review and trust the organizer's
`SessionStart` hook, then send a prompt. Turn-completion notifications can also come
from unsaved internal runs, so they are not used to choose a Resume ID. Exiting after
`/clear` before the next conversation reports an ID leaves the previous conversation saved. Hooks disabled by CLI options or policy
cannot report changes. You can enter a conversation UUID in **Edit agent → Session ID**
while the agent is stopped. Running agents update this field automatically.

### Organizer MCP

The **Organizer MCP** checkbox in the New agent and Edit agent dialogs (Claude Code and Codex
agents; off by default) gives the agent's next launch an MCP server through which it can coordinate work in
its own project: create features and worktrees, start agents there with a prompt, check on them
and read their output, and send prompts to or stop the agents it started. Agents it starts
appear in the sidebar like any other and never get Organizer MCP themselves. Turning the
setting off revokes access at once; the CLI keeps listing the tools until restarted, but every
call fails.

The app passes the session a credential in its environment, so anything the agent runs,
including its shell commands, can use the same access while the session is alive. It grants
nothing outside the agent's project and nothing the agent couldn't already do with its own
tools; it adds reach across agents. Output read from other agents is untrusted input, and an
agent can be steered by it into starting agents or sending prompts within that scope.

## Build a release

Build Windows releases on Windows and Linux releases on Linux using the prerequisites
above. The commands below build for the host architecture. Run them from the
repository root after `npm ci`.

`npm run tauri -- build` automatically runs `npm run build`, embeds the frontend
from `dist/`, compiles an optimized Rust binary, and creates packages. Running
`npm run build` alone produces only the frontend assets.

### Windows release

In PowerShell:

```powershell
npm ci
npm run tauri -- build
```

The configuration enables all bundle targets for the host OS. Windows outputs are:

| Output | Location |
| --- | --- |
| Application executable | `src-tauri/target/release/agent-organizer.exe` |
| NSIS setup installer | `src-tauri/target/release/bundle/nsis/*-setup.exe` |
| MSI installer | `src-tauri/target/release/bundle/msi/*.msi` |

To build only an NSIS installer:

```powershell
npm run tauri -- build --bundles nsis
```

To build and run a release executable without creating installers:

```powershell
npm run tauri -- build --no-bundle
.\src-tauri\target\release\agent-organizer.exe
```

Use an installer to distribute the app. The repository does not currently configure
Windows code signing. For installer customization and signing options, see the
[Tauri Windows installer guide](https://v2.tauri.app/distribute/windows-installer/).

### Linux release

In Bash, build Debian and AppImage packages explicitly:

```bash
npm ci
npm run tauri -- build --bundles deb,appimage
```

| Output | Location |
| --- | --- |
| Application executable | `src-tauri/target/release/agent-organizer` |
| Debian package | `src-tauri/target/release/bundle/deb/*.deb` |
| AppImage | `src-tauri/target/release/bundle/appimage/*.AppImage` |
| RPM (when requested) | `src-tauri/target/release/bundle/rpm/*.rpm` |

Use `npm run tauri -- build --bundles rpm` for an RPM, or
`npm run tauri -- build` for all configured Linux formats (`deb`, `rpm`, and
`appimage`). Packaging tools may need to download additional resources on the first
build.

To build and run the executable without packaging:

```bash
npm run tauri -- build --no-bundle
./src-tauri/target/release/agent-organizer
```

To try a package, replace the example filename with the generated artifact:

```bash
# Debian/Ubuntu
sudo apt install "./src-tauri/target/release/bundle/deb/<package>.deb"

# AppImage
chmod +x "./src-tauri/target/release/bundle/appimage/<package>.AppImage"
"./src-tauri/target/release/bundle/appimage/<package>.AppImage"
```

For distribution, build on the oldest Linux environment you intend to support
that provides WebKitGTK 4.1. Builds made on a newer distribution can require a newer
glibc even when packaged as an AppImage. See the
[Tauri AppImage compatibility guidance](https://v2.tauri.app/distribute/appimage/#limitations).

### Release preparation

- Keep the release version consistent in `package.json`, `src-tauri/Cargo.toml`,
  and `src-tauri/tauri.conf.json`; refresh the corresponding npm and Cargo lockfiles
  when changing versions.
- Run the checks below and test the generated installer on each intended OS.
  Existing validation results and outstanding manual checks are recorded in
  [docs/testing.md](docs/testing.md).
- Artifact paths above assume the default Cargo target directory and no explicit
  `--target`. A custom `CARGO_TARGET_DIR` or target triple changes those paths.

## Checks

Run from the repository root on either platform:

```sh
npm run check
npm run lint
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

## Optional: Windows development from WSL

If your source checkout lives in WSL, `scripts/win.sh` mirrors it to
`C:\Users\<user>\dev\agent-organizer` and runs commands there using the Windows
toolchain. Install the Windows prerequisites on the host and `rsync` in WSL first.
Run these commands in an **Ubuntu/WSL Bash terminal**, from the source checkout,
rather than in PowerShell opened at a `\\wsl.localhost\...` path:

```bash
cd /home/cpamp/workspace/agent-organizer # Replace with your WSL checkout path.
bash scripts/win.sh npm ci
bash scripts/win.sh npm run tauri -- build
```

For development, run `bash scripts/win.sh npm run tauri -- dev` instead of the
build command. If `rsync` is missing, install it in WSL with
`sudo apt install rsync`.

Set `AO_WIN_DIR` to a Windows-format path to choose another destination:

```bash
export AO_WIN_DIR='C:\dev\agent-organizer'
```

Use a dedicated mirror directory: the helper uses `rsync --delete`, so edits made
only in the Windows mirror can be overwritten or removed. It excludes dependency
and build directories; install dependencies in the mirror with the first command
above. Windows artifacts are written to that mirror's `src-tauri\target\release`
directory. Running npm/Cargo directly in WSL uses the Linux toolchain instead.

## Troubleshooting

- **`UNC paths are not supported`, followed by `'tauri' is not recognized`:**
  Windows npm was started from a WSL network path. Use the
  [WSL helper](#optional-windows-development-from-wsl), or put the checkout on a
  local Windows drive and run `npm ci` there before building.
- **Node engine errors:** check `node --version` and use Node 24.x, then run `npm ci`.
- **Missing Windows linker or SDK:** check the C++ workload and MSVC Rust toolchain;
  try a **Developer PowerShell for Visual Studio** terminal.
- **MSI build fails in `light.exe`:** check the VBSCRIPT optional feature, or build
  just NSIS with `--bundles nsis`.
- **Missing `webkit2gtk-4.1` or GTK libraries:** install the Linux development
  packages above. WebKitGTK 4.0 does not replace 4.1.
- **Port 1420 is in use:** stop the other development server before starting Tauri.
- **Windows build cannot replace the executable:** close the running app and retry.

For an isolated run, set `AGENT_ORGANIZER_DATA_DIR` to a scratch directory before
launching. Otherwise, the app stores `agent-organizer.sqlite3` in Tauri's per-user
app data directory. Saved configuration survives restarts; running processes and
terminal scrollback do not.

Further project details: [specification](docs/SPEC.md),
[architecture](docs/architecture.md), and [design decisions](docs/decisions.md).
