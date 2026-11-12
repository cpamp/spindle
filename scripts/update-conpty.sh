#!/usr/bin/env bash
# Refresh the bundled ConPTY (conpty.dll + OpenConsole.exe) from Microsoft's NuGet package.
# See src-tauri/vendor/conpty/README.md and docs/decisions.md D67.
#
#   scripts/update-conpty.sh 1.25.260930003
set -euo pipefail

version="${1:?usage: $0 <Microsoft.Windows.Console.ConPTY version>}"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dest="$repo/src-tauri/vendor/conpty"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

curl -fsSL -o "$work/conpty.nupkg" \
  "https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/$version/microsoft.windows.console.conpty.$version.nupkg"
python3 -c "import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])" "$work/conpty.nupkg" "$work/pkg"

# An x64 app ships the x64 conpty.dll and both x64 and arm64 hosts (x64 apps also run on ARM64).
# conpty.dll looks for OpenConsole.exe in an architecture subfolder next to itself.
mkdir -p "$dest/x64" "$dest/arm64"
cp "$work/pkg/runtimes/win-x64/native/conpty.dll" "$dest/conpty.dll"
cp "$work/pkg/build/native/runtimes/x64/OpenConsole.exe" "$dest/x64/OpenConsole.exe"
cp "$work/pkg/build/native/runtimes/arm64/OpenConsole.exe" "$dest/arm64/OpenConsole.exe"

echo "Updated to $version. Record the version and these hashes in $dest/README.md:"
(cd "$dest" && sha256sum conpty.dll x64/OpenConsole.exe arm64/OpenConsole.exe)
