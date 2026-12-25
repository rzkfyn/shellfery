//! Puts a history command on the terminal's prompt without running it.

use alacritty_terminal::term::TermMode;
use gpui_kit::*;
use shellferry_core::ssh;

use crate::common::settings::ViewMode;
use crate::common::state::{self, Status};
use crate::terminal::keys;
use crate::terminal::sessions::{self, Terminals};

#[derive(Debug, PartialEq)]
pub enum Fill {
    /// Bytes for the shell. They never end a line.
    Send(Vec<u8>),
    /// Several lines and no bracketed paste: typing them would run them.
    Copy(String),
}

pub fn plan(command: &str, bracketed: bool) -> Fill {
    // A Tab would start completion; other control characters act on the shell.
    let clean: String = command
        .trim_end()
        .replace('\t', " ")
        .chars()
        .filter(|&c| c == '\n' || !c.is_control())
        .collect();
    let clean = clean.trim_end().to_string();
    if !clean.contains('\n') {
        Fill::Send(clean.into_bytes())
    } else if bracketed {
        Fill::Send(keys::paste(&clean, true))
    } else {
        Fill::Copy(clean)
    }
}

/// `Ok(Some(..))` is something to tell the user.
pub fn fill(
    command: &str,
    window: &mut Window,
    cx: &mut App,
) -> Result<Option<&'static str>, &'static str> {
    let session = state::read(cx)
        .active_session()
        .filter(|s| s.status == Status::Connected)
        .ok_or("Not connected.")?;
    let id = session.id().to_string();
    let bracketed = sessions::emulator(&id, cx)
        .is_some_and(|e| e.lock().term.mode().contains(TermMode::BRACKETED_PASTE));
    let note = match plan(command, bracketed) {
        Fill::Send(bytes) => {
            ssh::write_ssh(&state::core(cx).sessions, &id, &bytes).map_err(|_| "Not connected.")?;
            None
        }
        Fill::Copy(text) => {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            Some("Several lines: copied to the clipboard instead of typing them.")
        }
    };
    // Show the prompt that was filled and give it the keyboard.
    if state::read(cx).view == ViewMode::Sftp {
        state::update(cx, |s| s.view = ViewMode::Split);
    }
    if let Some(focus) = cx.try_global::<Terminals>().and_then(|t| t.focus.clone()) {
        window.focus(&focus, cx);
    }
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::{plan, Fill};

    #[test]
    fn filling_never_presses_enter() {
        assert_eq!(plan("ls\t-l\x1b\r\n", false), Fill::Send(b"ls -l".to_vec()));
        assert_eq!(plan("a\nb", false), Fill::Copy("a\nb".into()));
        assert_eq!(
            plan("a\nb\n", true),
            Fill::Send(b"\x1b[200~a\rb\x1b[201~".to_vec())
        );
    }
}
