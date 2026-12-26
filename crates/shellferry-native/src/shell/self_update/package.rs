//! Which package updates this install, fetching it, and checking its signature.

use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use minisign_verify::{PublicKey, Signature};

/// The release public key, as `tauri signer` writes it: base64 of a minisign public key file.
pub const PUBLIC_KEY: &str = include_str!("../../../packaging/updater.pub");

const PACKAGE_LIMIT: u64 = 500 * 1024 * 1024;
const SIGNATURE_LIMIT: u64 = 4 * 1024;
/// Prefix of the private download folders in the temporary folder.
const FOLDER: &str = "shellferry-update-";

/// An install that can replace itself.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Install {
    /// Installed with the Windows setup; the path of the executable.
    Setup(PathBuf),
    /// The `.app` bundle.
    Mac { app: PathBuf, arm: bool },
    /// The binary of the Linux `.tar.gz`.
    Tarball(PathBuf),
}

/// `None` is an install that is updated from the release page: portable, `.deb`, run from a
/// disk image or translocated, or in a folder that cannot be written.
pub fn detect(
    os: &str,
    arch: &str,
    exe: &Path,
    is_file: &dyn Fn(&Path) -> bool,
    writable: &dyn Fn(&Path) -> bool,
) -> Option<Install> {
    let folder = exe.parent()?;
    match (os, arch) {
        ("windows", "x86_64") => (is_file(&folder.join("unins000.exe")) && writable(folder))
            .then(|| Install::Setup(exe.into())),
        ("macos", "aarch64" | "x86_64") => {
            let contents = folder.parent()?;
            let app = contents.parent()?;
            let bundled = folder.ends_with("MacOS")
                && contents.ends_with("Contents")
                && app.extension().is_some_and(|e| e == "app");
            let translocated = app
                .components()
                .any(|c| c == Component::Normal("AppTranslocation".as_ref()));
            // A mounted disk image is read-only, so the last test also covers it.
            (bundled && !translocated && writable(app.parent()?)).then(|| Install::Mac {
                app: app.into(),
                arm: arch == "aarch64",
            })
        }
        ("linux", "x86_64") => {
            (!exe.starts_with("/usr") && writable(folder)).then(|| Install::Tarball(exe.into()))
        }
        _ => None,
    }
}

fn can_write(folder: &Path) -> bool {
    let probe = folder.join(format!(".shellferry-probe-{}", uuid::Uuid::new_v4()));
    let made = File::create_new(&probe).is_ok();
    let _ = fs::remove_file(probe);
    made
}

/// `detect` for the running app. Writes to disk.
pub fn this_install() -> Option<Install> {
    let exe = std::env::current_exe().ok()?;
    detect(
        std::env::consts::OS,
        std::env::consts::ARCH,
        &exe,
        &|p| p.is_file(),
        &can_write,
    )
}

/// The name `native.yml` gives the package of `version` (the tag without `gpui-v`).
pub fn package_name(install: &Install, version: &str) -> String {
    match install {
        Install::Setup(_) => format!("ShellFerry-Native-{version}-windows-x64-setup.exe"),
        Install::Mac { arm, .. } => {
            let arch = if *arm { "arm64" } else { "x64" };
            format!("ShellFerry-Native-{version}-macos-{arch}.dmg")
        }
        Install::Tarball(_) => format!("shellferry-native-{version}-linux-x64.tar.gz"),
    }
}

fn decode(base64_text: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64_text.trim())
        .ok()?;
    String::from_utf8(bytes).ok()
}

/// `signature` must be `key`'s signature of `data` and say that it signed a file called `name`,
/// so that an older signed package cannot pass for a newer one.
pub fn verify(key: &str, signature: &str, data: &[u8], name: &str) -> Result<(), &'static str> {
    let key = decode(key)
        .and_then(|text| PublicKey::decode(&text).ok())
        .ok_or("The update key of this build is unreadable.")?;
    let signature = decode(signature)
        .and_then(|text| Signature::decode(&text).ok())
        .ok_or("The update signature is unreadable.")?;
    // Covers the trusted comment as well as the data.
    key.verify(data, &signature, false)
        .map_err(|_| "The update's signature does not match. It was not installed.")?;
    signature
        .trusted_comment()
        .split('\t')
        .any(|field| field.strip_prefix("file:") == Some(name))
        .then_some(())
        .ok_or("The update's signature belongs to another file. It was not installed.")
}

/// A new folder only this user can read, after removing those of earlier updates.
fn new_folder() -> std::io::Result<PathBuf> {
    let temp = std::env::temp_dir();
    for entry in fs::read_dir(&temp)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(FOLDER) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    let folder = temp.join(format!("{FOLDER}{}", uuid::Uuid::new_v4()));
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&folder)?;
    Ok(folder)
}

/// Copies at most `limit` bytes, counting them in `got`, until `cancel` is set.
fn copy(
    mut from: impl std::io::Read,
    mut to: impl std::io::Write,
    limit: u64,
    cancel: &AtomicBool,
    got: &AtomicU64,
) -> Result<(), String> {
    let mut buffer = [0; 64 * 1024];
    let mut total = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled.".into());
        }
        let read = from.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            return to.flush().map_err(|e| e.to_string());
        }
        total += read as u64;
        if total > limit {
            return Err("The download is larger than expected.".into());
        }
        to.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
        got.store(total, Ordering::Relaxed);
    }
}

pub struct Download {
    /// What the signature must name; also the saved file.
    pub name: String,
    pub url: String,
    pub signature_url: String,
    pub key: String,
    /// Off only in the update test build, whose addresses are on 127.0.0.1.
    pub https_only: bool,
}

/// Downloads into a new private folder and verifies. Returns the package. Blocking.
pub fn fetch(download: &Download, cancel: &AtomicBool, got: &AtomicU64) -> Result<PathBuf, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(download.https_only)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(30 * 60)))
        .build()
        .into();
    let get = |url: &str| {
        agent
            .get(url)
            .header("User-Agent", "shellferry-native")
            .call()
            .map_err(|e| format!("The download failed: {e}"))
    };

    let mut signature = Vec::new();
    get(&download.signature_url)?
        .body_mut()
        .as_reader()
        .take(SIGNATURE_LIMIT)
        .read_to_end(&mut signature)
        .map_err(|e| format!("The download failed: {e}"))?;

    let file = new_folder()
        .map_err(|e| format!("Could not make a folder for the download: {e}"))?
        .join(&download.name);
    let mut response = get(&download.url)?;
    let out = File::create_new(&file).map_err(|e| format!("Could not save the download: {e}"))?;
    copy(
        response.body_mut().as_reader(),
        out,
        PACKAGE_LIMIT,
        cancel,
        got,
    )?;

    let data = fs::read(&file).map_err(|e| format!("Could not read the download: {e}"))?;
    let signature = String::from_utf8_lossy(&signature);
    if let Err(error) = verify(&download.key, &signature, &data, &download.name) {
        let _ = fs::remove_file(&file);
        return Err(error.into());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use base64::Engine as _;

    use super::{copy, detect, package_name, verify, Install, PUBLIC_KEY};

    // Throwaway keys made for these tests with `tauri signer`; their secret halves are gone.
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDA2RkNDNEVEMkY0NDhGMDYKUldRR2owUXY3Y1Q4QmoyS0Qwa2FmLytkbzlGVUFXMmRjbG0wQW9qVnpkcXJGNEJIWXd1RjlYM3YK";
    const OTHER_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVDRTE4QTI3NDA1NEEwRkYKUldUL29GUkFKNHJoN0ROTU9TdmJGWkljUGIzL0RhVElMRndGSXJzRHBCKzJ6L3RScVRIUnYzZWIK";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRR2owUXY3Y1Q4Qmo5aWt0MSt5UHByNTFxV3M1c1RhcUdjM1BGWHRuSFJ5SGs5U3ZXaXVPNkNTcVlMVmZnVXhXSzBnRXZYQThkZXloKzNmcE9BcE5tZ2lMTTFBM2NpNWdzPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MjU3Njg3CWZpbGU6U2hlbGxGZXJyeS1OYXRpdmUtOS45Ljktd2luZG93cy14NjQtc2V0dXAuZXhlCnJUMm41OG5RSnlpbFdwd0sxVTlLRDVXei9NZVlDOWF2am1lZHhXNGZuUnFEWmZWSnYrVzgrY1RWazhCOE91L3RkdGJBOGtjNjMraUdCYjRiNVAwTkRRPT0K";
    const NAME: &str = "ShellFerry-Native-9.9.9-windows-x64-setup.exe";
    const DATA: &[u8] = b"package-bytes";

    #[test]
    fn a_signature_is_accepted_only_for_its_key_file_and_name() {
        assert_eq!(verify(KEY, SIGNATURE, DATA, NAME), Ok(()));
        assert!(verify(OTHER_KEY, SIGNATURE, DATA, NAME).is_err());
        assert!(verify(KEY, SIGNATURE, b"package-byteZ", NAME).is_err());
        let newer = NAME.replace("9.9.9", "10.0.0");
        assert!(verify(KEY, SIGNATURE, DATA, &newer).is_err());
        assert!(verify(KEY, "not a signature", DATA, NAME).is_err());

        // The name in the comment is signed too: rewriting it must not help.
        let engine = base64::engine::general_purpose::STANDARD;
        let text = String::from_utf8(engine.decode(SIGNATURE).unwrap()).unwrap();
        let forged = engine.encode(text.replace(NAME, &newer));
        assert!(verify(KEY, &forged, DATA, &newer).is_err());
    }

    #[test]
    fn the_release_key_is_readable() {
        // A readable key gets as far as the signature.
        assert_eq!(
            verify(PUBLIC_KEY, SIGNATURE, DATA, NAME),
            Err("The update's signature does not match. It was not installed.")
        );
    }

    fn found(os: &str, arch: &str, exe: &str, setup: bool, writable: bool) -> Option<Install> {
        detect(os, arch, Path::new(exe), &|_| setup, &|_| writable)
    }

    #[test]
    fn each_install_gets_its_package() {
        let name = |install: Option<Install>| package_name(&install.unwrap(), "1.2.3-rc.1");

        let exe = "C:/Programs/ShellFerry Native/shellferry-native.exe";
        assert_eq!(
            name(found("windows", "x86_64", exe, true, true)),
            "ShellFerry-Native-1.2.3-rc.1-windows-x64-setup.exe"
        );
        // Portable, and a folder that cannot be written.
        assert_eq!(found("windows", "x86_64", exe, false, true), None);
        assert_eq!(found("windows", "x86_64", exe, true, false), None);
        assert_eq!(found("windows", "aarch64", exe, true, true), None);

        let exe = "/Applications/ShellFerry Native.app/Contents/MacOS/shellferry-native";
        let app = PathBuf::from("/Applications/ShellFerry Native.app");
        assert_eq!(
            found("macos", "aarch64", exe, false, true),
            Some(Install::Mac { app, arm: true })
        );
        assert_eq!(
            name(found("macos", "aarch64", exe, false, true)),
            "ShellFerry-Native-1.2.3-rc.1-macos-arm64.dmg"
        );
        assert_eq!(
            name(found("macos", "x86_64", exe, false, true)),
            "ShellFerry-Native-1.2.3-rc.1-macos-x64.dmg"
        );
        assert_eq!(found("macos", "aarch64", exe, false, false), None);
        let moved = "/private/var/x/AppTranslocation/y/d/A.app/Contents/MacOS/a";
        assert_eq!(found("macos", "aarch64", moved, false, true), None);
        assert_eq!(
            found("macos", "aarch64", "/tmp/target/release/a", false, true),
            None
        );

        let exe = "/home/user/apps/shellferry-native";
        assert_eq!(
            name(found("linux", "x86_64", exe, false, true)),
            "shellferry-native-1.2.3-rc.1-linux-x64.tar.gz"
        );
        assert_eq!(found("linux", "x86_64", exe, false, false), None);
        assert_eq!(
            found("linux", "x86_64", "/usr/bin/shellferry-native", false, true),
            None
        );
        assert_eq!(found("linux", "aarch64", exe, false, true), None);
    }

    #[test]
    fn a_download_stops_at_the_limit_and_on_cancel() {
        let (cancel, got) = (AtomicBool::new(false), AtomicU64::new(0));
        let mut out = Vec::new();
        assert_eq!(copy(DATA, &mut out, 13, &cancel, &got), Ok(()));
        assert_eq!((out.as_slice(), got.load(Ordering::Relaxed)), (DATA, 13));
        assert!(copy(DATA, &mut Vec::new(), 12, &cancel, &got).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(copy(DATA, &mut Vec::new(), 13, &cancel, &got).is_err());
    }
}
