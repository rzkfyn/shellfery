Fixes two problems with selecting text in the terminal of **ShellFerry Native**.

## Fixed
- **Shift+click** now extends the selection from the last click, or from where the current selection began, also after scrolling. Before, it started a new selection.
- **Dragging past the top or bottom edge** of the terminal now scrolls while you hold the button, faster the further out you drag. Before, the view stayed where it was.

While a program such as tmux or htop takes the mouse, Shift+click still starts a new selection.

## Updating
Version 0.1.0 offers this update in the app. Your settings and connections stay as they are. The regular ShellFerry app is not affected.

## Downloads
| System | File |
|---|---|
| Windows x64 | `setup.exe`, or the portable `.zip` |
| macOS Apple silicon | `macos-arm64.dmg` |
| macOS Intel | `macos-x64.dmg` |
| Linux x64 | `.deb`, or `.tar.gz` |

The packages are not code-signed. Windows SmartScreen and macOS Gatekeeper will warn; on macOS, allow the app under System Settings > Privacy & Security.

This is still a preview. The known limits are listed in the [v0.1.0 notes](https://github.com/rzkfyn/shellfery/releases/tag/gpui-v0.1.0).
