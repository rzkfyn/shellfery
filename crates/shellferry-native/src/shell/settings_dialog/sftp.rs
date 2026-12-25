//! `SftpTab.tsx`.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{section, SettingsDialog};
use crate::common::settings::{self, DoubleClickAction, FileEditor, Settings, ViewMode};
use crate::shell::osc7;
use crate::shell::widgets::{self, icon};

impl SettingsDialog {
    pub(super) fn sftp(&self, cx: &mut Context<Self>) -> Div {
        let now = settings::get(cx).clone();
        let line = widgets::ui(cx).line;
        let view = widgets::choices(
            &[
                ("Terminal Only", ViewMode::Terminal),
                ("Split (Terminal + SFTP)", ViewMode::Split),
                ("SFTP Only", ViewMode::Sftp),
            ],
            now.default_view_mode,
            |mode, _, cx| settings::update(cx, |s| s.default_view_mode = mode),
        );
        let double_click = widgets::choices(
            &[
                ("Transfer to Opposite Pane", DoubleClickAction::Transfer),
                ("Open in Built-in Editor", DoubleClickAction::Edit),
            ],
            now.file_double_click_action,
            |action, _, cx| settings::update(cx, |s| s.file_double_click_action = action),
        );
        let editor = widgets::choices(
            &[
                ("Built-in Editor", FileEditor::Builtin),
                ("OS Default App", FileEditor::System),
                ("Custom Command", FileEditor::Custom),
            ],
            now.file_editor_type,
            |editor, _, cx| settings::update(cx, |s| s.file_editor_type = editor),
        );
        let toggle = |id,
                      title: &'static str,
                      description: &'static str,
                      checked,
                      store: fn(&mut Settings, bool)| {
            widgets::setting_row(
                title,
                description,
                widgets::switch(id, title, checked, move |value, _, cx| {
                    settings::update(cx, |s| store(s, value))
                }),
                cx,
            )
            .pt_3()
            .border_t_1()
            .border_color(rgb(line))
        };
        let guide = Button::new("osc7-guide")
            .ghost()
            .xsmall()
            .icon(icon(IconName::CircleQuestionMark))
            .label("Shell setup guide")
            .tooltip("View remote shell setup guide")
            .on_click(|_, window, cx| osc7::open(window, cx));

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                widgets::field("Default View Mode", view).child(
                    widgets::muted(cx)
                        .child("Layout to open automatically when connecting to an SSH profile."),
                ),
            )
            .child(section(
                "Double-Click File Action",
                "Action executed when double-clicking a file in file panes (directories always \
                 navigate).",
                double_click,
                cx,
            ))
            .child(section(
                "Default File Editor",
                "Choose built-in CodeMirror editor or launch an external application.",
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(editor)
                    .when(now.file_editor_type == FileEditor::Custom, |d| {
                        d.child(Input::new(&self.editor_command).small())
                    }),
                cx,
            ))
            .child(toggle(
                "hidden-files",
                "Show Hidden Files (Dotfiles)",
                "Display files and directories starting with a dot",
                now.sftp_show_hidden_files,
                |s, v| s.sftp_show_hidden_files = v,
            ))
            .child(toggle(
                "sync-to-terminal",
                "Sync SFTP to Terminal",
                "Send cd command to active terminal when navigating remote folders",
                now.sftp_sync_to_terminal,
                |s, v| s.sftp_sync_to_terminal = v,
            ))
            .child(toggle(
                "sync-from-terminal",
                "Sync Terminal to SFTP",
                "Follow terminal working directory via OSC 7 escape sequences",
                now.sftp_sync_from_terminal,
                |s, v| s.sftp_sync_from_terminal = v,
            ))
            .child(div().child(guide))
    }
}
