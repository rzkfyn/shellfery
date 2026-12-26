# ShellFerry v0.8.8 Release Notes

ShellFerry v0.8.8 makes reconnecting reliable, fixes text selection with the keyboard, and makes SFTP downloads safer.

---

## What's New

### 1. Reconnecting
- **Fixed**: When the server closed every new connection at once, the app logged in again every second without end. It now stops after five attempts with growing waits.
- **Fixed**: Clicking "Retry Now" while the server or VPN was still down ended the automatic attempts. They now go on.

### 2. Terminal
- **Fixed**: Ctrl+Shift+Arrow (Option+Shift+Arrow on macOS) typed stray letters such as `D` at the prompt. It now selects whole words, and Shift+Home/End selects to the ends of the row.
- **Fixed**: Shells that ask the terminal something at login, such as fish, waited about two seconds and showed a warning.

### 3. SFTP
- **Security**: On Windows, a server could use specially made file names to have a folder download write outside the chosen folder. Names that Windows cannot store are now refused with a message.
- **Fixed**: A cancelled or failed download no longer damages a local file that it was going to replace.

### 4. Updates
- **Changed**: The changelog lists only releases of this app. ShellFerry Native, a separate preview app without a WebView, is released in the same repository with its own updates.
