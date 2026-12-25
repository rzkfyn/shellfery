//! What to do when the destination already exists.

use shellferry_core::models::FileStatInfo;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Overwrite,
    Newer,
    SizeDiffers,
    Rename,
    Skip,
}

pub const ACTIONS: [(Action, &str, &str); 5] = [
    (
        Action::Overwrite,
        "Overwrite",
        "Replace existing target file completely.",
    ),
    (
        Action::Newer,
        "Overwrite if source is newer",
        "Only overwrite if source modified date is more recent.",
    ),
    (
        Action::SizeDiffers,
        "Overwrite if size differs",
        "Overwrite only if source and destination file sizes do not match.",
    ),
    (
        Action::Rename,
        "Auto-rename",
        "Save with indexed suffix (e.g. 'filename (1).ext').",
    ),
    (
        Action::Skip,
        "Skip",
        "Leave existing destination file untouched and do not transfer.",
    ),
];

/// Whether the file is still sent. `Rename` also needs a free name.
pub fn proceeds(action: Action, source: &FileStatInfo, dest: &FileStatInfo) -> bool {
    match action {
        Action::Overwrite | Action::Rename => true,
        Action::Newer => source.modified.unwrap_or(0) > dest.modified.unwrap_or(0),
        Action::SizeDiffers => source.size != dest.size,
        Action::Skip => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{proceeds, Action};
    use shellferry_core::models::FileStatInfo;

    #[test]
    fn newer_and_size_compare_source_to_destination() {
        let stat = |size, modified| FileStatInfo {
            exists: true,
            size,
            modified: Some(modified),
            is_dir: false,
        };
        assert!(proceeds(Action::Newer, &stat(1, 2), &stat(1, 1)));
        assert!(!proceeds(Action::Newer, &stat(1, 1), &stat(1, 1)));
        assert!(!proceeds(Action::SizeDiffers, &stat(1, 2), &stat(1, 1)));
        assert!(!proceeds(Action::Skip, &stat(1, 2), &stat(3, 1)));
    }
}
