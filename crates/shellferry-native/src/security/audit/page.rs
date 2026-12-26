//! Layout of the Security view, top to bottom.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rules::{count, Finding, Login};
use super::store::{self, Saved};
use super::SecurityPanel;
use crate::common::theme;
use crate::security::widgets;

/// Rows shown per section and lines per evidence block; a hostile server cannot flood the page.
const ROWS: usize = 60;
const EVIDENCE_LINES: usize = 80;

const KEY_LEAKED: &str = "This address got in, so whatever it used has leaked. Make a new key pair on your computer, add the new public key to authorized_keys, remove the old line, then end the other sessions. If it used a password, change the password and turn password login off.";

fn section(title: &'static str) -> Div {
    div()
        .mt_6()
        .mb_2()
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}

fn list(cx: &App) -> Div {
    let ui = theme::current(cx).ui;
    div()
        .flex()
        .flex_col()
        .rounded_lg()
        .overflow_hidden()
        .border_1()
        .border_color(rgb(ui.line))
        .bg(rgb(ui.surface_subtle))
}

fn row(cx: &App) -> Div {
    div()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(rgb(theme::current(cx).ui.line))
}

fn plain(icon: IconName, text: impl Into<SharedString>, cx: &App) -> Div {
    row(cx)
        .flex()
        .gap_2()
        .child(widgets::icon(icon, theme::current(cx).ui.text_muted))
        .child(div().flex_1().min_w_0().child(text.into()))
}

fn more(total: usize, cx: &App) -> Option<Div> {
    (total > ROWS).then(|| row(cx).child(widgets::muted(format!("and {} more", total - ROWS), cx)))
}

fn evidence(text: &str, cx: &App) -> Div {
    let lines: Vec<&str> = text.lines().collect();
    let mut shown = lines[..lines.len().min(EVIDENCE_LINES)].join("\n");
    if lines.len() > EVIDENCE_LINES {
        shown += &format!("\n… {}", count(lines.len() - EVIDENCE_LINES, "more line"));
    }
    div()
        .p_2()
        .rounded_md()
        .bg(rgb(theme::current(cx).ui.app))
        .font_family("Consolas")
        .text_color(rgb(theme::current(cx).ui.text_dim))
        .child(shown)
}

impl SecurityPanel {
    fn heading(&self, cx: &App) -> (IconName, u32, String, String) {
        let Some(saved) = &self.saved else {
            return (
                IconName::Shield,
                theme::current(cx).ui.text_muted,
                "Security check".into(),
                "Looks for signs of intrusion. It only reads; nothing on the server is changed."
                    .into(),
            );
        };
        let (icon, color) = if store::attention(&self.report, &saved.marks) > 0 {
            (IconName::TriangleAlert, theme::current(cx).ui.warning)
        } else {
            (IconName::ShieldCheck, theme::current(cx).ui.accent)
        };
        let took = match (saved.took_secs / 60, saved.took_secs % 60) {
            (0, s) => format!("{s} s"),
            (m, s) => format!("{m} min {s} s"),
        };
        let kind = if saved.full { "Full" } else { "Quick" };
        (
            icon,
            color,
            store::verdict(&self.report, &saved.marks),
            format!(
                "{kind} check on {}, in {took}. This does not guarantee the server is safe.",
                self.report.date
            ),
        )
    }

    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let running = self.running.as_ref();
        let connected = self.target.as_ref().is_some_and(|t| t.connected);
        let note = match running {
            Some(r) if Some(r.server.as_str()) == self.server() => r.step.clone(),
            Some(r) => format!("A check is running on {}", r.server),
            None if !connected => "The session is not connected.".into(),
            None if self.full => "Everything. Needs sudo, a few minutes.".into(),
            None => "Logins, accounts, keys, cron, ports and processes.".into(),
        };
        div()
            .mt_4()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .children(
                [(false, "Quick check"), (true, "Full check")].map(|(full, label)| {
                    Button::new(label)
                        .small()
                        .outline()
                        .label(label)
                        .selected(self.full == full)
                        .disabled(running.is_some())
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.full = full;
                            cx.notify();
                        }))
                }),
            )
            .child(if running.is_some() {
                Button::new("audit-cancel")
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|view, _, _, cx| view.cancel(cx)))
            } else {
                Button::new("audit-start")
                    .primary()
                    .small()
                    .label("Check now")
                    .disabled(!connected || self.loading)
                    .on_click(cx.listener(|view, _, window, cx| view.start(window, cx)))
            })
            .when(running.is_some(), |row| row.child(Spinner::new()))
            .child(widgets::muted(note, cx))
    }

    fn login(&self, login: &Login, saved: &Saved, cx: &mut Context<Self>) -> Div {
        let mine = saved.marks.get(&login.ip).copied();
        let seen = if login.count == 1 {
            format!("once, {}", login.first)
        } else {
            format!("{} times, {} to {}", login.count, login.first, login.last)
        };
        let join = |set: &std::collections::BTreeSet<String>| {
            set.iter().cloned().collect::<Vec<_>>().join(", ")
        };
        let detail = format!(
            "{seen} · {} by {}",
            join(&login.users),
            join(&login.methods)
        );
        let button =
            |name: &str, label: &'static str, value: Option<bool>| {
                let ip = login.ip.clone();
                Button::new(SharedString::from(format!("{name}-{}", login.ip)))
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.mark(ip.clone(), value, window, cx)
                    }))
            };
        let actions = div().flex().items_center().gap_2().map(|d| match mine {
            Some(true) => d
                .child(widgets::status(theme::current(cx).ui.success, "You"))
                .child(button("undo", "Undo", None)),
            Some(false) => d
                .child(widgets::status(theme::current(cx).ui.danger, "Not you"))
                .child(button("undo", "Undo", None)),
            None if login.this_computer => d.child(widgets::status(
                theme::current(cx).ui.success,
                "This computer",
            )),
            None => d
                .child(button("me", "This was me", Some(true)))
                .child(button("not-me", "Not me", Some(false))),
        });
        row(cx)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_family("Consolas").child(login.ip.clone()))
                            .child(widgets::muted(detail, cx)),
                    )
                    .child(actions),
            )
            .when(mine == Some(false), |d| {
                d.child(widgets::error_box(KEY_LEAKED, cx))
            })
    }

    fn expandable(
        &self,
        key: String,
        icon: IconName,
        color: u32,
        finding: &Finding,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.open.contains(&key);
        let toggled = key.clone();
        let fill_id = format!("fill-{key}");
        let head = theme::focusable(div().id(SharedString::from(key)))
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .cursor_pointer()
            .hover(|d| d.bg(rgb(theme::current(cx).ui.hover)))
            .child(widgets::icon(icon, color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(finding.title.clone()),
                    )
                    .child(widgets::muted(finding.summary.clone(), cx)),
            )
            .child(widgets::icon(
                if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                },
                theme::current(cx).ui.text_muted,
            ))
            .on_click(cx.listener(move |view, _, _, cx| view.toggle(&toggled, cx)));
        let body = open.then(|| {
            let command = finding.command.clone();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .px_3()
                .pb_3()
                .when(!finding.why.is_empty(), |d| {
                    d.child(format!("Why it matters: {}", finding.why))
                        .child(format!("How to fix it: {}", finding.how))
                })
                .children(command.map(|command| {
                    let typed = command.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(evidence(&command, cx).flex_1().min_w_0())
                        .child(
                            Button::new(SharedString::from(fill_id))
                                .small()
                                .label("Fill terminal")
                                .tooltip("Types the command. Press Enter yourself to run it.")
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.fill_terminal(&typed, cx)
                                })),
                        )
                }))
                .child(evidence(&finding.evidence, cx))
        });
        div()
            .border_b_1()
            .border_color(rgb(theme::current(cx).ui.line))
            .child(head)
            .children(body)
    }

    fn results(&self, saved: &Saved, cx: &mut Context<Self>) -> Div {
        let report = &self.report;
        let mut who = list(cx);
        for login in report.logins.iter().take(ROWS) {
            who = who.child(self.login(login, saved, cx));
        }
        who = who.children(more(report.logins.len(), cx));
        if report.logins.is_empty() {
            who = who.child(plain(
                IconName::Info,
                "No successful logins were found.",
                cx,
            ));
        } else if report.single_key {
            who = who.child(plain(
                IconName::Info,
                "Every login used the same key, and it is the only one registered.",
                cx,
            ));
        }

        let mut fixes = list(cx);
        for (i, finding) in report.fixes.iter().take(ROWS).enumerate() {
            let color = if finding.intrusion {
                theme::current(cx).ui.danger
            } else {
                theme::current(cx).ui.warning
            };
            fixes = fixes.child(self.expandable(
                format!("fix-{i}"),
                IconName::TriangleAlert,
                color,
                finding,
                cx,
            ));
        }
        fixes = fixes.children(more(report.fixes.len(), cx));
        if report.fixes.is_empty() {
            fixes = fixes.child(plain(IconName::Check, "Nothing to fix was found.", cx));
        }

        let mut changed = list(cx);
        match &saved.changes {
            None => {
                changed = changed.child(plain(IconName::Info, "This is the first check, so there is nothing to compare yet. New SSH keys, users, ports and cron jobs will show up here next time.", cx));
            }
            Some(changes) if changes.is_empty() => {
                changed = changed.child(plain(IconName::Check, "No changes.", cx));
            }
            Some(changes) => {
                for change in changes.iter().take(ROWS) {
                    changed = changed.child(plain(IconName::Info, change.clone(), cx));
                }
                changed = changed.children(more(changes.len(), cx));
            }
        }

        let mut unchecked: Vec<(String, String)> = report.unchecked.clone();
        if !saved.full {
            unchecked.push((
                "Firewall, SSH settings, system files, web shells, containers and databases".into(),
                "Only in the full check.".into(),
            ));
        }
        unchecked.push((
            "Virus scan".into(),
            "This check does not scan for viruses.".into(),
        ));
        let mut skipped = list(cx);
        for (what, why) in unchecked.iter().take(ROWS) {
            skipped = skipped.child(plain(
                IconName::CircleQuestionMark,
                format!("{what}. {why}"),
                cx,
            ));
        }
        skipped = skipped.children(more(unchecked.len(), cx));

        let mut info = list(cx);
        for (i, finding) in report.info.iter().take(ROWS).enumerate() {
            info = info.child(self.expandable(
                format!("info-{i}"),
                IconName::Info,
                theme::current(cx).ui.text_muted,
                finding,
                cx,
            ));
        }
        info = info.children(more(report.info.len(), cx));

        div()
            .child(section("Who logged in"))
            .child(who)
            .child(section("Needs fixing"))
            .child(fixes)
            .child(section("Changed since the last check"))
            .child(changed)
            .child(section("Could not be checked"))
            .child(skipped)
            .when(!report.info.is_empty(), |d| {
                d.child(section("For your information")).child(info)
            })
            .child(
                div().mt_4().flex().child(
                    Button::new("audit-delete")
                        .ghost()
                        .small()
                        .icon(IconName::Trash)
                        .label("Delete saved result")
                        .on_click(cx.listener(|view, _, window, cx| view.delete(window, cx))),
                ),
            )
    }
}

impl Render for SecurityPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let surface = theme::current(cx).ui.surface;
        let page = div()
            .id("security-page")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(surface))
            .p_5();
        if self.target.is_none() {
            return page.child(widgets::muted("Connect to a server to check it.", cx));
        }
        let (icon, color, verdict, subtitle) = self.heading(cx);
        page.child(
            div()
                .flex()
                .items_start()
                .gap_3()
                .child(widgets::icon(icon, color).size_6())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(19.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(verdict),
                        )
                        .child(widgets::muted(subtitle, cx)),
                ),
        )
        .child(self.controls(cx))
        .children(self.error.clone().map(|e| widgets::error_box(e, cx).mt_3()))
        .map(|page| match &self.saved {
            _ if self.loading => page.child(
                div()
                    .mt_6()
                    .flex()
                    .gap_2()
                    .child(Spinner::new())
                    .child("Loading the last result…"),
            ),
            Some(saved) => {
                let results = self.results(saved, cx);
                page.child(results)
            }
            None => page.child(div().mt_6().child(widgets::muted(
                "No check has been run on this server yet.",
                cx,
            ))),
        })
    }
}
