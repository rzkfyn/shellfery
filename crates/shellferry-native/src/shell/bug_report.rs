//! `BugReportModal.tsx`: feedback sent to CrashPulse after sanitising.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{json, Value};

use super::sanitize::sanitize;
use super::update::VERSION;
use super::widgets::{self, icon};
use crate::common::{jobs, theme};

const ENDPOINT: &str = "https://crashpulse.darktama.dev/api/v1/report";

const CATEGORIES: [(&str, IconName, &str); 3] = [
    (
        "Bug Report",
        IconName::Bug,
        "e.g. Session disconnects after 5 minutes of idle",
    ),
    (
        "UI Glitch",
        IconName::Palette,
        "e.g. SFTP pane horizontal scroll overlap on split view",
    ),
    (
        "Feature Idea",
        IconName::Sparkles,
        "e.g. Add quick command snippets toolbar",
    ),
];

struct Report {
    category: usize,
    subject: Entity<InputState>,
    description: Entity<TextareaState>,
    contact: Entity<InputState>,
    diagnostics: bool,
    preview: bool,
    busy: bool,
    sent: bool,
    error: Option<SharedString>,
    dialog: Option<DialogId>,
}

fn send(payload: &Value) -> Result<(), String> {
    let key = option_env!("CRASHPULSE_PROJECT_KEY").unwrap_or("shellferry-client-default");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    match agent
        .post(ENDPOINT)
        .header("Content-Type", "application/json")
        .header("X-Project-Key", key)
        .send(payload.to_string())
    {
        Ok(_) => Ok(()),
        Err(ureq::Error::StatusCode(code)) => Err(format!("Submission failed ({code})")),
        Err(_) => {
            Err("Failed to submit report. Please check your internet connection.".to_string())
        }
    }
}

impl Report {
    fn payload(&self, window: &Window, cx: &App) -> Value {
        let text = |value: SharedString| sanitize(value.trim());
        let subject = text(self.subject.read(cx).value());
        let description = text(self.description.read(cx).value());
        let contact = Some(text(self.contact.read(cx).value())).filter(|c| !c.is_empty());
        let category = CATEGORIES[self.category].0;
        let os = match std::env::consts::OS {
            "windows" => "Windows",
            "macos" => "macOS",
            "linux" => "Linux",
            other => other,
        };
        let size = window.viewport_size();
        let mut context = json!({
            "type": "manual_feedback",
            "category": category,
            "contact": contact,
            "screen": format!("{}x{}", f32::from(size.width), f32::from(size.height)),
        });
        if self.diagnostics {
            context["os"] = json!(format!("{os} {}", std::env::consts::ARCH));
            context["version"] = json!(VERSION);
            context["theme"] = json!(theme::current(cx).id);
        }
        let mut stack = description;
        if let Some(contact) = &contact {
            stack = format!("{stack}\nContact: {contact}");
        }
        let subject = if subject.is_empty() {
            "<summary>".to_string()
        } else {
            subject
        };
        json!({
            "app": "shellferry",
            "version": VERSION,
            "os": os,
            "level": if self.category == 0 { "warning" } else { "info" },
            "message": format!("[Feedback: {category}] {subject}"),
            "stack": stack,
            "context": context,
        })
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.sent {
            return;
        }
        self.error = None;
        if self.subject.read(cx).value().trim().is_empty() {
            self.error = Some("Please provide a subject summary.".into());
        } else if self.description.read(cx).value().trim().is_empty() {
            self.error = Some("Please provide a description or steps.".into());
        }
        cx.notify();
        if self.error.is_some() {
            return;
        }
        self.busy = true;
        let payload = self.payload(window, cx);
        jobs::run(
            window,
            cx,
            move || send(&payload),
            |view, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(()) => {
                        view.sent = true;
                        cx.spawn_in(window, async move |view, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(2500))
                                .await;
                            let _ = view.update_in(cx, |view, window, cx| view.close(window, cx));
                        })
                        .detach();
                    }
                    Err(error) => view.error = Some(error.into()),
                }
                cx.notify();
            },
        );
    }

    fn close(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }
}

impl Render for Report {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let head = widgets::dialog_header(
            Some(IconName::Bug),
            "Send Feedback & Bug Report",
            Some("Direct transmission to ShellFerry development team".into()),
            widgets::close_top(),
            cx,
        );
        if self.sent {
            return div().child(head).child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .p_8()
                    .child(
                        icon(IconName::CircleCheck)
                            .size_8()
                            .text_color(rgb(ui.success)),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Report Submitted"),
                    )
                    .child("Thank you! Your feedback has been sent to the developers.")
                    .child(
                        Button::new("done")
                            .outline()
                            .small()
                            .label("Close")
                            .on_click(cx.listener(|view, _, window, cx| view.close(window, cx))),
                    ),
            );
        }

        let categories = div()
            .flex()
            .gap_2()
            .children(
                CATEGORIES
                    .iter()
                    .enumerate()
                    .map(|(ix, (label, glyph, _))| {
                        let selected = self.category == ix;
                        Button::new(*label)
                            .small()
                            .flex_1()
                            .map(|b| if selected { b.primary() } else { b.outline() })
                            .icon(icon(*glyph))
                            .label(*label)
                            .toggled(selected)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.category = ix;
                                view.subject.update(cx, |input, cx| {
                                    input.set_placeholder(CATEGORIES[ix].2, window, cx)
                                });
                                cx.notify();
                            }))
                    }),
            );
        let preview = self
            .preview
            .then(|| serde_json::to_string_pretty(&self.payload(window, cx)).unwrap_or_default());

        let body = div()
            .id("report-body")
            .flex()
            .flex_col()
            .gap_4()
            .p_5()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when_some(self.error.clone(), |body, error| {
                body.child(widgets::error_box(error, cx))
            })
            .child(widgets::field("Category", categories))
            .child(widgets::field(
                "Subject *",
                Input::new(&self.subject).small(),
            ))
            .child(widgets::field(
                "Description / Steps to Reproduce *",
                Textarea::new(&self.description),
            ))
            .child(widgets::field(
                "Contact (Optional: Email / Telegram / GitHub)",
                Input::new(&self.contact).small(),
            ))
            .child(
                Checkbox::new("diagnostics")
                    .label("Include anonymous system diagnostics (OS, Version, Theme)")
                    .checked(self.diagnostics)
                    .on_click(cx.listener(|view, checked, _, cx| {
                        view.diagnostics = *checked;
                        cx.notify();
                    })),
            )
            .child(
                div().child(
                    Button::new("preview-toggle")
                        .link()
                        .small()
                        .icon(icon(if self.preview {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        }))
                        .label("Preview Sanitized Data")
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.preview = !view.preview;
                            cx.notify();
                        })),
                ),
            )
            .when_some(preview, |body, json| {
                body.child(widgets::muted(cx).child(
                    "Zero-knowledge client redaction active. All paths, keys, and tokens are \
                     stripped before leaving your device:",
                ))
                .child(
                    div()
                        .p_2p5()
                        .rounded_lg()
                        .bg(rgb(ui.app))
                        .border_1()
                        .border_color(rgb(ui.line))
                        .font_family(widgets::MONO)
                        .child(json),
                )
            });

        let footer = widgets::dialog_footer(cx)
            .child(
                Button::new("cancel")
                    .outline()
                    .small()
                    .label("Cancel")
                    .disabled(self.busy)
                    .on_click(cx.listener(|view, _, window, cx| view.close(window, cx))),
            )
            .child(
                Button::new("submit")
                    .primary()
                    .small()
                    .icon(icon(IconName::Send))
                    .label(if self.busy {
                        "Submitting..."
                    } else {
                        "Submit Feedback"
                    })
                    .loading(self.busy)
                    .disabled(self.busy)
                    .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx))),
            );

        div()
            .flex()
            .flex_col()
            .h(widgets::dialog_height(window, 640.))
            .child(head)
            .child(body)
            .child(footer)
    }
}

pub fn open(window: &mut Window, cx: &mut App) {
    let subject = cx.new(|cx| InputState::new(window, cx).placeholder(CATEGORIES[0].2));
    let description = cx.new(|cx| {
        TextareaState::new(window, cx).rows(4).placeholder(
            "Describe what happened, steps to reproduce, or details of your suggestion...",
        )
    });
    let contact =
        cx.new(|cx| InputState::new(window, cx).placeholder("e.g. dev@example.com or @mygithub"));
    let view = cx.new(|cx| {
        // The preview follows the text.
        cx.observe(&subject, |_, _, cx| cx.notify()).detach();
        cx.observe(&description, |_, _, cx| cx.notify()).detach();
        cx.observe(&contact, |_, _, cx| cx.notify()).detach();
        Report {
            category: 0,
            subject: subject.clone(),
            description,
            contact,
            diagnostics: true,
            preview: false,
            busy: false,
            sent: false,
            error: None,
            dialog: None,
        }
    });
    let id = widgets::open(&view, 512., true, Report::submit, window, cx);
    view.update(cx, |view, _| view.dialog = Some(id));
    subject.update(cx, |input, cx| input.focus(window, cx));
}
