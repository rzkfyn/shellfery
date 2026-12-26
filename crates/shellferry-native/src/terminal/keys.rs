//! Key presses, pastes and mouse events to the bytes an xterm-compatible terminal expects.

/// Returns `None` for keys that should arrive through the text input path instead (plain
/// printable characters, IME composition, AltGr).
pub fn encode(key: &str, ctrl: bool, alt: bool, shift: bool, app_cursor: bool) -> Option<Vec<u8>> {
    // xterm modifier parameter: 1 + shift + 2*alt + 4*ctrl
    let m = 1 + shift as u8 + 2 * alt as u8 + 4 * ctrl as u8;
    // Arrows, Home, End: CSI X, SS3 X in application cursor mode, CSI 1;m X with modifiers.
    let cursor = |c: char| {
        if m > 1 {
            format!("\x1b[1;{m}{c}")
        } else if app_cursor {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        }
    };
    let tilde = |n: u8| {
        if m > 1 {
            format!("\x1b[{n};{m}~")
        } else {
            format!("\x1b[{n}~")
        }
    };
    let ss3 = |c: char| {
        if m > 1 {
            format!("\x1b[1;{m}{c}")
        } else {
            format!("\x1bO{c}")
        }
    };
    let prefix_alt = |s: &str| {
        if alt {
            format!("\x1b{s}")
        } else {
            s.to_string()
        }
    };

    let out = match key {
        "up" => cursor('A'),
        "down" => cursor('B'),
        "right" => cursor('C'),
        "left" => cursor('D'),
        "home" => cursor('H'),
        "end" => cursor('F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => ss3('P'),
        "f2" => ss3('Q'),
        "f3" => ss3('R'),
        "f4" => ss3('S'),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        "enter" => prefix_alt("\r"),
        "escape" => prefix_alt("\x1b"),
        "backspace" => prefix_alt(if ctrl { "\x08" } else { "\x7f" }),
        "tab" if shift => "\x1b[Z".to_string(),
        "tab" => prefix_alt("\t"),
        "space" if ctrl => "\0".to_string(),
        // Ctrl+Alt is AltGr on Windows: leave it to text input.
        _ if ctrl && alt => return None,
        _ if ctrl && key.len() == 1 => {
            let code = match key.as_bytes()[0] {
                c @ b'a'..=b'z' => c - b'a' + 1,
                b'[' => 27,
                b'\\' => 28,
                b']' => 29,
                b'/' => 31,
                _ => return None,
            };
            return Some(vec![code]);
        }
        _ if alt && key.len() == 1 => {
            let k = if shift {
                key.to_ascii_uppercase()
            } else {
                key.to_string()
            };
            format!("\x1b{k}")
        }
        _ => return None,
    };
    Some(out.into_bytes())
}

/// Text to send for a paste. Newlines become CR; bracketed mode wraps it and strips ESC so the
/// text cannot break out of the bracket.
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let clean = text.replace('\x1b', "");
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        text.into_bytes()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum MouseCoding {
    Sgr,
    Utf8,
    Normal,
}

pub const RELEASE: u8 = 3;
pub const MOTION: u8 = 32;
pub const WHEEL_UP: u8 = 64;
pub const WHEEL_DOWN: u8 = 65;

/// A mouse report. `button` is 0 left, 1 middle, 2 right or `RELEASE`/`WHEEL_*`, plus `MOTION`
/// and the modifier bits (shift 4, alt 8, ctrl 16). `release` only matters to SGR, which keeps
/// the button number.
pub fn mouse(
    coding: MouseCoding,
    button: u8,
    release: bool,
    col: usize,
    row: usize,
) -> Option<Vec<u8>> {
    let (x, y) = (col + 1, row + 1);
    if let MouseCoding::Sgr = coding {
        let end = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{button};{x};{y}{end}").into_bytes());
    }
    let button = if release {
        button & !3 | RELEASE
    } else {
        button
    };
    let mut out = b"\x1b[M".to_vec();
    out.push(32 + button);
    for v in [x, y] {
        let v = 32 + v as u32;
        match coding {
            MouseCoding::Utf8 => {
                let c = char::from_u32(v).filter(|_| v < 2048)?;
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            }
            // The position does not fit in one byte: say nothing rather than something wrong.
            _ => out.push(u8::try_from(v).ok()?),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{encode, mouse, paste, MouseCoding};

    fn k(key: &str, ctrl: bool, alt: bool, shift: bool, app: bool) -> Option<String> {
        encode(key, ctrl, alt, shift, app).map(|v| String::from_utf8(v).unwrap())
    }

    #[test]
    fn cursor_keys_follow_mode_and_modifiers() {
        assert_eq!(k("up", false, false, false, false).unwrap(), "\x1b[A");
        assert_eq!(k("up", false, false, false, true).unwrap(), "\x1bOA");
        assert_eq!(k("left", true, false, false, true).unwrap(), "\x1b[1;5D");
        assert_eq!(k("delete", false, false, true, false).unwrap(), "\x1b[3;2~");
    }

    #[test]
    fn control_alt_and_plain() {
        assert_eq!(k("c", true, false, false, false).unwrap(), "\x03");
        assert_eq!(k("tab", false, false, true, false).unwrap(), "\x1b[Z");
        assert_eq!(k("b", false, true, false, false).unwrap(), "\x1bb");
        assert_eq!(k("backspace", false, false, false, false).unwrap(), "\x7f");
        assert_eq!(k("a", false, false, false, false), None);
        assert_eq!(k("q", true, true, false, false), None); // AltGr
    }

    #[test]
    fn paste_cannot_escape_bracket() {
        assert_eq!(paste("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(paste("x\x1b[201~y", true), b"\x1b[200~x[201~y\x1b[201~");
    }

    #[test]
    fn mouse_reports() {
        let report = |coding, button, release| mouse(coding, button, release, 4, 9).unwrap();
        assert_eq!(report(MouseCoding::Sgr, 0, false), b"\x1b[<0;5;10M");
        assert_eq!(report(MouseCoding::Sgr, 2, true), b"\x1b[<2;5;10m");
        assert_eq!(report(MouseCoding::Normal, 0, false), b"\x1b[M %*");
        assert_eq!(report(MouseCoding::Normal, 0, true), b"\x1b[M#%*");
        assert_eq!(mouse(MouseCoding::Normal, 0, false, 300, 0), None);
    }
}
