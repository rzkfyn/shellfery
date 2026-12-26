//! Turns "send these files there" into queue items, asking about conflicts first.

use std::rc::Rc;

use gpui_kit::*;
use shellferry_core::models::{FileStatInfo, TransferStatus};
use shellferry_core::session::SessionManager;
use shellferry_core::{local_fs, sftp};

use super::conflict::{self, Action};
use super::queue::Item;
use super::transfers::BatchDone;
use super::{dialogs, paths, select, FilesPane, Side};
use crate::common::{jobs, state};

/// Blocks.
fn stat(
    sessions: &SessionManager,
    session: &str,
    remote: bool,
    path: &str,
) -> Result<FileStatInfo, String> {
    if remote {
        sftp::stat_sftp_path(sessions, session, path)
    } else {
        Ok(local_fs::stat_local_path(path))
    }
}

struct Checked {
    source: FileStatInfo,
    dest: FileStatInfo,
}

impl FilesPane {
    /// Uploads or downloads `sources` into `folder`, or into the folder the other pane shows.
    pub(super) fn transfer(
        &mut self,
        upload: bool,
        sources: Vec<String>,
        folder: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let side = if upload { Side::Remote } else { Side::Local };
        let folder = folder.unwrap_or_else(|| self.pane(side).path.clone());
        if sources.is_empty() || folder.is_empty() {
            return;
        }
        let sessions = state::core(cx).sessions;
        cx.spawn_in(window, async move |this, cx| {
            let mut for_all: Option<Action> = None;
            let mut items = Vec::new();
            let mut failed = Vec::new();
            let asked = sources.len();

            for source in sources {
                let name = match paths::basename(&source) {
                    "" => "file".to_string(),
                    name => name.to_string(),
                };
                // A download must not rename, or leave the folder.
                if !upload {
                    if let Err(error) = sftp::check_local_name(&name, cfg!(windows)) {
                        failed.push(format!("{name} ({error})"));
                        continue;
                    }
                }
                let mut dest = if upload {
                    paths::join_remote(&folder, &name)
                } else {
                    paths::join_local(&folder, &name)
                };
                let (core, id, from, to) = (
                    sessions.clone(),
                    session.clone(),
                    source.clone(),
                    dest.clone(),
                );
                let checked = jobs::blocking(move || {
                    Ok::<_, String>(Checked {
                        source: stat(&core, &id, !upload, &from)?,
                        dest: stat(&core, &id, upload, &to)?,
                    })
                })
                .await;
                let checked = match checked {
                    Some(Ok(checked)) => checked,
                    Some(Err(error)) => {
                        failed.push(format!("{name} ({error})"));
                        continue;
                    }
                    None => return,
                };

                if checked.dest.exists {
                    let action = match for_all {
                        Some(action) => action,
                        None => {
                            let conflict = Rc::new(dialogs::Conflict {
                                name: name.clone(),
                                upload,
                                source: checked.source.clone(),
                                dest: checked.dest.clone(),
                            });
                            let answer = dialogs::ask_conflict(conflict, cx).await;
                            // Cancelled: drop this and the remaining files.
                            let Some((action, all)) = answer else { break };
                            if all {
                                for_all = Some(action);
                            }
                            action
                        }
                    };
                    if !conflict::proceeds(action, &checked.source, &checked.dest) {
                        continue;
                    }
                    if action == Action::Rename {
                        let (core, id, mut candidate) =
                            (sessions.clone(), session.clone(), dest.clone());
                        let free = jobs::blocking(move || {
                            for _ in 0..20 {
                                if !stat(&core, &id, upload, &candidate)?.exists {
                                    break;
                                }
                                candidate = paths::indexed(&candidate);
                            }
                            Ok::<_, String>(candidate)
                        })
                        .await;
                        match free {
                            Some(Ok(free)) => dest = free,
                            Some(Err(error)) => {
                                failed.push(format!("{name} ({error})"));
                                continue;
                            }
                            None => return,
                        }
                    }
                }

                let prefix = if upload { "up" } else { "dl" };
                items.push(Item {
                    id: format!("{prefix}-{}", uuid::Uuid::new_v4().simple()),
                    batch: 0,
                    upload,
                    source,
                    dest,
                    name,
                    is_dir: checked.source.is_dir,
                    bytes: 0,
                    total: if checked.source.is_dir {
                        0
                    } else {
                        checked.source.size
                    },
                    percent: 0.,
                    status: TransferStatus::Pending,
                    error: None,
                });
            }

            let _ = this.update(cx, |this, cx| {
                this.transfers.update(cx, |transfers, cx| {
                    transfers.add(session, upload, asked, failed, items, cx)
                });
            });
        })
        .detach();
    }

    /// Refreshes the destination once per batch and says what failed.
    pub(super) fn batch_done(
        &mut self,
        done: &BatchDone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let side = if done.upload {
            Side::Remote
        } else {
            Side::Local
        };
        // Another session's transfers must not touch the listing shown now.
        let shown = !done.upload || self.session.as_ref() == Some(&done.session);
        if done.attempted && shown {
            self.refresh(side, window, cx);
        }
        if !done.failed.is_empty() && shown {
            let verb = if done.upload { "upload" } else { "download" };
            let error = format!(
                "Failed to {verb} {} of {}: {}",
                done.failed.len(),
                done.asked,
                select::summarize(&done.failed)
            );
            self.report(side, error, cx);
        }
    }
}
