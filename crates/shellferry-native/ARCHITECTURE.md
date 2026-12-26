# ShellFerry Native

The same screens as the Tauri app, drawn with GPUI. Both use `../shellferry-core`.

## Who owns what (under `src/`)

| Folder | Owner | Views the window already mounts |
| --- | --- | --- |
| `terminal/` | terminal view, find, context menu, Commands menu, History | `TerminalPane`, `HistoryPanel`, `open_output` |
| `files/` | trees, file panes, transfers, bookmarks, editor | `FilesPane` |
| `shell/` | dashboard, header, tabs, status bar, connection forms, settings, import, themes, first-launch picker | `Header`, `StatusBar`, `Dashboard` |
| `security/` | vault, TOTP, app lock, biometrics, Monitor, Security tab | `MonitorPanel`, `SecurityPanel`, `LockScreen` |
| `common/` | state, settings, theme, jobs, events, window layout | shared: change only when a feature cannot work without it |

Keep those names and their `new(window, cx)`; replace the bodies, split into files as you like.
Add dependencies only when needed, and list every `Cargo.toml` addition in your report:
`Cargo.toml` and `Cargo.lock` are the one place owners collide. Icons come from the full Lucide
set (`gpui_kit::assets::IconName`).

## State

`state::read(cx)` / `state::update(cx, |s| ..)`: sessions, active session, view mode, side panel.
A view that draws them observes: `cx.observe(&state::entity(cx), |_, _, cx| cx.notify())`.
Open or close a panel by setting `s.panel`. Connect and reconnect with `state::connect`,
close with `state::disconnect`. `state::core(cx)` gives the `SessionManager` and `VaultState`.

## Saved connections

`connections::read(cx)` holds the list, loading, error and vault status; observe
`connections::entity(cx)`. `load`, `save`, `remove`, `duplicate`, `unlock`, `lock`, `status` run
on one writer thread. To edit a profile, clone it from `read(cx)`, change it and `save` at once;
open sessions of that profile (`Session::saved_id`, set by `Session::from_saved`) follow. After
changing the vault yourself (inside `jobs::locked`), call `connections::load`.

## Reconnect

A dropped session retries five times (1, 2, 4, 8, 16 s), writing notices to its terminal.
`state::reconnect(id, cx)` is the Reconnect button; `state::disconnect` cancels. To restore
something after a reconnect (the SFTP folder), watch the status return to `Connected`.

## Security view, rail and side panels

`Panel::Security` fills the main area and the header shows a closable tab. Monitor and History are
268 px side panels that overlay the workspace below 1080 px. `AppState::security_badge` puts a
count on the rail. `LockScreen` must take focus and trap Tab, or keys still reach what it covers.

## Keyboard focus

gpui-kit's `Button` is focusable and draws its ring by itself. For a clickable `div`, wrap it:
`theme::focusable(div().id(..)).on_click(..)`.

## Background job

Network, disk and terminal parsing never run on the UI thread.

```rust
let core = state::core(cx);
jobs::run(window, cx,
    move || sftp::list_sftp_dir(&core.sessions, &id, &path, 0, 100),
    |view, result, _window, cx| { view.show(result); cx.notify(); });
```

Wrap anything that rewrites the vault, profiles or TOTP file in `jobs::locked(..)`.
`ssh::write_ssh`, `ssh::resize_pty` and `disconnect` only queue, so call them directly.

## Events

Pass `events::sink(cx)` to core calls that report (transfers), then subscribe:

```rust
cx.subscribe(&events::hub(cx), |view, _, event: &AppEvent, cx| ..).detach();
```

Terminal output does not travel as events. `terminal::open_output` returns the handler that runs
on the SSH reader thread; parse there. The UI gets one `AppEvent::Output(id)` and no more until
`events::output_drawn(id, cx)`, so redraws stay at one per frame. Watch a remote file with
`sftp::watch_remote_file` and its own callback.

## Dialogs, menus, splitters

Use gpui-kit's: `window.open_dialog(cx, |dialog, _, _| ..)` and `open_alert_dialog`
(`component::WindowExt`), `element.context_menu(..)` (`component::menu::ContextMenuExt`),
`h_resizable` / `v_resizable`, or `resize_handle` (`component::resizable`, see `common/layout.rs`).

## Theme

Colours come from `theme::current(cx)` (`ui`, `terminal`) and the constants in `theme.rs`.
`theme::set(id, cx)` switches and saves. gpui-component widgets follow.

## Add a setting

Add the field and its default to `Settings` in `common/settings.rs` (JSON names are camelCase, as
in the web app). Read with `settings::get(cx)`, change with `settings::update(cx, |s| ..)`.

## Check a build

Rust 1.101.0 is pinned here only. On Windows use PowerShell (the OpenSSL build needs it):

```sh
cd crates/shellferry-native
cargo check --all-targets
```

`use gpui_kit::*` brings in GPUI's own `test` macro: in test modules import names one by one.

## Keep apart from the Tauri app

- `paths::set_identifier` is the first call in `main`; the id differs from the Tauri one.
- Never call `migrate::run()`: it moves the old app's files into the caller's folder.
- The web app caches remote files under `~/.openterm/openterm-remote-cache`. Use a different
  folder for native edit and drag-out copies.
- The core saves unknown host keys to `~/.ssh/known_hosts` without asking, as the Tauri app does.

## The shell (`shell/`)

- Settings keeps one mount point each for the security owner in `shell/settings_dialog/security.rs`:
  `vault_controls`, `biometric_controls` and `totp_controls`, each `fn(&mut Window, &mut App) -> Div`.
  Replace the body; the section around it stays.
- `shell::set_locked(true, window, cx)` when the app locks: it closes every dialog and keeps the
  shell's shortcuts and first-launch dialogs off until unlocked.
- `shell::dialogs::{confirm, prompt}` are the app's `ConfirmModal` and `PromptModal`.
- Theme colours that must follow a light theme come from `theme::current(cx).ui` (`text`,
  `text_dim`, `text_muted`, `accent`, `primary`, `success`, `warning`, `danger`). The constants of
  the same names in `theme.rs` are the dark-theme values.
- The first launch opens one dialog at a time (`shell/first_launch.rs`): theme picker, the offer
  to copy the Tauri app's connections. The React sizes live in `shell/widgets.rs`: `button`,
  `icon_button`, `input`, `on_off`.
- Packaging files are in `packaging/`; the version shown and packaged is `Cargo.toml`'s.

## Updates and releases

`shell/update.rs` lists the `gpui-v*` releases; `shell/self_update/` installs one (Windows setup
install, macOS `.app`, Linux `.tar.gz`; other installs get the release page). A package is taken
only with a `.sig` from `tauri signer` that matches `packaging/updater.pub` and names that file, so
package names in `native.yml` and `self_update/package.rs` must stay the same.

To release, set the version in `Cargo.toml` and push the tag `gpui-v<version>`: CI drafts a
pre-release with signed packages. Publish it by hand, never as "Latest" (that is the Tauri app's).

The `update-test` feature lets environment variables point the updater at a server on 127.0.0.1,
for `packaging/update-e2e.ts` in CI. Never package a build that has it.
