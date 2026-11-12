# Bundled ConPTY

`conpty.dll` and `OpenConsole.exe` from Microsoft's
[`Microsoft.Windows.Console.ConPTY`](https://www.nuget.org/packages/Microsoft.Windows.Console.ConPTY)
NuGet package (built from [microsoft/terminal](https://github.com/microsoft/terminal), MIT; see
`LICENSE`).

portable-pty loads a `conpty.dll` found next to the executable in preference to the one built
into Windows. Windows 10's built-in ConPTY doesn't forward bracketed-paste mode, so multi-line
pastes reach the program as separate Enter presses. See docs/decisions.md D67.

`tauri.windows.conf.json` installs these next to the app executable:

| Installed path           | Source                                                      |
| ------------------------ | ----------------------------------------------------------- |
| `conpty.dll`             | `runtimes/win-x64/native/conpty.dll`                        |
| `x64/OpenConsole.exe`    | `build/native/runtimes/x64/OpenConsole.exe`                 |
| `arm64/OpenConsole.exe`  | `build/native/runtimes/arm64/OpenConsole.exe`               |

`conpty.dll` looks for `OpenConsole.exe` in the subfolder for the machine's architecture. If it
isn't found, it falls back to the built-in console host.

**Version:** 1.25.260930003

| File                    | SHA-256                                                            |
| ----------------------- | ------------------------------------------------------------------ |
| `conpty.dll`            | `feeef341d891643c62d30b6b07800bc70f0bc148f44cb8c3bee84aa557ae805a` |
| `x64/OpenConsole.exe`   | `3d66b23d0a71bb8eed2b77edc8b9df9bf54ce6c8fb74c863a30e760997f80586` |
| `arm64/OpenConsole.exe` | `4313825a3ba634d113cc6ed3bc8ce735e3c19d360cecd985794787479469f91f` |

To update: `scripts/update-conpty.sh <version>`, then update the version and hashes above.
