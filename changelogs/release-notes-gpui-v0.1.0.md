First public preview of **ShellFerry Native**: the same SSH terminal and dual-pane SFTP workspace, drawn natively with GPUI instead of a WebView. It installs next to the regular ShellFerry and keeps its own settings and connections; it does not replace or update it. Both use the same `~/.ssh/known_hosts` file, and like the regular app it asks GitHub for new releases when it starts.

## New compared with the regular app
- **Monitor**: CPU, memory, disk, network and the busiest processes of the connected server.
- **History**: search the server's shell history, star commands as favorites, click to fill the prompt (nothing runs until you press Enter).
- **Security check**: a read-only look for signs of intrusion, with a comparison to the previous check. It cannot guarantee that a server is safe.
- **Keyboard shortcuts** that follow your PC's system (Windows, macOS or Linux), changeable in Settings > Keyboard. The status bar shows the active set; click it for the full list.
- **Its own updates**: new Native versions are offered in the app and installed only if their signature is valid. The regular app keeps updating separately.
- Three more themes, one of them light, and a theme picker on first launch.
- Offers to copy your connections from the regular app. Its files are only read. Passkey and 2FA have to be set up again.

## Downloads
| System | File |
|---|---|
| Windows x64 | `setup.exe`, or the portable `.zip` |
| macOS Apple silicon | `macos-arm64.dmg` |
| macOS Intel | `macos-x64.dmg` |
| Linux x64 | `.deb`, or `.tar.gz` |

The packages are not code-signed. Windows SmartScreen and macOS Gatekeeper will warn; on macOS, allow the app under System Settings > Privacy & Security.

## What has been tested
Windows 11 was tested by hand with one real Linux server and a local test server. Not tested there: Windows Hello / passkey unlock, input methods (such as Japanese or Chinese), drag and drop, and the full Security check on a real server (the quick check was). On Linux and Apple silicon Macs the automated tests pass, the app starts and an update installs, but nobody has used it there yet. The Intel Mac build has not been started at all. Reports from those systems are very welcome.

## Known limits
- Inside tmux and other full-screen programs, Shift+Arrow is sent to the program instead of selecting text.
- Cancelling an upload can leave an incomplete file on the server, as in the regular app.
- On Windows, remote files whose names Windows cannot store (for example `a:b`) are refused with a message instead of being renamed.
- Dragging files out of the window does not work on Linux with X11.
- After the network drops without notice, a tab can show "Connected" for a while; the window stays responsive.
- Without a master password, saved passwords are stored unencrypted on disk, as in the regular app.
