//! Puts a verified package in place of the running app and starts the new version.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use super::package::Install;

/// Tells the new process to wait for this one to let go of the single-instance lock.
pub const AFTER_UPDATE: &str = "--after-update";
/// The same, after an update that did not happen.
pub const UPDATE_FAILED: &str = "--update-failed";
/// `--apply-update <setup> <installed exe>`: the Windows helper.
pub const APPLY_UPDATE: &str = "--apply-update";

fn run(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{name} failed ({status}).")),
        Err(e) => Err(format!("Could not run {name}: {e}")),
    }
}

fn spawn(command: &mut Command) -> Result<(), String> {
    command
        .spawn()
        .map(drop)
        .map_err(|e| format!("Could not start the new version: {e}"))
}

/// Renames `new` over the folder `current`, putting `current` back if that fails.
fn swap(new: &Path, current: &Path, old: &Path) -> std::io::Result<()> {
    fs::rename(current, old)?;
    if let Err(error) = fs::rename(new, current) {
        fs::rename(old, current)?;
        return Err(error);
    }
    let _ = fs::remove_dir_all(old);
    Ok(())
}

fn replace_app(package: &Path, app: &Path) -> Result<(), String> {
    let mount = package.with_file_name("mount");
    let staged = app.with_file_name(".shellferry-update.app");
    let old = app.with_file_name(".shellferry-old.app");
    let _ = fs::remove_dir_all(&staged);
    let _ = fs::remove_dir_all(&old);
    fs::create_dir(&mount).map_err(|e| e.to_string())?;
    run(Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-noautoopen"])
        .arg("-mountpoint")
        .arg(&mount)
        .arg(package))?;
    let copied = run(Command::new("ditto")
        .arg(mount.join("ShellFerry Native.app"))
        .arg(&staged));
    let _ = run(Command::new("hdiutil")
        .arg("detach")
        .arg(&mount)
        .arg("-force"));
    let done = copied.and_then(|()| {
        swap(&staged, app, &old).map_err(|e| format!("Could not replace the app: {e}"))
    });
    let _ = fs::remove_dir_all(&staged);
    done
}

fn replace_binary(package: &Path, exe: &Path) -> Result<(), String> {
    let folder = package.parent().ok_or("No download folder.")?;
    run(Command::new("tar")
        .arg("-xzf")
        .arg(package)
        .arg("-C")
        .arg(folder))?;
    let tree = package
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(|name| name.strip_suffix(".tar.gz"))
        .ok_or("Unexpected package name.")?;
    // Beside the binary, so that the rename stays on one file system and is atomic.
    let staged = exe.with_file_name(".shellferry-native.new");
    let done = fs::copy(folder.join(tree).join("shellferry-native"), &staged)
        .and_then(|_| fs::rename(&staged, exe))
        .map_err(|e| format!("Could not replace the program: {e}"));
    let _ = fs::remove_file(&staged);
    done
}

/// Installs `package`; the caller then quits. On an error the installed app is as it was.
/// Blocking.
pub fn install(install: &Install, package: &Path) -> Result<(), String> {
    match install {
        // A running program cannot be overwritten on Windows: a copy of this one waits for it
        // to exit, runs the setup and starts whatever is installed then.
        Install::Setup(exe) => {
            let helper = package.with_file_name("shellferry-update-helper.exe");
            fs::copy(exe, &helper).map_err(|e| format!("Could not prepare the update: {e}"))?;
            spawn(Command::new(helper).arg(APPLY_UPDATE).arg(package).arg(exe))
        }
        Install::Mac { app, .. } => {
            replace_app(package, app)?;
            spawn(
                Command::new("open")
                    .arg("-n")
                    .arg(app)
                    .args(["--args", AFTER_UPDATE]),
            )
        }
        Install::Tarball(exe) => {
            replace_binary(package, exe)?;
            spawn(Command::new(exe).arg(AFTER_UPDATE))
        }
    }
}

/// The helper's whole job.
pub fn apply(setup: &OsStr, exe: &OsStr) {
    let started = Instant::now();
    // It opens for writing once no process runs it.
    while fs::OpenOptions::new().write(true).open(exe).is_err() {
        if started.elapsed() > Duration::from_secs(60) {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let mut folder = OsString::from("/DIR=");
    folder.push(Path::new(exe).parent().unwrap_or(Path::new(".")));
    let done = run(Command::new(setup)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"])
        .arg(folder));
    let outcome = if done.is_ok() {
        AFTER_UPDATE
    } else {
        UPDATE_FAILED
    };
    let _ = spawn(Command::new(exe).arg(outcome));
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::swap;

    #[test]
    fn a_failed_swap_restores_the_old_app() {
        let root = std::env::temp_dir().join(format!("sf-swap-{}", uuid::Uuid::new_v4()));
        let (new, app, old) = (root.join("new"), root.join("app"), root.join("old"));
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("version"), "1").unwrap();
        let version = || fs::read_to_string(app.join("version")).unwrap();

        assert!(swap(&new, &app, &old).is_err());
        assert_eq!(version(), "1");

        fs::create_dir(&new).unwrap();
        fs::write(new.join("version"), "2").unwrap();
        swap(&new, &app, &old).unwrap();
        assert_eq!(version(), "2");
        assert!(!old.exists() && !new.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
