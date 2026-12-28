//! `ChangelogModal.tsx`: releases on the left, the chosen one's notes on the right.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::self_update;
use super::update::{self, Release};
use super::widgets::{self, icon};

struct Changelog {
    /// A tag; the newest release when `None` or unknown.
    selected: Option<String>,
}

/// "May 28, 2026" from an ISO 8601 time.
fn date(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = iso.split(['-', 'T']);
    let parsed = (|| {
        let year: u32 = parts.next()?.parse().ok()?;
        let month: usize = parts.next()?.parse().ok()?;
        let day: u32 = parts.next()?.parse().ok()?;
        let month = MONTHS.get(month.checked_sub(1)?)?;
        Some(format!("{month} {day}, {year}"))
    })();
    parsed.unwrap_or_else(|| iso.to_string())
}

impl Changelog {
    fn list(&self, releases: &[Release], chosen: &str, cx: &mut Context<Self>) -> Div {
        let column = div()
            .w(px(232.))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(rgb(widgets::ui(cx).line));
        if releases.is_empty() {
            let checking = update::read(cx).status == update::Status::Checking;
            return column.child(
                div()
                    .flex()
                    .justify_center()
                    .items_center()
                    .gap_2()
                    .p_6()
                    .when(checking, |d| d.child(Spinner::new().small()))
                    .child(if checking {
                        "Loading releases..."
                    } else {
                        "No releases found"
                    }),
            );
        }
        let items = releases.iter().enumerate().map(|(ix, release)| {
            let tag = release.tag.clone();
            let current = release.version == update::VERSION;
            let new = update::is_newer(release, update::VERSION);
            let marks = [(ix == 0, "Latest"), (current, "Current"), (new, "New")]
                .iter()
                .filter(|(shown, _)| *shown)
                .map(|(_, label)| *label)
                .collect::<Vec<_>>()
                .join(" · ");
            Button::new(("release", ix))
                .ghost()
                .w_full()
                .h_auto()
                .py_1p5()
                .justify_start()
                .selected(release.tag == chosen)
                .accessibility_label(release.label())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .w(px(200.))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(div().text_size(px(14.)).child(release.label()))
                                .child(widgets::muted(cx).text_size(px(11.)).child(marks)),
                        )
                        .child(widgets::muted(cx).child(date(&release.published))),
                )
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.selected = Some(tag.clone());
                    cx.notify();
                }))
        });
        column.child(
            div()
                .id("release-list")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .children(items),
        )
    }

    fn notes(&self, release: Option<&Release>, cx: &mut Context<Self>) -> Div {
        let ui = widgets::ui(cx);
        let pane = div().flex().flex_col().flex_1().min_w_0().h_full();
        let Some(release) = release else {
            return pane
                .items_center()
                .justify_center()
                .child("Select a release to view notes.");
        };
        let url = release.url.clone();
        let head = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_2()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(release.name.clone()),
                    )
                    .child(
                        widgets::muted(cx)
                            .child(format!("Released on {}", date(&release.published))),
                    ),
            )
            .child(
                widgets::button("view-on-github")
                    .icon(icon(IconName::ExternalLink))
                    .label("View on GitHub")
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        let body = if release.notes.trim().is_empty() {
            div()
                .p_5()
                .text_color(rgb(ui.text_muted))
                .child("No release notes provided for this version.")
        } else {
            let id = SharedString::from(format!("notes-{}", release.tag));
            div()
                .flex_1()
                .min_h_0()
                .p_5()
                .text_size(px(14.))
                .line_height(px(20.))
                .child(
                    TextView::markdown(id, release.notes.clone())
                        .selectable(true)
                        .scrollable(true),
                )
        };
        pane.child(head).child(body)
    }
}

impl Render for Changelog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let state = update::read(cx);
        let releases = state.releases.clone();
        let checking = state.status == update::Status::Checking;
        let failed = self_update::failure(cx).or_else(|| {
            (state.status == update::Status::Failed).then(|| "Failed to check updates".into())
        });
        let chosen = self
            .selected
            .as_ref()
            .and_then(|tag| releases.iter().find(|r| &r.tag == tag))
            .or_else(|| releases.first())
            .cloned();

        let behind = releases
            .iter()
            .filter(|r| update::is_newer(r, update::VERSION))
            .count();
        let version = update::shown(update::VERSION);
        let (badge, colour) = match (releases.first(), behind) {
            (None, _) => (format!("{version} · Current"), ui.text_dim),
            (Some(_), 0) => (format!("{version} · Up to date ✓"), ui.success),
            (Some(latest), n) => {
                let unit = if n == 1 { "version" } else { "versions" };
                (
                    format!("{version} · {n} {unit} behind latest {}", latest.label()),
                    ui.warning,
                )
            }
        };

        let head = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_2()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(icon(IconName::Sparkles).size_5().text_color(rgb(ui.accent)))
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .line_height(px(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Changelog"),
                            )
                            .child(widgets::muted(cx).child("Browse what's new in each release")),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(colour))
                    .text_color(rgb(colour))
                    .child(badge),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .children(self_update::label(cx).map(|label| {
                        widgets::button("changelog-update")
                            .primary()
                            .label(label)
                            .on_click(|_, window, cx| self_update::click(window, cx))
                    }))
                    .child(
                        widgets::button("refresh")
                            .icon(icon(IconName::RefreshCw))
                            .label("Check for updates")
                            .loading(checking)
                            .disabled(checking)
                            .on_click(|_, _, cx| update::check(true, cx)),
                    )
                    .child(
                        widgets::icon_button("close-changelog")
                            .icon(icon(IconName::X))
                            .accessibility_label("Close changelog")
                            .tooltip("Close (Esc)")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            );

        let chosen_tag = chosen.as_ref().map_or("", |r| r.tag.as_str()).to_string();
        div()
            .flex()
            .flex_col()
            .h(widgets::dialog_height(window, 640.))
            .child(head)
            .children(
                failed.map(|message| div().px_5().pt_3().child(widgets::error_box(message, cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.list(&releases, &chosen_tag, cx))
                    .child(self.notes(chosen.as_ref(), cx)),
            )
    }
}

pub fn open(tag: Option<String>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| {
        cx.observe(&update::entity(cx), |_, _, cx| cx.notify())
            .detach();
        Changelog { selected: tag }
    });
    widgets::open(&view, 896., true, |_, _, _| {}, window, cx);
    update::check(false, cx);
}

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn iso_times_print_as_dates() {
        assert_eq!(date("2026-05-08T10:00:00Z"), "May 8, 2026");
        assert_eq!(date("soon"), "soon");
    }
}
