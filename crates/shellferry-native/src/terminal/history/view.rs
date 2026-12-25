//! How the History panel looks.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::parse::Entry;
use super::{age, matches, now, HistoryPanel, Load};
use crate::common::{state, theme};

const ROW_HEIGHT: f32 = 40.;

impl HistoryPanel {
    fn row(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let starred = self
            .quick_commands(cx)
            .iter()
            .any(|c| c.command == entry.command);
        let blocked = self.star_blocked(cx);
        // One line per row, so the highlight is computed on the text shown.
        let shown = entry.command.replace('\n', " ⏎ ");
        let highlights: Vec<_> = matches(&shown, &self.search.read(cx).value())
            .into_iter()
            .map(|range| {
                let style = HighlightStyle {
                    color: Some(rgb(ui.warning).into()),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                };
                (range, style)
            })
            .collect();
        let when = if self.favorites {
            "favorite".to_string()
        } else {
            entry.at.map(|at| age(at, now())).unwrap_or_default()
        };
        let (fill, star) = (entry.command.clone(), entry.command.clone());
        let tooltip: SharedString = entry.command.clone().into();
        let star_name = if starred {
            "Remove from favorites"
        } else {
            "Add to favorites"
        };
        div()
            .id(("history-row", index))
            .flex()
            .items_center()
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_1()
            .child(
                theme::focusable(div().id(("history-fill", index)))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(ui.hover)))
                    .child(
                        div()
                            .truncate()
                            .child(StyledText::new(shown).with_highlights(highlights)),
                    )
                    .child(
                        div()
                            .h(px(15.))
                            .text_size(px(10.))
                            .text_color(rgb(ui.text_muted))
                            .child(when),
                    )
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.fill(&fill, window, cx))),
            )
            .child(
                Button::new(("history-star", index))
                    .ghost()
                    .xsmall()
                    .icon(
                        Icon::new(IconName::Star)
                            .when(starred, |icon| icon.text_color(rgb(ui.warning))),
                    )
                    .selected(starred)
                    .disabled(blocked.is_some())
                    .tooltip(blocked.unwrap_or(star_name))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_star(&star, cx))),
            )
    }

    /// What stands in for the list: loading, error or empty.
    fn placeholder(&self, cx: &App) -> Option<AnyElement> {
        let ui = theme::current(cx).ui;
        let message = |text: String, colour: u32| {
            div()
                .p_3()
                .text_color(rgb(colour))
                .child(text)
                .into_any_element()
        };
        let searching = !self.search.read(cx).value().is_empty();
        match &self.load {
            _ if !self.rows.is_empty() => None,
            _ if self.favorites && searching => Some(message(
                "No commands match your search.".into(),
                ui.text_muted,
            )),
            _ if self.favorites => Some(message(
                "No favorites yet. Star a command to keep it here.".into(),
                ui.text_muted,
            )),
            Load::Loading => Some(
                div()
                    .flex()
                    .gap_2()
                    .p_3()
                    .child(Spinner::new().small())
                    .child("Reading history…")
                    .into_any_element(),
            ),
            Load::Failed(error) => Some(message(error.clone(), ui.danger)),
            Load::Ready(_) if searching => Some(message(
                "No commands match your search.".into(),
                ui.text_muted,
            )),
            Load::Ready(_) => Some(message("The history is empty.".into(), ui.text_muted)),
        }
    }
}

impl Render for HistoryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let hidden = match &self.load {
            Load::Ready(history) if history.hidden > 0 => Some(format!(
                "{} {} hidden: may hold secrets.",
                history.hidden,
                if history.hidden == 1 { "line" } else { "lines" }
            )),
            _ => None,
        };
        let tab = |id: &'static str, label: &'static str, favorites: bool| {
            Button::new(id)
                .ghost()
                .xsmall()
                .label(label)
                .selected(self.favorites == favorites)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.favorites = favorites;
                    this.refilter(cx);
                }))
        };
        let tabs = div()
            .flex()
            .gap_1()
            .child(tab("history-all", "All", false))
            .child(tab("history-favorites", "Favorites", true));
        let list = match self.placeholder(cx) {
            Some(placeholder) => placeholder,
            None => {
                let rows = self.rows.clone();
                uniform_list(
                    "history-list",
                    rows.len(),
                    cx.processor(
                        move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                            range.map(|i| this.row(i, &rows[i], cx)).collect::<Vec<_>>()
                        },
                    ),
                )
                .size_full()
                .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(ui.line))
                    .child(Icon::new(IconName::RotateCcwClock).size_4())
                    .child(div().flex_1().child("History"))
                    .child(
                        Button::new("history-refresh")
                            .ghost()
                            .xsmall()
                            .icon(IconName::RefreshCw)
                            .tooltip("Refresh history")
                            .on_click(cx.listener(|this, _, window, cx| this.refresh(window, cx))),
                    )
                    .child(
                        Button::new("history-close")
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .tooltip("Close history")
                            .on_click(|_, _, cx| state::update(cx, |s| s.panel = None)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .child(
                        Input::new(&self.search)
                            .xsmall()
                            .aria_label("Search history"),
                    )
                    .child(tabs),
            )
            .when_some(self.notice.clone(), |d, notice| {
                d.child(
                    div()
                        .px_2()
                        .pb_1()
                        .text_color(rgb(ui.warning))
                        .child(notice),
                )
            })
            .child(div().flex_1().min_h_0().child(list))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .border_t_1()
                    .border_color(rgb(ui.line))
                    .text_size(px(11.))
                    .text_color(rgb(ui.text_muted))
                    .child("Click to fill the terminal, press Enter to run.")
                    .child("Commands of the running session usually appear after logout.")
                    .children(hidden),
            )
    }
}
