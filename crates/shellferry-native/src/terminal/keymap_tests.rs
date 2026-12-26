use gpui_kit::Keystroke;

use super::{display, lookup, resolve, Action, Command, Motion, Preset, State, Zoom, SHORTCUTS};

const PROMPT: State = State {
    full_screen: false,
    has_selection: false,
    original_keys: false,
    app_cursor: false,
    option_as_alt: false,
};
const APP: State = State {
    full_screen: true,
    ..PROMPT
};

fn press(preset: Preset, chord: &'static str, state: State) -> Action {
    resolve(preset, &Keystroke::parse(chord).unwrap(), state)
}

fn sent(bytes: &str) -> Action {
    Action::Send(bytes.as_bytes().to_vec())
}

#[test]
fn every_chord_parses_and_means_one_thing() {
    for preset in Preset::ALL {
        for shortcut in SHORTCUTS {
            for chord in shortcut.chords(preset) {
                let pressed = Keystroke::parse(chord).unwrap();
                assert_eq!(lookup(preset, &pressed), Some(shortcut.command), "{chord}");
            }
        }
    }
}

#[test]
fn each_preset_maps_its_own_keys() {
    use Preset::{Linux, Mac, Windows};
    for preset in [Windows, Linux] {
        assert_eq!(
            press(preset, "ctrl-shift-left", PROMPT),
            Action::Select(Motion::WordLeft)
        );
        assert_eq!(
            press(preset, "ctrl-shift-up", PROMPT),
            Action::Select(Motion::Up)
        );
        assert_eq!(
            press(preset, "shift-end", PROMPT),
            Action::Select(Motion::RowEnd)
        );
        assert_eq!(press(preset, "ctrl-insert", PROMPT), Action::Copy);
        assert_eq!(press(preset, "shift-insert", PROMPT), Action::Paste);
        assert_eq!(press(preset, "ctrl-shift-a", PROMPT), Action::SelectAll);
        assert_eq!(press(preset, "ctrl-shift-f", PROMPT), Action::Find);
        assert_eq!(press(preset, "ctrl--", PROMPT), Action::Zoom(Zoom::Out));
        assert_eq!(
            press(preset, "ctrl-shift-+", PROMPT),
            Action::Zoom(Zoom::In)
        );
        assert_eq!(press(preset, "ctrl-left", PROMPT), sent("\x1bb"));
        assert_eq!(press(preset, "ctrl-right", PROMPT), sent("\x1bf"));
        assert_eq!(press(preset, "home", PROMPT), sent("\x1b[H"));
        assert_eq!(press(preset, "ctrl-backspace", PROMPT), sent("\x1b\x7f"));
        assert_eq!(press(preset, "ctrl-delete", PROMPT), sent("\x1bd"));
        assert_eq!(press(preset, "shift-pageup", PROMPT), Action::PageUp);
        assert_eq!(press(preset, "alt-b", PROMPT), sent("\x1bb"));
    }
    assert_eq!(press(Windows, "ctrl-v", PROMPT), Action::Paste);
    assert_eq!(press(Windows, "ctrl-f", PROMPT), Action::Find);
    assert_eq!(press(Linux, "ctrl-v", PROMPT), sent("\x16"));
    assert_eq!(press(Linux, "ctrl-f", PROMPT), sent("\x06"));

    assert_eq!(
        press(Mac, "alt-shift-right", PROMPT),
        Action::Select(Motion::WordRight)
    );
    assert_eq!(
        press(Mac, "cmd-shift-left", PROMPT),
        Action::Select(Motion::RowStart)
    );
    assert_eq!(
        press(Mac, "shift-home", PROMPT),
        Action::Select(Motion::RowStart)
    );
    assert_eq!(press(Mac, "cmd-c", PROMPT), Action::Copy);
    assert_eq!(press(Mac, "cmd-v", PROMPT), Action::Paste);
    assert_eq!(press(Mac, "cmd-a", PROMPT), Action::SelectAll);
    assert_eq!(press(Mac, "cmd-f", PROMPT), Action::Find);
    assert_eq!(press(Mac, "cmd-0", PROMPT), Action::Zoom(Zoom::Reset));
    assert_eq!(press(Mac, "ctrl-v", PROMPT), sent("\x16"));
    assert_eq!(press(Mac, "ctrl-f", PROMPT), sent("\x06"));
    assert_eq!(press(Mac, "alt-left", PROMPT), sent("\x1bb"));
    assert_eq!(press(Mac, "cmd-left", PROMPT), sent("\x01"));
    assert_eq!(press(Mac, "cmd-right", PROMPT), sent("\x05"));
    assert_eq!(press(Mac, "cmd-backspace", PROMPT), sent("\x15"));
    assert_eq!(press(Mac, "alt-backspace", PROMPT), sent("\x1b\x7f"));
    assert_eq!(press(Mac, "alt-delete", PROMPT), sent("\x1bd"));
    assert_eq!(press(Mac, "cmd-k", PROMPT), Action::Ignore);
}

#[test]
fn ctrl_c_copies_only_on_windows_with_a_selection() {
    let selected = State {
        has_selection: true,
        ..PROMPT
    };
    assert_eq!(press(Preset::Windows, "ctrl-c", PROMPT), sent("\x03"));
    assert_eq!(press(Preset::Windows, "ctrl-c", selected), Action::Copy);
    for preset in [Preset::Linux, Preset::Mac] {
        assert_eq!(press(preset, "ctrl-c", PROMPT), sent("\x03"));
        assert_eq!(press(preset, "ctrl-c", selected), sent("\x03"));
    }
}

#[test]
fn full_screen_apps_get_the_editing_keys() {
    use Preset::{Mac, Windows};
    for (chord, bytes) in [
        ("shift-left", "\x1b[1;2D"),
        ("ctrl-shift-right", "\x1b[1;6C"),
        ("shift-home", "\x1b[1;2H"),
        ("ctrl-left", "\x1b[1;5D"),
        ("ctrl-backspace", "\x08"),
        ("ctrl-delete", "\x1b[3;5~"),
        ("ctrl-f", "\x06"),
    ] {
        assert_eq!(press(Windows, chord, APP), sent(bytes), "{chord}");
    }
    for (chord, bytes) in [
        ("alt-shift-left", "\x1b[1;4D"),
        ("cmd-shift-right", "\x1b[1;2F"),
        ("alt-left", "\x1b[1;3D"),
        ("cmd-left", "\x1b[H"),
        ("alt-backspace", "\x1b\x7f"),
        ("alt-delete", "\x1b[3;3~"),
        ("cmd-backspace", "\x7f"),
    ] {
        assert_eq!(press(Mac, chord, APP), sent(bytes), "{chord}");
    }
    assert_eq!(press(Windows, "ctrl-shift-f", APP), Action::Find);
    assert_eq!(press(Windows, "ctrl-v", APP), Action::Paste);
    assert_eq!(press(Windows, "shift-pageup", APP), Action::PageUp);
    assert_eq!(press(Windows, "ctrl-0", APP), Action::Zoom(Zoom::Reset));
}

#[test]
fn original_key_codes_at_the_prompt() {
    let original = State {
        original_keys: true,
        ..PROMPT
    };
    assert_eq!(
        press(Preset::Linux, "ctrl-left", original),
        sent("\x1b[1;5D")
    );
    assert_eq!(
        press(Preset::Linux, "ctrl-delete", original),
        sent("\x1b[3;5~")
    );
    assert_eq!(press(Preset::Mac, "cmd-right", original), sent("\x1b[F"));
    // Selection is not one of those keys.
    assert_eq!(
        press(Preset::Linux, "ctrl-shift-left", original),
        Action::Select(Motion::WordLeft)
    );
}

#[test]
fn option_types_characters_unless_it_is_alt() {
    assert_eq!(press(Preset::Mac, "alt-b", PROMPT), Action::Text);
    let alt = State {
        option_as_alt: true,
        ..PROMPT
    };
    assert_eq!(press(Preset::Mac, "alt-b", alt), sent("\x1bb"));
}

#[test]
fn chords_read_like_keyboards() {
    assert_eq!(display("ctrl-shift-c", Preset::Windows), "Ctrl+Shift+C");
    assert_eq!(display("alt-backspace", Preset::Mac), "Option+Delete");
    assert_eq!(display("ctrl--", Preset::Linux), "Ctrl+-");
    assert!(matches!(SHORTCUTS[0].command, Command::Select(_)));
}

#[test]
fn every_keymap_opens_the_shortcuts_dialog() {
    for (preset, chords) in [
        (
            Preset::Windows,
            &["ctrl-shift-/", "ctrl-?", "ctrl-shift-?"][..],
        ),
        (
            Preset::Linux,
            &["ctrl-shift-/", "ctrl-?", "ctrl-shift-?"][..],
        ),
        (Preset::Mac, &["cmd-/"][..]),
    ] {
        for &chord in chords {
            let pressed = Keystroke::parse(chord).unwrap();
            assert_eq!(
                lookup(preset, &pressed),
                Some(Command::Shortcuts),
                "{chord}"
            );
        }
        // Programs in the terminal use these.
        for chord in ["f1", "ctrl-/", "?", "shift-?"] {
            let pressed = Keystroke::parse(chord).unwrap();
            assert_eq!(lookup(preset, &pressed), None, "{chord}");
        }
    }
}

#[test]
fn no_two_actions_of_a_keymap_share_a_key() {
    for preset in Preset::ALL {
        let mut taken = Vec::new();
        for chord in SHORTCUTS.iter().flat_map(|s| s.chords(preset)) {
            let pressed = Keystroke::parse(chord).unwrap();
            assert!(!taken.contains(&pressed), "{chord} on {preset:?}");
            taken.push(pressed);
        }
    }
}

#[test]
fn files_shortcuts_parse_and_share_no_key() {
    let mut taken: Vec<(Keystroke, &str)> = Vec::new();
    for &(label, chords) in crate::files::FILE_SHORTCUTS {
        for chord in chords.split_whitespace() {
            let pressed = Keystroke::parse(chord).unwrap();
            // The editor is a view of its own.
            let editor = label.starts_with("Editor:");
            let clash = taken
                .iter()
                .any(|(k, other)| *k == pressed && other.starts_with("Editor:") == editor);
            assert!(!clash, "{chord}: {label}");
            taken.push((pressed, label));
        }
    }
}
