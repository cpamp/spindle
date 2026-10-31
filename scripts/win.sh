#!/usr/bin/env bash
# Development helper for working from WSL: mirror the source tree to a Windows folder and run a
# command there with the Windows toolchain (see docs/decisions.md D12).
#
#   scripts/win.sh                      # sync only
#   scripts/win.sh npm ci               # sync, then run in the Windows copy
#   scripts/win.sh "cd src-tauri && cargo test"
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
win_home="$(cd /mnt/c && cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')"
win_dir="${AO_WIN_DIR:-$win_home\\dev\\agent-organizer}"
dest="$(wslpath -u "$win_dir")"

mkdir -p "$dest"
rsync -a --delete \
  --exclude node_modules/ --exclude dist/ --exclude src-tauri/target/ --exclude src-tauri/gen/ \
  "$repo/" "$dest/"

if [ "$#" -gt 0 ]; then
  cd "$dest"
  exec cmd.exe /d /c "$*"
fi
