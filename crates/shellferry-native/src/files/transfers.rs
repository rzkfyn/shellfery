//! Runs the transfer queue and draws the drawer under the panes.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::models::{TransferProgress, TransferStatus};
use shellferry_core::sftp;

use super::queue::{finished, Batch, Cancel, Item, Queue};
use super::view::icon_button;
use super::view::sky;
use crate::common::events::{self, AppEvent};
use crate::common::state::{self, Status};
use crate::common::{jobs, theme};

const ROW: f32 = 28.;

/// Every item of a batch has ended.
pub struct BatchDone {
    pub session: String,
    pub upload: bool,
    pub asked: usize,
    pub failed: Vec<String>,
    pub attempted: bool,
}

struct Current(WeakEntity<Transfers>);

impl Global for Current {}

/// Transfers running or waiting, for the question before an update restarts the app.
pub fn active(cx: &App) -> usize {
    cx.try_global::<Current>()
        .and_then(|current| current.0.upgrade())
        .map_or(0, |transfers| transfers.read(cx).queue.active())
}

pub struct Transfers {
    queue: Queue,
    next_batch: u64,
    width: Pixels,
}

impl EventEmitter<BatchDone> for Transfers {}

fn report(id: &str, status: TransferStatus, error: Option<String>) -> TransferProgress {
    TransferProgress {
        transfer_id: id.to_string(),
        file_name: String::new(),
        bytes_transferred: 0,
        total_bytes: 0,
        percentage: 0.,
        status,
        error,
    }
}

fn alive(session: &str, cx: &App) -> bool {
    state::read(cx).sessions.iter().any(|s| {
        s.id() == session && !matches!(s.status, Status::Disconnected | Status::Reconnecting)
    })
}

impl Transfers {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.set_global(Current(cx.weak_entity()));
        cx.subscribe(&events::hub(cx), |this, _, event: &AppEvent, cx| {
            let AppEvent::Transfer(update) = event else {
                return;
            };
            let ended = finished(&update.status);
            this.queue.progress(update.clone());
            if ended {
                this.pump(cx);
            }
            cx.notify();
        })
        .detach();
        // A lost session never reports its transfers.
        cx.observe(&state::entity(cx), |this, _, cx| {
            let lost: Vec<String> = this
                .queue
                .running()
                .filter(|id| this.queue.session_of(id).is_some_and(|s| !alive(s, cx)))
                .cloned()
                .collect();
            if lost.is_empty() {
                return;
            }
            for id in lost {
                state::core(cx).sessions.cancel_transfer(&id);
                let why = Some("Session disconnected".to_string());
                this.queue
                    .progress(report(&id, TransferStatus::Failed, why));
            }
            this.pump(cx);
        })
        .detach();
        Self {
            queue: Queue::default(),
            next_batch: 0,
            width: px(0.),
        }
    }

    /// Queues `items` of one user action; `failed` are those that never got that far.
    pub fn add(
        &mut self,
        session: String,
        upload: bool,
        asked: usize,
        failed: Vec<String>,
        mut items: Vec<Item>,
        cx: &mut Context<Self>,
    ) {
        self.next_batch += 1;
        let id = self.next_batch;
        for item in &mut items {
            item.batch = id;
        }
        let batch = Batch {
            id,
            session,
            upload,
            asked,
            failed,
            attempted: false,
        };
        self.queue.add(batch, items);
        self.pump(cx);
    }

    fn pump(&mut self, cx: &mut Context<Self>) {
        loop {
            let ids = self.queue.start_next();
            if ids.is_empty() {
                break;
            }
            for id in ids {
                self.start(id, cx);
            }
        }
        for batch in self.queue.take_done() {
            cx.emit(BatchDone {
                session: batch.session,
                upload: batch.upload,
                asked: batch.asked,
                failed: batch.failed,
                attempted: batch.attempted,
            });
        }
        cx.notify();
    }

    fn start(&mut self, id: String, cx: &mut Context<Self>) {
        let session = self.queue.session_of(&id).unwrap_or_default().to_string();
        let Some(item) = self.queue.item(&id) else {
            return;
        };
        if !alive(&session, cx) {
            let why = Some("Session disconnected".to_string());
            return self
                .queue
                .progress(report(&id, TransferStatus::Failed, why));
        }
        let (upload, source, dest) = (item.upload, item.source.clone(), item.dest.clone());
        let (sink, core, transfer) = (events::sink(cx), state::core(cx), id.clone());
        let job = jobs::blocking(move || {
            let start = if upload {
                sftp::upload_sftp_file
            } else {
                sftp::download_sftp_file
            };
            start(sink, &core.sessions, &session, &source, &dest, &transfer)
        });
        cx.spawn(async move |this, cx| {
            let Some(result) = job.await else { return };
            let _ = this.update(cx, |this, cx| match result {
                Err(error) => {
                    this.queue
                        .progress(report(&id, TransferStatus::Failed, Some(error)));
                    this.pump(cx);
                }
                // A cancel that came before the backend knew the id was lost; send it again.
                Ok(()) if this.queue.is_cancelling(&id) => {
                    state::core(cx).sessions.cancel_transfer(&id);
                }
                Ok(()) => {}
            });
        })
        .detach();
    }

    fn cancel(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.queue.cancel(id) {
            Cancel::Backend => {
                state::core(cx).sessions.cancel_transfer(id);
            }
            Cancel::Done => self.pump(cx),
            Cancel::Nothing => {}
        }
        cx.notify();
    }

    fn cancel_all(&mut self, cx: &mut Context<Self>) {
        // Waiting ones first, so that none of them starts in between.
        let mut ids: Vec<String> = self.queue.items.iter().map(|i| i.id.clone()).collect();
        let running: Vec<String> = self.queue.running().cloned().collect();
        ids.sort_by_key(|id| running.contains(id));
        for id in ids {
            self.cancel(&id, cx);
        }
    }

    fn render_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ui = theme::current(cx).ui;
        range
            .filter_map(|ix| {
                let item = self.queue.items.get(ix)?;
                let (arrow, color) = if item.upload {
                    (IconName::ArrowUpRight, ui.success)
                } else {
                    (IconName::ArrowDownRight, sky(cx))
                };
                let note = match item.status {
                    TransferStatus::Pending => "Queued".to_string(),
                    TransferStatus::Cancelled => "Cancelled".to_string(),
                    _ => format!("{:.0}%", item.percent),
                };
                let bar = match item.status {
                    TransferStatus::Completed => ui.success,
                    TransferStatus::Failed => ui.danger,
                    _ => ui.accent,
                };
                let (id, name) = (item.id.clone(), item.name.clone());
                let error = item.error.clone().unwrap_or_else(|| "unknown error".into());
                Some(
                    div()
                        .id(("transfer", ix))
                        .flex()
                        .h(px(ROW))
                        .w_full()
                        .items_center()
                        .gap_3()
                        .px_3()
                        .border_b_1()
                        .border_color(rgb(ui.line))
                        .font_family("monospace")
                        .child(
                            div()
                                .text_color(rgb(color))
                                .child(Icon::new(arrow).size_4()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .gap_2()
                                .child(div().truncate().child(name.clone()))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(rgb(ui.text_muted))
                                        .child(note),
                                ),
                        )
                        .child(
                            div().w(px(96.)).child(
                                Progress::new(("progress", ix))
                                    .value(item.percent.min(100.))
                                    .color(rgb(bar))
                                    .accessibility_label(format!("{name} progress")),
                            ),
                        )
                        .map(|d| match item.status {
                            TransferStatus::Completed => d.child(
                                div()
                                    .text_color(rgb(ui.success))
                                    .child(Icon::new(IconName::Check).size_4()),
                            ),
                            TransferStatus::Failed => d.child(
                                div()
                                    .id("failed")
                                    .text_color(rgb(ui.danger))
                                    .tooltip(move |window, cx| {
                                        Tooltip::new(format!("Failed: {error}")).build(window, cx)
                                    })
                                    .child(Icon::new(IconName::CircleAlert).size_4()),
                            ),
                            TransferStatus::Cancelled => d.child(
                                div()
                                    .text_color(rgb(ui.text_muted))
                                    .child(Icon::new(IconName::Ban).size_4()),
                            ),
                            _ => d.child(
                                icon_button("cancel", IconName::X, "Cancel transfer").on_click(
                                    cx.listener(move |this, _, _, cx| this.cancel(&id, cx)),
                                ),
                            ),
                        })
                        .into_any_element(),
                )
            })
            .collect()
    }
}

impl Render for Transfers {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let count = self.queue.items.len();
        if count == 0 {
            return div().into_any_element();
        }
        let active = self.queue.active();
        let entity = cx.entity();
        let width = self.width;
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .border_t_1()
            .border_color(rgb(ui.line))
            .bg(rgb(ui.surface_subtle))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        if entity.read(cx).width != bounds.size.width {
                            let entity = entity.clone();
                            window.on_next_frame(move |_, cx| {
                                entity.update(cx, |this, cx| {
                                    this.width = bounds.size.width;
                                    cx.notify();
                                })
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .flex()
                    .h(px(26.))
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .bg(rgb(ui.app))
                    .border_b_1()
                    .border_color(rgb(ui.line))
                    .text_color(rgb(ui.text_muted))
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .whitespace_nowrap()
                            .when(width == px(0.) || width > px(520.), |d| {
                                d.child(div().text_color(rgb(ui.text)).child("FILE TRANSFERS"))
                            })
                            .when(active > 0, |d| {
                                d.child(
                                    div()
                                        .px_1()
                                        .rounded_md()
                                        .bg(rgba((ui.accent << 8) | 0x33))
                                        .text_color(rgb(ui.accent))
                                        .child(format!("{active} active")),
                                )
                            })
                            .child(div().truncate().child(self.queue.summary())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .gap_1()
                            .when(active > 0, |d| {
                                d.child(
                                    Button::new("cancel-all")
                                        .ghost()
                                        .xsmall()
                                        .label("Cancel All")
                                        .text_color(rgb(ui.danger))
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.cancel_all(cx)),
                                        ),
                                )
                            })
                            .child(
                                Button::new("clear-finished")
                                    .ghost()
                                    .xsmall()
                                    .label("Clear Finished")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.queue.clear_finished();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                uniform_list(
                    "transfers",
                    count,
                    cx.processor(|this, range, _, cx| this.render_rows(range, cx)),
                )
                .h(px((count as f32 * ROW).min(134.))),
            )
            .into_any_element()
    }
}
