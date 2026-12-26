//! `ImportExportModal.tsx`.

mod export;

use std::collections::HashSet;
use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::storage::SavedConnection;

use super::exchange;
use super::widgets::{self, icon};
use crate::common::{connections, jobs};

struct Item {
    conn: SavedConnection,
    selected: bool,
    /// The saved profile with the same host, port and user.
    existing: Option<String>,
}

#[derive(Default)]
struct ImportExport {
    exporting: bool,
    xml: bool,
    overwrite: bool,
    items: Vec<Item>,
    busy: bool,
    /// Saves still running.
    pending: usize,
    saved: usize,
    summary: Option<SharedString>,
    error: Option<SharedString>,
}

fn duplicate_of(conn: &SavedConnection, existing: &[SavedConnection]) -> Option<String> {
    existing
        .iter()
        .find(|e| e.host == conn.host && e.port == conn.port && e.username == conn.username)
        .map(|e| e.id.clone())
}

/// `name`, or `name (n)` if it is taken.
fn free_name(name: &str, taken: &HashSet<String>) -> String {
    let mut candidate = name.to_string();
    let mut n = 1;
    while taken.contains(&candidate) {
        candidate = format!("{name} ({n})");
        n += 1;
    }
    candidate
}

const ROW: f32 = 40.;
const HEAD: f32 = 32.;

/// One line of the preview table, header included, so that the columns line up.
fn columns(
    check: impl IntoElement,
    name: impl IntoElement,
    user: impl IntoElement,
    folder: impl IntoElement,
    bookmarks: impl IntoElement,
    status: impl IntoElement,
) -> Div {
    let cell = |width: f32| div().w(px(width)).flex_shrink_0().min_w_0();
    div()
        .flex()
        // A list item is only as wide as its content without it.
        .w_full()
        .flex_shrink_0()
        .items_center()
        .gap_2()
        .px_2()
        .child(cell(16.).child(check))
        .child(div().flex_1().min_w_0().child(name))
        .child(cell(90.).child(user))
        .child(cell(110.).child(folder))
        .child(cell(68.).child(bookmarks))
        .child(cell(72.).flex().justify_end().child(status))
}

impl ImportExport {
    /// Reads and parses off the UI thread.
    fn read(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.error = None;
        self.summary = None;
        cx.notify();
        jobs::run(
            window,
            cx,
            move || {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                exchange::parse(&name, &text)
            },
            |view, result, _, cx| {
                view.busy = false;
                match result {
                    Ok(list) if list.is_empty() => {
                        view.error = Some("No valid connection profiles found in file.".into())
                    }
                    Ok(list) => {
                        let existing = &connections::read(cx).connections;
                        view.items = list
                            .into_iter()
                            .map(|conn| Item {
                                existing: duplicate_of(&conn, existing),
                                selected: true,
                                conn,
                            })
                            .collect();
                    }
                    Err(error) => {
                        view.error = Some(format!("Failed to parse file: {error}").into())
                    }
                }
                cx.notify();
            },
        );
    }

    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select File".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            let picked = paths.await;
            let _ = view.update_in(cx, |view, window, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        view.read(path, window, cx);
                    }
                }
                Ok(Err(error)) => {
                    view.error = Some(format!("Could not open the file picker: {error}").into());
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let store = connections::read(cx);
        let mut taken: HashSet<String> = store.connections.iter().map(|c| c.name.clone()).collect();
        let existing = store.connections.clone();
        let chosen: Vec<SavedConnection> = self
            .items
            .iter()
            .filter(|item| item.selected)
            .map(|item| {
                let mut conn = item.conn.clone();
                conn.id = String::new();
                match &item.existing {
                    Some(id) if self.overwrite => {
                        conn.id = id.clone();
                        // Neither format is sure to carry them.
                        if let Some(old) = existing.iter().find(|c| &c.id == id) {
                            if conn.quick_commands.is_empty() {
                                conn.quick_commands = old.quick_commands.clone();
                            }
                            conn.original_key_codes |= old.original_key_codes;
                        }
                    }
                    Some(_) => conn.name = free_name(&conn.name, &taken),
                    None => {}
                }
                taken.insert(conn.name.clone());
                conn
            })
            .collect();
        if chosen.is_empty() || self.pending > 0 {
            return;
        }
        self.pending = chosen.len();
        self.saved = 0;
        self.error = None;
        cx.notify();
        // ponytail: each save rewrites the whole file; batch it if imports reach thousands.
        for conn in chosen {
            let view = cx.entity();
            connections::save(conn, cx, move |result, cx| {
                view.update(cx, |view, cx| view.one_saved(result.map(drop), cx));
            });
        }
    }

    fn one_saved(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.pending -= 1;
        match result {
            Ok(()) => self.saved += 1,
            Err(error) => self.error = Some(format!("Import error: {error}").into()),
        }
        if self.pending == 0 {
            self.summary =
                Some(format!("Successfully imported {} connection(s).", self.saved).into());
            self.items.clear();
        }
        cx.notify();
    }

    fn drop_zone(&self, cx: &mut Context<Self>) -> Div {
        let ui = widgets::ui(cx);
        let zone = div()
            .id("drop-zone")
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .p_8()
            .rounded_xl()
            .border_2()
            .border_dashed()
            .border_color(rgb(ui.line))
            .bg(rgb(ui.app))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(rgb(ui.accent)))
            .on_drop(cx.listener(|view, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    view.read(path.clone(), window, cx);
                }
            }))
            .child(icon(IconName::Upload).size_8().text_color(rgb(ui.accent)))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Drag and drop FileZilla XML or ShellFerry JSON file"),
            )
            .child(widgets::muted(cx).child(
                "Supports FileZilla Site Manager export (.xml) and ShellFerry / OpenTerm backups \
                 (.json)",
            ))
            .child(
                widgets::button("select-file")
                    .primary()
                    .label("Select File")
                    .loading(self.busy)
                    .disabled(self.busy)
                    .on_click(cx.listener(|view, _, window, cx| view.pick(window, cx))),
            );
        div().flex().flex_col().gap_4().child(zone)
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let ui = widgets::ui(cx);
        let item = &self.items[ix];
        let conn = &item.conn;
        let (status, colour) = if item.existing.is_some() {
            ("Duplicate", ui.warning)
        } else {
            ("New", ui.success)
        };
        let text = |text: String| div().truncate().child(text);
        let bookmarks = match conn.bookmarks.len() {
            0 => "—".to_string(),
            n => n.to_string(),
        };
        let check = Checkbox::new(("item", ix))
            .xsmall()
            .accessibility_label(format!("Import {}", conn.name))
            .checked(item.selected)
            .on_click(cx.listener(move |view, checked, _, cx| {
                view.items[ix].selected = *checked;
                cx.notify();
            }));
        let name = div().child(text(conn.name.clone())).child(
            widgets::muted(cx)
                .truncate()
                .child(format!("{}:{}", conn.host, conn.port)),
        );
        columns(
            check,
            name,
            text(conn.username.clone()),
            text(conn.folder.clone().unwrap_or_else(|| "—".into())),
            text(bookmarks),
            div().text_color(rgb(colour)).child(status),
        )
        .h(px(ROW))
        .border_b_1()
        .border_color(rgb(ui.line))
    }

    fn review(&self, cx: &mut Context<Self>) -> Div {
        let ui = widgets::ui(cx);
        let selected = self.items.iter().filter(|i| i.selected).count();
        let all = selected == self.items.len();
        let strategies = [
            "Rename duplicates (suffix 1)".into(),
            "Overwrite existing".into(),
        ];
        let view = cx.entity();
        let bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        Checkbox::new("select-all")
                            .xsmall()
                            .label(format!("Select All ({})", self.items.len()))
                            .checked(all)
                            .on_click(cx.listener(|view, checked, _, cx| {
                                for item in &mut view.items {
                                    item.selected = *checked;
                                }
                                cx.notify();
                            })),
                    )
                    .child(widgets::muted(cx).child(format!("{selected} selected"))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child("Duplicates:")
                    .child(widgets::dropdown(
                        "duplicates",
                        "Duplicates",
                        strategies.to_vec(),
                        Some(usize::from(self.overwrite)),
                        move |ix, _, cx| {
                            view.update(cx, |view, cx| {
                                view.overwrite = ix == 1;
                                cx.notify();
                            })
                        },
                    )),
            );
        let count = self.items.len();
        let head = columns(
            div(),
            "Name & Host",
            "User",
            "Folder",
            "Bookmarks",
            "Status",
        )
        .h(px(HEAD))
        .bg(rgb(ui.surface_subtle))
        .border_b_1()
        .border_color(rgb(ui.line))
        .font_weight(FontWeight::MEDIUM);
        let table = div()
            .flex()
            .flex_col()
            .h(px((count as f32 * ROW).min(256.) + HEAD + 2.))
            .rounded_lg()
            .bg(rgb(ui.app))
            .border_1()
            .border_color(rgb(ui.line))
            .overflow_hidden()
            .child(head)
            .child(
                uniform_list(
                    "import-items",
                    count,
                    cx.processor(|view, range: std::ops::Range<usize>, _, cx| {
                        range.map(|ix| view.row(ix, cx)).collect::<Vec<_>>()
                    }),
                )
                .w_full()
                .flex_1()
                .min_h_0(),
            );
        let actions = div()
            .flex()
            .justify_between()
            .child(
                Button::new("different-file")
                    .link()
                    .xsmall()
                    .label("Select different file")
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.items.clear();
                        cx.notify();
                    })),
            )
            .child(
                widgets::button("run-import")
                    .primary()
                    .icon(icon(IconName::Upload))
                    .label(if self.pending > 0 {
                        "Importing...".to_string()
                    } else {
                        format!("Import {selected} Connections")
                    })
                    .loading(self.pending > 0)
                    .disabled(self.pending > 0 || selected == 0)
                    .on_click(cx.listener(|view, _, _, cx| view.import(cx))),
            );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(bar)
            .child(table)
            .child(actions)
    }
}

impl Render for ImportExport {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let tab = |id: &'static str,
                   exporting: bool,
                   glyph: IconName,
                   label: &'static str,
                   cx: &mut Context<Self>| {
            let selected = self.exporting == exporting;
            let ui = widgets::ui(cx);
            // The React tabs: underlined when selected.
            div()
                .border_b_2()
                .border_color(if selected {
                    Hsla::from(rgb(ui.accent))
                } else {
                    transparent_black()
                })
                .child(
                    widgets::button(id)
                        .ghost()
                        .h(px(40.))
                        .px_0()
                        .icon(icon(glyph))
                        .label(label)
                        .toggled(selected)
                        .text_color(rgb(if selected { ui.accent } else { ui.text_dim }))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.exporting = exporting;
                            view.error = None;
                            view.summary = None;
                            cx.notify();
                        })),
                )
        };
        let tabs = div()
            .flex()
            .gap_6()
            .px_5()
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(tab(
                "tab-import",
                false,
                IconName::Upload,
                "Import (FileZilla XML / JSON)",
                cx,
            ))
            .child(tab(
                "tab-export",
                true,
                IconName::Download,
                "Export Connections",
                cx,
            ));
        let content = if self.exporting {
            self.export_tab(cx)
        } else if self.items.is_empty() {
            self.drop_zone(cx)
        } else {
            self.review(cx)
        };
        div()
            .child(widgets::dialog_header(
                Some(IconName::Layers),
                "Import & Export Connections",
                None,
                widgets::close_top(),
                cx,
            ))
            .child(tabs)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_5()
                    .when_some(self.error.clone(), |body, error| {
                        body.child(widgets::error_box(error, cx))
                    })
                    .child(content)
                    .when_some(self.summary.clone(), |body, summary| {
                        body.child(
                            div()
                                .flex()
                                .gap_2()
                                .text_color(rgb(ui.success))
                                .child(icon(IconName::Check))
                                .child(summary),
                        )
                    }),
            )
    }
}

pub fn open(window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| ImportExport::default());
    widgets::open(&view, 672., true, |_, _, _| {}, window, cx);
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::free_name;

    #[test]
    fn taken_names_get_a_number() {
        let taken = HashSet::from(["web".to_string(), "web (1)".to_string()]);
        assert_eq!(free_name("web", &taken), "web (2)");
        assert_eq!(free_name("db", &taken), "db");
    }
}
