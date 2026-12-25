//! The "Export Connections" tab.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::paths;

use super::ImportExport;
use crate::common::{connections, jobs};
use crate::shell::widgets::{self, icon};
use crate::shell::{dashboard, exchange};

impl ImportExport {
    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = connections::read(cx).connections.clone();
        let xml = self.xml;
        let days = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let (year, month, day) = dashboard::civil_date(days);
        let name = if xml {
            format!("shellferry-filezilla-{year}-{month:02}-{day:02}.xml")
        } else {
            format!("shellferry-backup-{year}-{month:02}-{day:02}.json")
        };
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_default();
        let target = cx.prompt_for_new_path(&home, Some(&name));
        self.error = None;
        self.summary = None;
        cx.spawn_in(window, async move |view, cx| {
            let picked = target.await;
            let _ = view.update_in(cx, |view, window, cx| match picked {
                Ok(Ok(Some(path))) => jobs::run(
                    window,
                    cx,
                    move || {
                        let text = if xml {
                            exchange::to_filezilla(&list)
                        } else {
                            exchange::to_json(&list)?
                        };
                        paths::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())?;
                        Ok::<_, String>((list.len(), path))
                    },
                    |view, result, _, cx| {
                        match result {
                            Ok((n, path)) => {
                                view.summary = Some(
                                    format!("Exported {n} profile(s) to {}", path.display()).into(),
                                )
                            }
                            Err(error) => {
                                view.error = Some(format!("Export failed: {error}").into())
                            }
                        }
                        cx.notify();
                    },
                ),
                Ok(Err(error)) => {
                    view.error = Some(format!("Could not open the file picker: {error}").into());
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    pub(super) fn export_tab(&self, cx: &mut Context<Self>) -> Div {
        let count = connections::read(cx).connections.len();
        let format = |id: &'static str,
                      xml: bool,
                      glyph: IconName,
                      title: &'static str,
                      text: &'static str,
                      note: &'static str,
                      cx: &mut Context<Self>| {
            let selected = self.xml == xml;
            let ui = widgets::ui(cx);
            Button::new(id)
                .outline()
                .flex_1()
                .h_auto()
                .p_4()
                .selected(selected)
                .accessibility_label(title)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap_1()
                        .w(px(250.))
                        .whitespace_normal()
                        .child(icon(glyph).size_5().text_color(rgb(ui.accent)))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(widgets::muted(cx).child(text))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .text_color(rgb(ui.accent))
                                .when(selected, |d| d.child(icon(IconName::Check)))
                                .child(note),
                        ),
                )
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.xml = xml;
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(format!(
                "Export all {count} saved server profiles for backup or use in other applications."
            ))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(format(
                        "format-json",
                        false,
                        IconName::FileCode,
                        "ShellFerry Backup (.json)",
                        "Complete backup including folders, SFTP directory bookmarks, and \
                         connection parameters.",
                        "Recommended",
                        cx,
                    ))
                    .child(format(
                        "format-xml",
                        true,
                        IconName::Server,
                        "FileZilla Site Manager (.xml)",
                        "Export in FileZilla3 XML format compatible with FileZilla Site Manager \
                         import.",
                        "FileZilla Format",
                        cx,
                    )),
            )
            .child(
                div().flex().justify_end().child(
                    Button::new("export")
                        .primary()
                        .small()
                        .icon(icon(IconName::Download))
                        .label(if self.xml {
                            "Download XML Export"
                        } else {
                            "Download JSON Export"
                        })
                        .disabled(count == 0)
                        .on_click(cx.listener(|view, _, window, cx| view.export(window, cx))),
                ),
            )
    }
}
