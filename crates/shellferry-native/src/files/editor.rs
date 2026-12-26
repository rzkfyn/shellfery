//! The built-in editor, in a dialog.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, EditorState, InputEvent};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::{local_fs, sftp};

use super::view::icon_button;
use super::{paths, FilesPane};
use crate::common::{jobs, state, theme};

/// Same as the backend of the Tauri app.
const MAX_BYTES: usize = 2 * 1024 * 1024;

/// The highlighter for a file name; plain text where there is no grammar.
fn language(path: &str) -> &'static str {
    let name = paths::basename(path).to_ascii_lowercase();
    if matches!(
        name.as_str(),
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".bash_logout"
    ) || name.starts_with(".env")
    {
        return "bash";
    }
    if name == "cargo.lock" {
        return "toml";
    }
    match name.rsplit('.').next().unwrap_or_default() {
        "sh" | "bash" | "zsh" | "ksh" | "csh" | "env" => "bash",
        "toml" => "toml",
        "lua" => "lua",
        "go" => "go",
        "json" | "jsonc" | "json5" => "json",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "py" | "pyw" => "python",
        "html" | "htm" => "html",
        "css" | "scss" | "less" => "css",
        "yaml" | "yml" => "yaml",
        "rs" => "rust",
        "sql" => "sql",
        "md" | "markdown" => "markdown",
        _ => "text",
    }
}

type Saved = dyn Fn(Option<String>, &mut Window, &mut App);

struct FileEditor {
    input: Entity<EditorState>,
    path: String,
    /// `None` for a local file.
    session: Option<String>,
    /// The text as last read or written.
    original: SharedString,
    lines: usize,
    characters: usize,
    dirty: bool,
    loading: bool,
    saving: bool,
    error: Option<String>,
    saved: Rc<Saved>,
}

impl FileEditor {
    fn changed(&mut self, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value();
        self.lines = value.split('\n').count();
        self.characters = value.chars().count();
        self.dirty = value != self.original;
        cx.notify();
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (path, session) = (self.path.clone(), self.session.clone());
        let core = state::core(cx);
        jobs::run(
            window,
            cx,
            move || match session {
                Some(id) => sftp::read_sftp_text_file(&core.sessions, &id, &path, MAX_BYTES),
                None => local_fs::read_local_text_file(&path, MAX_BYTES),
            },
            |this, result, window, cx| {
                this.loading = false;
                match result {
                    Ok(text) => {
                        this.input.update(cx, |input, cx| {
                            input.set_value(text, window, cx);
                            input.focus(window, cx);
                        });
                        this.original = this.input.read(cx).value();
                        this.changed(cx);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            },
        );
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dirty || self.saving || self.loading {
            return;
        }
        self.saving = true;
        self.error = None;
        let text = self.input.read(cx).value();
        let (path, session) = (self.path.clone(), self.session.clone());
        let core = state::core(cx);
        cx.notify();
        jobs::run(
            window,
            cx,
            move || {
                match session {
                    Some(id) => sftp::write_sftp_text_file(&core.sessions, &id, &path, &text),
                    None => local_fs::write_local_text_file(&path, &text),
                }
                .map(|()| text)
            },
            |this, result, window, cx| {
                this.saving = false;
                match result {
                    Ok(text) => {
                        this.original = text;
                        this.changed(cx);
                        (this.saved.clone())(this.session.clone(), window, cx);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            },
        );
    }

    /// True if the editor may close now; otherwise asks about the unsaved changes.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.saving {
            return false;
        }
        if !self.dirty {
            return true;
        }
        window.open_alert_dialog(cx, |alert, _, _| {
            alert
                .title("Unsaved Changes")
                .description("You have unsaved changes. Discard and close this file?")
                .button_props(
                    gpui_kit::component::dialog::DialogButtonProps::default()
                        .ok_text("Discard & Close")
                        .ok_variant(gpui_kit::component::button::ButtonVariant::Danger)
                        .show_cancel(true),
                )
                .on_ok(|_, window, cx| {
                    // This alert, then the editor under it.
                    window.close_dialog(cx);
                    window.defer(cx, |window, cx| window.close_dialog(cx));
                    false
                })
        });
        false
    }
}

impl Render for FileEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let name = paths::basename(&self.path).to_string();
        let height = (window.viewport_size().height * 0.85 - px(80.)).max(px(200.));
        div()
            .flex()
            .flex_col()
            .h(height)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.secondary(cx) && event.keystroke.key == "s" {
                    cx.stop_propagation();
                    this.save(window, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .pb_2()
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .gap_2()
                            .font_family("monospace")
                            .child(div().flex_shrink_0().child(if self.dirty {
                                format!("{name} *")
                            } else {
                                name
                            }))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(rgb(ui.text_muted))
                                    .child(format!("({})", self.path)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("save")
                                    .primary()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Save))
                                    .label("Save")
                                    .tooltip("Save (Ctrl+S)")
                                    .loading(self.saving)
                                    .disabled(!self.dirty || self.loading)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                                    ),
                            )
                            .child(
                                icon_button("close-editor", IconName::X, "Close editor").on_click(
                                    cx.listener(|this, _, window, cx| {
                                        if this.may_close(window, cx) {
                                            window.close_dialog(cx);
                                        }
                                    }),
                                ),
                            ),
                    ),
            )
            .when_some(self.error.clone(), |d, error| {
                d.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(rgba((ui.danger << 8) | 0x1f))
                        .text_color(rgb(ui.danger))
                        .truncate()
                        .child(error),
                )
            })
            .child(if self.loading {
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(Spinner::new().small())
                    .child("Loading file contents...")
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .child(
                        Editor::new(&self.input)
                            .h(relative(1.))
                            .readonly(self.saving),
                    )
                    .into_any_element()
            })
            .child(
                div()
                    .flex()
                    .justify_between()
                    .pt_1()
                    .border_t_1()
                    .border_color(rgb(ui.line))
                    .font_family("monospace")
                    .text_size(px(11.))
                    .text_color(rgb(ui.text_muted))
                    .child(format!(
                        "{} lines | {} characters",
                        self.lines, self.characters
                    ))
                    .child("UTF-8 | LF"),
            )
    }
}

/// `saved` runs after each successful save, with the session it was saved to.
pub fn open(
    path: String,
    session: Option<String>,
    window: &mut Window,
    cx: &mut Context<FilesPane>,
    saved: impl Fn(Option<String>, &mut Window, &mut App) + 'static,
) {
    let editor = cx.new(|cx| {
        let input = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language(&path))
                .line_number(true)
                .searchable(true)
        });
        cx.subscribe(&input, |this: &mut FileEditor, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.changed(cx);
            }
        })
        .detach();
        let mut editor = FileEditor {
            input,
            path,
            session,
            original: SharedString::default(),
            lines: 1,
            characters: 0,
            dirty: false,
            loading: true,
            saving: false,
            error: None,
            saved: Rc::new(saved),
        };
        editor.load(window, cx);
        editor
    });
    window.open_dialog(cx, move |dialog, window, _| {
        let closing = editor.clone();
        dialog
            .w((window.viewport_size().width - px(64.)).min(px(896.)))
            .margin_top(px(24.))
            .close_button(false)
            .overlay_closable(false)
            // Enter belongs to the text.
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, window, cx| closing.update(cx, |e, cx| e.may_close(window, cx)))
            .child(editor.clone())
    });
}

#[cfg(test)]
mod tests {
    use super::language;

    #[test]
    fn languages_follow_the_file_name() {
        assert_eq!(language("/srv/.env.production"), "bash");
        assert_eq!(language(r"C:\a\Cargo.lock"), "toml");
        assert_eq!(language("x.YML"), "yaml");
        assert_eq!(language("nginx.conf"), "text");
    }
}
