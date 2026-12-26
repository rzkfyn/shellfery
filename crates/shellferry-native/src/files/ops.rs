//! Create, rename, delete, permissions, external editor and clipboard.

use gpui_kit::*;
use shellferry_core::models::FileEntry;
use shellferry_core::{local_fs, sftp};

use super::dialogs::{self, Prompt};
use super::paths::CacheKind;
use super::{cache, editor, paths, select, FilesPane, Side};
use crate::common::settings::{self, FileEditor};
use crate::common::state::Core;
use crate::common::{jobs, state};

impl FilesPane {
    /// Runs one change in the background, then refreshes the pane or says why it failed.
    fn run_op(
        &mut self,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Core, &str) -> Result<(), String> + Send + 'static,
    ) {
        let session = self.session.clone().unwrap_or_default();
        if side == Side::Remote && session.is_empty() {
            return;
        }
        let core = state::core(cx);
        let asked = session.clone();
        jobs::run(
            window,
            cx,
            move || work(&core, &asked),
            move |this, result, window, cx| {
                // The pane may show another host by now.
                if side == Side::Remote && this.session.as_deref() != Some(&session) {
                    return;
                }
                this.refresh(side, window, cx);
                if let Err(error) = result {
                    this.report(side, error, cx);
                }
            },
        );
    }

    pub(super) fn new_entry(
        &mut self,
        side: Side,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = self.pane(side).path.clone();
        if base.is_empty() {
            return;
        }
        let (title, placeholder, noun) = if folder {
            ("Create New Folder", "new-folder", "folder")
        } else {
            ("Create New File", "filename.txt", "file")
        };
        let prompt = Prompt {
            title: title.into(),
            message: None,
            input: Some((String::new(), placeholder)),
            confirm: "Create",
            danger: false,
        };
        dialogs::prompt(prompt, window, cx, move |this, name, window, cx| {
            let base = base.clone();
            this.run_op(side, window, cx, move |core, session| {
                match side {
                    Side::Local => {
                        let path = paths::join_local(&base, &name);
                        if folder {
                            local_fs::create_local_dir(&path)
                        } else {
                            local_fs::create_local_file(&path)
                        }
                    }
                    Side::Remote => {
                        let path = paths::join_remote(&base, &name);
                        if folder {
                            sftp::mkdir_sftp(&core.sessions, session, &path)
                        } else {
                            sftp::touch_sftp(&core.sessions, session, &path)
                        }
                    }
                }
                .map_err(|e| format!("Failed to create {noun}: {e}"))
            });
        });
    }

    pub(super) fn rename(
        &mut self,
        side: Side,
        entry: FileEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = self.pane(side).path.clone();
        let kind = if entry.is_dir { "Folder" } else { "File" };
        let prompt = Prompt {
            title: format!("Rename {kind}"),
            message: None,
            input: Some((entry.name.clone(), "")),
            confirm: "Rename",
            danger: false,
        };
        dialogs::prompt(prompt, window, cx, move |this, name, window, cx| {
            if name == entry.name {
                return;
            }
            let (base, from) = (base.clone(), entry.path.clone());
            this.run_op(side, window, cx, move |core, session| {
                match side {
                    Side::Local => {
                        local_fs::rename_local_path(&from, &paths::join_local(&base, &name))
                    }
                    Side::Remote => sftp::rename_sftp_path(
                        &core.sessions,
                        session,
                        &from,
                        &paths::join_remote(&base, &name),
                    ),
                }
                .map_err(|e| format!("Failed to rename: {e}"))
            });
        });
    }

    pub(super) fn delete(
        &mut self,
        side: Side,
        entries: Vec<FileEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(first) = entries.first() else { return };
        // A session switch while the dialog is open must not redirect the deletion.
        let session = self.session.clone();
        let count = entries.len();
        let (title, message) = if count > 1 {
            let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
            let inside = if entries.iter().any(|e| e.is_dir) {
                " All files inside folders will also be deleted."
            } else {
                ""
            };
            (
                format!("Delete {count} Items"),
                format!(
                    "Are you sure you want to permanently delete {count} items ({})?{inside}",
                    select::summarize(&names)
                ),
            )
        } else {
            let (kind, inside) = if first.is_dir {
                ("Folder", " All files inside will also be deleted.")
            } else {
                ("File", "")
            };
            (
                format!("Delete {kind}"),
                format!(
                    "Are you sure you want to permanently delete \"{}\"?{inside}",
                    first.name
                ),
            )
        };
        let prompt = Prompt {
            title,
            message: Some(message),
            input: None,
            confirm: "Delete",
            danger: true,
        };
        dialogs::prompt(prompt, window, cx, move |this, _, window, cx| {
            if side == Side::Remote && this.session != session {
                return;
            }
            let entries = entries.clone();
            this.run_op(side, window, cx, move |core, session| {
                let failures: Vec<String> = entries
                    .iter()
                    .filter_map(|entry| {
                        match side {
                            Side::Local => local_fs::remove_local_path(&entry.path, entry.is_dir),
                            Side::Remote => sftp::remove_sftp_path(
                                &core.sessions,
                                session,
                                &entry.path,
                                entry.is_dir,
                            ),
                        }
                        .err()
                        .map(|e| format!("{} ({e})", entry.name))
                    })
                    .collect();
                if failures.is_empty() {
                    return Ok(());
                }
                Err(format!(
                    "Failed to delete {} of {}: {}",
                    failures.len(),
                    entries.len(),
                    select::summarize(&failures)
                ))
            });
        });
    }

    pub(super) fn chmod(&mut self, entry: FileEntry, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.clone();
        dialogs::permissions(
            entry.name.clone(),
            entry.permissions,
            window,
            cx,
            move |this, mode, window, cx| {
                if this.session != session {
                    return;
                }
                let path = entry.path.clone();
                this.run_op(Side::Remote, window, cx, move |core, session| {
                    sftp::chmod_sftp(&core.sessions, session, &path, mode)
                        .map_err(|e| format!("Failed to change permissions: {e}"))
                });
            },
        );
    }

    pub(super) fn edit(
        &mut self,
        side: Side,
        entry: FileEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if settings::get(cx).file_editor_type != FileEditor::Builtin {
            return self.open_external(side, entry, window, cx);
        }
        let session = match side {
            Side::Local => None,
            Side::Remote => self.session.clone(),
        };
        let view = cx.weak_entity();
        editor::open(
            entry.path,
            session,
            window,
            cx,
            move |session, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    // Saved in an earlier host: its listing is not the one shown.
                    if session.is_none() || this.session == session {
                        this.refresh(side, window, cx);
                    }
                });
            },
        );
    }

    /// A remote file is copied here first and uploaded again each time it is saved.
    pub(super) fn open_external(
        &mut self,
        side: Side,
        entry: FileEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = settings::get(cx);
        let command = (s.file_editor_type == FileEditor::Custom
            && !s.custom_editor_command.is_empty())
        .then(|| s.custom_editor_command.clone());
        let session = self.session.clone().unwrap_or_default();
        let core = state::core(cx);
        let uploaded = self.uploaded.clone();
        let name = paths::basename(&entry.path).to_string();
        let asked = self.session.clone();
        jobs::run(
            window,
            cx,
            move || {
                let open = |path: &str| local_fs::open_file_in_editor(path, command.as_deref());
                if side == Side::Local {
                    return open(&entry.path);
                }
                let file = cache::fetch(&core.sessions, &session, &entry.path, CacheKind::Edit)?;
                let file = file.to_string_lossy().to_string();
                open(&file)?;
                let synced = session.clone();
                sftp::watch_remote_file(
                    core.sessions.clone(),
                    session,
                    entry.path,
                    file,
                    move || uploaded.send(synced.clone()),
                )
            },
            move |this, result, _, cx| {
                if side == Side::Remote && this.session != asked {
                    return;
                }
                if let Err(error) = result {
                    let error = format!("Failed to open {name} in external editor: {error}");
                    this.report(side, error, cx);
                }
            },
        );
    }

    /// Puts real files on the clipboard, for pasting in the file manager of the OS.
    pub(super) fn copy_files(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.pane(side).selected();
        if side == Side::Remote && selected.iter().any(|e| e.is_dir) {
            let error = "Folders on a server cannot be copied. Download them instead.";
            return self.report(side, error.into(), cx);
        }
        let selected: Vec<String> = selected.into_iter().map(|e| e.path).collect();
        if selected.is_empty() {
            return;
        }
        let asked = self.session.clone();
        let session = asked.clone().unwrap_or_default();
        let core = state::core(cx);
        jobs::run(
            window,
            cx,
            move || {
                let files = match side {
                    Side::Local => selected,
                    Side::Remote => selected
                        .iter()
                        .map(|path| {
                            cache::fetch(&core.sessions, &session, path, CacheKind::Export)
                                .map(|file| file.to_string_lossy().to_string())
                        })
                        .collect::<Result<_, _>>()?,
                };
                local_fs::copy_files_to_system_clipboard(&files)
            },
            move |this, result, _, cx| {
                if side == Side::Remote && this.session != asked {
                    return;
                }
                if let Err(error) = result {
                    this.report(side, format!("Failed to copy files: {error}"), cx);
                }
            },
        );
    }
}
