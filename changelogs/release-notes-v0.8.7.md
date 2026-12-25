# ShellFerry v0.8.7 Release Notes

ShellFerry v0.8.7 fixes the "Not Responding" freezes after a dropped VPN and during SFTP uploads, and tidies the interface.

---

## What's New

### 1. No More Freezes
- **Fixed**: The app froze after a VPN or network drop and had to be restarted. Network, disk and vault work no longer runs on the window's thread, and stalled connections now time out.
- **Fixed**: The app froze while uploading files over SFTP (#51). Transfers use their own SFTP channels, so you can keep browsing while they run.
- **Fixed**: A late event from an old connection could interrupt a reconnect that had just started.

### 2. File Manager
- **Fixed**: With several sessions open, the remote pane could show files from another server, for example when both were at `/root`.
- **Fixed**: Edits made in an external editor were not synced back to the server. If you edited server files this way in an earlier version, check that your changes arrived.
- **Fixed**: "New file" no longer touches an existing file with the same name, and copying a file onto itself no longer empties it.
- **Changed**: Folder transfers continue past files that fail and report how many failed.

### 3. Security
- **Fixed**: With only biometric unlock set up and no authenticator or backup codes, the lock screen accepted any code.
- **Fixed**: A wrong vault recovery key no longer uses up a backup code.
- **Changed**: Vault and settings files are replaced atomically, and a damaged file is reported instead of being overwritten.
- **Changed**: Crash reports are sent only after you accept the privacy notice, and known server addresses are removed from them.

### 4. Interface
- **Improved**: Dialogs, settings, the lock screen and the file panes have better contrast, keyboard support and small-window layouts.
- **Fixed**: Accented characters and symbols in terminal output no longer break when they are split between network packets.
