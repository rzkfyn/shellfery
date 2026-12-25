//! `Osc7SetupModal.tsx`: the snippets that make a remote shell report its folder.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{self, icon};

const SPECS_URL: &str = "https://iterm2.com/documentation-escape-codes.html";

/// `(name, instruction, snippet)`.
const SHELLS: [(&str, &str, &str); 3] = [
    (
        "Bash",
        "Add to ~/.bashrc on the remote server, then run source ~/.bashrc.",
        r#"osc7_cwd() {
  printf "\033]7;file://%s%s\033\\" "$HOSTNAME" "$PWD"
}
PROMPT_COMMAND="osc7_cwd; $PROMPT_COMMAND""#,
    ),
    (
        "Zsh",
        "Add to ~/.zshrc on the remote server, then run source ~/.zshrc.",
        r#"chpwd_osc7() {
  print -n "\e]7;file://${HOST}${PWD}\a"
}
autoload -Uz add-zsh-hook
add-zsh-hook chpwd chpwd_osc7"#,
    ),
    (
        "Fish",
        "Add to ~/.config/fish/config.fish on the remote server.",
        r#"function emit_osc7 --on-variable PWD
  printf '\e]7;file://%s%s\e\\' (hostname) $PWD
end"#,
    ),
];

struct Guide {
    shell: usize,
    copied: Option<Task<()>>,
}

impl Render for Guide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let (_, instruction, snippet) = SHELLS[self.shell];
        let copied = self.copied.is_some();
        let tabs = div()
            .flex()
            .gap_1p5()
            .children(SHELLS.iter().enumerate().map(|(ix, (name, _, _))| {
                let selected = self.shell == ix;
                Button::new(*name)
                    .small()
                    .flex_1()
                    .map(|b| if selected { b.primary() } else { b.ghost() })
                    .label(*name)
                    .selected(selected)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.shell = ix;
                        view.copied = None;
                        cx.notify();
                    }))
            }));
        div()
            .child(widgets::dialog_header(
                Some(IconName::Terminal),
                "Remote Shell OSC 7 Setup",
                None,
                widgets::close_top(),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_5()
                    .child(
                        "SSH connections require remote shells to emit OSC 7 escape sequences to \
                         notify ShellFerry of directory changes. Add the configuration snippet \
                         below to your remote shell profile.",
                    )
                    .child(tabs)
                    .child(widgets::muted(cx).child(instruction))
                    .child(
                        div()
                            .p_3()
                            .rounded_lg()
                            .bg(rgb(ui.app))
                            .border_1()
                            .border_color(rgb(ui.line))
                            .font_family(widgets::MONO)
                            .child(snippet),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(
                                Button::new("copy-snippet")
                                    .primary()
                                    .small()
                                    .icon(icon(if copied {
                                        IconName::Check
                                    } else {
                                        IconName::Copy
                                    }))
                                    .label(if copied { "Copied!" } else { "Copy Snippet" })
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            snippet.to_string(),
                                        ));
                                        view.copied = Some(cx.spawn(async move |view, cx| {
                                            cx.background_executor()
                                                .timer(Duration::from_secs(2))
                                                .await;
                                            let _ = view.update(cx, |view, cx| {
                                                view.copied = None;
                                                cx.notify();
                                            });
                                        }));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("osc7-specs")
                                    .link()
                                    .small()
                                    .icon(icon(IconName::ExternalLink))
                                    .label("OSC 7 Specs")
                                    .on_click(|_, _, cx| cx.open_url(SPECS_URL)),
                            ),
                    ),
            )
    }
}

pub fn open(window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| Guide {
        shell: 0,
        copied: None,
    });
    widgets::open(&view, 512., true, |_, _, _| {}, window, cx);
}
