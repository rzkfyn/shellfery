//! Sizes, dates and icons as the file list shows them.

use gpui_kit::assets::IconName;
use shellferry_core::models::FileEntry;

use crate::common::theme::UiColors;

use super::paths;

pub fn bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let unit = ((bytes.ilog2() / 10) as usize).min(UNITS.len() - 1);
    let value = bytes as f64 / (1u64 << (10 * unit)) as f64;
    let text = format!("{value:.1}");
    format!(
        "{} {}",
        text.strip_suffix(".0").unwrap_or(&text),
        UNITS[unit]
    )
}

fn local_time(secs: u64, pattern: &str) -> String {
    jiff::Timestamp::from_second(secs as i64).map_or_else(
        |_| "--".into(),
        |at| {
            at.to_zoned(jiff::tz::TimeZone::system())
                .strftime(pattern)
                .to_string()
        },
    )
}

/// The list column.
pub fn date(secs: Option<u64>) -> String {
    match secs {
        Some(secs) if secs > 0 => local_time(secs, "%-m/%-d, %H:%M"),
        _ => "--".into(),
    }
}

/// The conflict dialog.
pub fn date_long(secs: Option<u64>) -> String {
    match secs {
        Some(secs) if secs > 0 => local_time(secs, "%-m/%-d/%y, %H:%M:%S"),
        _ => "Unknown".into(),
    }
}

/// Icon and its colour.
pub fn icon(entry: &FileEntry, ui: &UiColors) -> (IconName, u32) {
    if entry.is_dir {
        return (IconName::Folder, ui.warning);
    }
    let ext = paths::split_name(&entry.name)
        .1
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "zip" | "tar" | "gz" | "bz2" | "7z" | "rar" => (IconName::Archive, ui.danger),
        "js" | "ts" | "tsx" | "jsx" | "rs" | "py" | "json" | "html" | "css" | "go" | "c"
        | "cpp" => (IconName::FileCode, ui.accent),
        _ => (IconName::File, ui.text_muted),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_match_the_web_app() {
        assert_eq!(super::bytes(0), "0 B");
        assert_eq!(super::bytes(642), "642 B");
        assert_eq!(super::bytes(1024), "1 KB");
        assert_eq!(super::bytes(1434), "1.4 KB");
        assert_eq!(super::bytes(3 << 30), "3 GB");
    }
}
