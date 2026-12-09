# Spindle

A desktop app for running AI coding-agent CLIs (Claude Code, Codex CLI, Cursor Agent, or any
custom command) in embedded terminals. Agents are organized by project, feature, and workspace,
with Git worktrees, diff review, and split panes for keeping several terminals in view.

- Each agent runs as a separate local process. Install and sign in to provider CLIs yourself;
  Spindle does not bundle them or manage their accounts. Git features need `git` on `PATH`.
- **Resume** reopens an agent's last conversation. Claude Code and Codex report conversation
  changes through a `SessionStart` hook (for Codex, trust the hook under `/hooks` first).
- **Organizer MCP** (opt-in per Claude Code / Codex agent) lets an agent create features and
  worktrees, start agents with a prompt, read their output, and prompt or stop them, within
  its own project. The credential is passed in the session's environment, so anything that
  session runs can use it; treat output read from other agents as untrusted input.
- Native desktop notifications exist only on Windows; other platforms use in-app badges.

Built with Tauri 2, Rust, Svelte 5, TypeScript, and xterm.js. Windows is the primary target;
Linux and macOS are also built.

| Path | Contents |
| --- | --- |
| `src/` | Svelte frontend |
| `src-tauri/` | Rust backend, Tauri config, integration tests |
| `src-tauri/vendor/conpty/` | Bundled ConPTY for Windows (refresh with `scripts/update-conpty.sh`) |
| `docs/` | [Spec](docs/SPEC.md), [architecture](docs/architecture.md), [decisions](docs/decisions.md), [testing](docs/testing.md) |

## Prerequisites

- **Node.js 24.x** and npm (22.13+ also works).
- **Rust** stable via [rustup](https://rustup.rs/). The crate's minimum is 1.89, but locked
  dependencies may need newer.
- **Git** on `PATH`.
- Platform toolchain, per the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/):
  - **Windows 10/11:** Microsoft C++ Build Tools (*Desktop development with C++*), the
    WebView2 Runtime, and the **MSVC** Rust toolchain. MSI builds also need the **VBSCRIPT**
    optional feature.
  - **macOS:** Xcode Command Line Tools (`xcode-select --install`).
  - **Linux (Debian/Ubuntu):**
    ```bash
    sudo apt install -y build-essential pkg-config curl wget file git \
      libwebkit2gtk-4.1-dev libxdo-dev libssl-dev \
      libayatana-appindicator3-dev librsvg2-dev
    ```

The Tauri CLI is an npm dev dependency, installed by `npm ci`.

On Windows, keep the checkout on a local drive (e.g. `C:\dev\spindle`): npm fails from
`\\wsl.localhost\...` paths. If your source lives in WSL, see
[Windows development from WSL](#windows-development-from-wsl).

## Development

```sh
npm ci
npm run tauri -- dev
```

This starts Vite on `http://localhost:1420`, compiles the Rust backend, and opens the app
with hot reload for the frontend. The first compile takes several minutes. `npm run dev`
alone starts only Vite; terminals, persistence, and Git need the Rust backend.

To try it: create a project pointing at a local folder, add an agent, and click **New
session**. For a plain shell, use a custom command such as `powershell.exe` or `/bin/bash`.
If a provider CLI isn't found, set its path in **Settings** (an app launched from the desktop
may not have your terminal's `PATH`).

### Debugging

- **Backend logs** print to the terminal running `tauri dev`. The default level is `info`;
  set `RUST_LOG` for more, e.g. `RUST_LOG=debug` or `RUST_LOG=spindle_lib=trace`.
- **Frontend:** in dev builds, right-click → **Inspect** (or `Ctrl+Shift+I` / `Cmd+Option+I`)
  opens the webview devtools.
- **Isolated data:** the app stores `spindle.sqlite3` in Tauri's per-user app data directory.
  Set `SPINDLE_DATA_DIR` to a scratch directory to run against a clean, throwaway database.
  Configuration persists; running processes and scrollback do not.

### Checks

Run before pushing:

```sh
npm run check
npm run lint
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

### Windows development from WSL

`scripts/win.sh` mirrors a WSL checkout to `C:\Users\<user>\dev\spindle` (or
`$SPINDLE_WIN_DIR`) with `rsync --delete` and runs the command there with the Windows
toolchain. Needs `rsync` in WSL and the Windows prerequisites on the host. Run it from a WSL
shell, not from PowerShell at a `\\wsl.localhost` path:

```bash
bash scripts/win.sh npm ci
bash scripts/win.sh npm run tauri -- dev     # or: npm run tauri -- build
```

Don't edit files in the mirror; they are overwritten on the next sync.

## Building locally

```sh
npm ci
npm run tauri -- build
```

This builds the frontend, compiles an optimized binary, and creates every installer format for
the host OS under `src-tauri/target/release/bundle/`:

| OS | Installers |
| --- | --- |
| Windows | `nsis/*-setup.exe`, `msi/*.msi` |
| macOS | `macos/*.app`, `dmg/*.dmg` |
| Linux | `deb/*.deb`, `rpm/*.rpm`, `appimage/*.AppImage` |

Useful variants:

- `--bundles nsis` (or `deb,appimage`, etc.) builds only those formats.
- `--no-bundle` builds just the executable at `src-tauri/target/release/spindle[.exe]`.

For Linux distribution, build on the oldest distro you want to support; newer glibc
versions can make even an AppImage fail on older systems.

## Releases and versioning

Releases are built by GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml))
when a version tag is pushed. Pushes to `main` alone do not build anything.

Versions follow [semver](https://semver.org/) and live in three files that must agree:

- `src-tauri/tauri.conf.json` (the version the workflow checks and the installers carry)
- `package.json`
- `src-tauri/Cargo.toml`

To cut a release:

1. Bump the version in all three files, then refresh the lockfiles:
   ```sh
   npm install --package-lock-only
   cargo update --manifest-path src-tauri/Cargo.toml -p spindle
   ```
2. Commit, then tag and push:
   ```sh
   git tag v0.2.0
   git push origin main v0.2.0
   ```

The workflow fails immediately if the tag doesn't equal `v` + the `tauri.conf.json` version.
Otherwise it creates a draft release, builds a universal macOS app (`.dmg`, `.app.tar.gz`) and
Windows installers (NSIS `.exe`, `.msi`) in parallel, and publishes the release with notes
generated from commits since the previous tag. If either build fails, the release stays as a
draft; fix the problem, delete the draft and the tag, and tag again.

Builds are **not code-signed**. macOS users must right-click → **Open** the first time (or run
`xattr -cr /Applications/Spindle.app`); Windows SmartScreen will warn on first run.

In a private repository, Actions minutes come from the account's monthly allowance, and macOS
minutes count heavily against it. One release uses a few hundred billable minutes, so release
on tags rather than on every push.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `UNC paths are not supported` / `'tauri' is not recognized` | Windows npm was run from a WSL path. Use `scripts/win.sh` or a local Windows checkout. |
| Node engine errors | Use Node 24.x, then `npm ci`. |
| Missing linker or Windows SDK | Check the C++ workload and MSVC Rust toolchain; try a *Developer PowerShell for VS*. |
| MSI build fails in `light.exe` | Enable the VBSCRIPT optional feature, or build `--bundles nsis`. |
| Missing `webkit2gtk-4.1` | Install the Linux packages above; 4.0 is not a substitute. |
| Port 1420 in use | Stop the other dev server. |
| Windows build can't replace the executable | Close the running app and retry. |
