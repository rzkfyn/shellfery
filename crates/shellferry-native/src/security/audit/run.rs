//! Runs one check on the server. Blocking; call from its own thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use shellferry_core::session::SessionManager;

use super::store::Saved;
use crate::security::remote::{script, Exec, Lines};

const PREFLIGHT: &str = include_str!("preflight.sh");
const PROBE: &str = include_str!("probe.sh");
const LIMIT: Duration = Duration::from_secs(15 * 60);
const CANCELLED: &str = "Cancelled";
/// The probe under a typed password. The preflight does not try sudo for every account, so sudo
/// may not ask for that password at all: whatever it leaves on stdin, up to `@go`, is thrown away
/// and never run.
const SUDO_PROBE: &str =
    r#"sudo -k -S -p '' sh -c 'while IFS= read -r l && [ "$l" != @go ]; do :; done; exec sh -s'"#;

pub enum Update {
    Step(String),
    Warning(String),
    /// Answer on the sender; dropping it cancels the check.
    Password {
        wrong: bool,
        reply: Sender<String>,
    },
    Done(Result<Box<Saved>, String>),
}

/// `os` is empty where there is no POSIX shell to say it.
fn supported(os: &str, uid: &str) -> Result<(), String> {
    if os == "Linux" && !uid.is_empty() {
        Ok(())
    } else {
        Err("This server is not supported. Security checks need Linux.".into())
    }
}

/// Reads until the script ends or `line` returns false.
fn collect(
    exec: &mut Exec,
    cancel: &AtomicBool,
    deadline: Instant,
    mut line: impl FnMut(String) -> bool,
) -> Result<(), String> {
    let mut lines = Lines::default();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        if Instant::now() > deadline {
            return Err("The check took too long and was stopped".into());
        }
        let open = exec.poll(&mut lines)?;
        for text in lines.take() {
            if !line(text) {
                return Ok(());
            }
        }
        if !open {
            return Ok(());
        }
    }
}

fn wait_for(answer: Receiver<String>, cancel: &AtomicBool) -> Result<String, String> {
    loop {
        match answer.recv_timeout(Duration::from_millis(100)) {
            Ok(password) if !cancel.load(Ordering::SeqCst) => return Ok(password),
            Err(RecvTimeoutError::Timeout) if !cancel.load(Ordering::SeqCst) => {}
            _ => return Err(CANCELLED.into()),
        }
    }
}

/// Overwrites the password before its memory is freed.
fn wipe(password: String) {
    let mut bytes = password.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

/// The password, checked against sudo. It only ever travels on stdin.
fn ask_password(
    sessions: &SessionManager,
    id: &str,
    cancel: &AtomicBool,
    send: &impl Fn(Update),
) -> Result<String, String> {
    let mut wrong = false;
    loop {
        let (reply, answer) = channel();
        send(Update::Password { wrong, reply });
        let password = wait_for(answer, cancel)?;
        let mut exec = Exec::open(sessions, id, "sudo -k -S -p '' true")?;
        exec.send(password.as_bytes())?;
        exec.send(b"\n")?;
        exec.send_eof()?;
        collect(
            &mut exec,
            cancel,
            Instant::now() + Duration::from_secs(60),
            |_| true,
        )?;
        if exec.finish()? == 0 {
            return Ok(password);
        }
        wipe(password);
        wrong = true;
    }
}

pub fn check(
    sessions: &SessionManager,
    id: &str,
    server: String,
    full: bool,
    cancel: &AtomicBool,
    send: &impl Fn(Update),
) -> Result<Saved, String> {
    let started = Instant::now();
    let mut facts = Vec::new();
    let mut exec = Exec::open(sessions, id, "sh -s")?;
    exec.send(&script(PREFLIGHT))?;
    collect(&mut exec, cancel, started + Duration::from_secs(60), |l| {
        facts.push(l);
        true
    })?;
    exec.finish()?;
    let value = |key: &str| {
        facts
            .iter()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
            .unwrap_or_default()
            .to_string()
    };
    let (uid, sudo) = (value("uid"), value("sudo"));
    supported(&value("os"), &uid)?;
    let root = uid == "0";

    let mut password = None;
    let command = if root || !full {
        "sh -s"
    } else {
        match sudo.as_str() {
            "open" => "sudo -n sh -s",
            "ask" => {
                password = Some(ask_password(sessions, id, cancel, send)?);
                SUDO_PROBE
            }
            _ => return Err("sudo is not available here. Run the quick check.".into()),
        }
    };

    let mut exec = Exec::open(sessions, id, command)?;
    if let Some(password) = password {
        exec.send(password.as_bytes())?;
        exec.send(b"\n@go\n")?;
        wipe(password);
    }
    let mode = if full { "MODE=full\n" } else { "MODE=quick\n" };
    exec.send(mode.as_bytes())?;
    exec.send(&script(PROBE))?;

    let (mut lines, mut began, mut ended) = (Vec::new(), false, false);
    collect(&mut exec, cancel, started + LIMIT, |l| {
        if l == "@start" {
            began = true;
        } else if l == "@end" {
            ended = true;
        } else if let Some(step) = l.strip_prefix("S\t") {
            send(Update::Step(step.to_string()));
        } else {
            lines.push(l);
        }
        !ended
    })?;
    if !began || !ended {
        return Err("The check stopped before it finished".into());
    }
    // The report is complete; how the channel closes no longer matters.
    let _ = exec.finish();

    let client_ip = value("conn")
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string();
    Ok(Saved {
        server,
        took_secs: started.elapsed().as_secs(),
        full,
        complete: root || full,
        client_ip,
        nopasswd_user: (!root && sudo == "open").then(|| value("user")),
        lines,
        ..Saved::default()
    })
}

#[cfg(test)]
mod tests {
    use super::supported;

    #[test]
    fn only_linux_is_checked() {
        assert!(supported("Linux", "1000").is_ok());
        for (os, uid) in [
            ("FreeBSD", ""),
            ("Darwin", ""),
            ("", ""),
            ("MINGW64_NT", ""),
        ] {
            assert!(supported(os, uid).unwrap_err().contains("not supported"));
        }
    }
}
