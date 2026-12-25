//! One dialog at a time on the first launch: theme picker, then the offer to copy the Tauri
//! app's connections, then privacy consent. The offer also starts from Settings.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{Cancel, DialogId};
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::legacy_import::{self, Outcome, Source};
use super::widgets;
use super::{dialogs, privacy, theme_picker};
use crate::common::{connections, jobs, settings, state};

pub fn run(window: &mut Window, cx: &mut App) {
    if super::locked(cx) {
        return;
    }
    if !settings::get(cx).theme_picked {
        theme_picker::open(
            |window, cx| {
                settings::update(cx, |s| s.theme_picked = true);
                window.defer(cx, run);
            },
            window,
            cx,
        );
    } else if !settings::get(cx).import_offered {
        settings::update(cx, |s| s.import_offered = true);
        find(false, window, cx);
    } else if !settings::get(cx).privacy_acknowledged {
        privacy::open(window, cx);
    }
}

/// The Settings button.
pub fn offer_import(window: &mut Window, cx: &mut App) {
    find(true, window, cx);
}

/// Looks for the other app's files off the UI thread. On first launch, finding none is silent.
fn find(asked: bool, window: &mut Window, cx: &mut App) {
    let found = jobs::blocking(legacy_import::find);
    window
        .spawn(cx, async move |cx| {
            let Some(found) = found.await else { return };
            let _ = cx.update(|window, cx| match found {
                Some(source) => offer(source, !asked, window, cx),
                None if asked => dialogs::confirm(
                    "Import from ShellFerry",
                    "No saved connections of the ShellFerry app were found on this computer.",
                    "OK",
                    false,
                    |_, _| {},
                    window,
                    cx,
                ),
                None => run(window, cx),
            });
        })
        .detach();
}

struct Offer {
    source: Source,
    /// Carry on with the first launch when closed.
    then_next: bool,
    busy: bool,
    replace: bool,
    done: Option<SharedString>,
    error: Option<SharedString>,
    focus: FocusHandle,
    dialog: Option<DialogId>,
}

impl Offer {
    fn close(&mut self, window: &mut Window, cx: &mut App) {
        if self.busy {
            return;
        }
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
            if self.then_next {
                window.defer(cx, run);
            }
        }
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.done.is_some() {
            return self.close(window, cx);
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let (source, replace) = (self.source.clone(), self.replace);
        let vault = state::core(cx).vault;
        jobs::run(
            window,
            cx,
            jobs::locked(move || legacy_import::copy(&source, &vault, replace)),
            |view, result, _, cx| {
                view.busy = false;
                match result {
                    Ok(Outcome::NeedsReplace) => view.replace = true,
                    Ok(Outcome::Vault) => {
                        view.done =
                            Some("Vault copied. Unlock it with the same master password.".into())
                    }
                    Ok(Outcome::Added(n)) => {
                        view.done = Some(format!("Copied {n} saved connection(s).").into())
                    }
                    Err(error) => view.error = Some(error.into()),
                }
                connections::load(cx);
                cx.notify();
            },
        );
    }
}

impl Render for Offer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let done = self.done.is_some();
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .when_some(self.error.clone(), |body, error| {
                body.child(widgets::error_box(error, cx))
            })
            .map(|body| match self.done.clone() {
                Some(message) => body.child(message),
                None => body
                    .child(
                        "Copy the saved connections of the ShellFerry app on this computer? Its \
                         files are only read, never changed or removed.",
                    )
                    .when(self.source.encrypted, |body| {
                        body.child(
                            "They are in an encrypted vault. It is copied as it is, so the same \
                             master password opens the copy.",
                        )
                    })
                    .child(
                        "Two-factor (TOTP) and biometric secrets are not copied. Set them up \
                         again in this app.",
                    )
                    .child(widgets::muted(cx).child("You can also do this later from Settings.")),
            })
            .when(self.replace && !done, |body| {
                body.child(widgets::error_box(
                    "This app already has saved connections. Copying the vault replaces them; the \
                     old file is kept beside it with \"replaced\" in its name.",
                    cx,
                ))
            });
        let footer = widgets::dialog_footer(cx)
            .when(!done, |footer| {
                footer.child(
                    Button::new("not-now")
                        .outline()
                        .small()
                        .label("Not now")
                        .disabled(self.busy)
                        .on_click(cx.listener(|view, _, window, cx| view.close(window, cx))),
                )
            })
            .child(
                Button::new("copy")
                    .small()
                    .map(|b| {
                        if self.replace && !done {
                            b.danger()
                        } else {
                            b.primary()
                        }
                    })
                    .label(match (done, self.busy, self.replace) {
                        (true, ..) => "Done",
                        (_, true, _) => "Copying...",
                        (_, _, true) => "Replace",
                        _ => "Copy connections",
                    })
                    .loading(self.busy)
                    .disabled(self.busy)
                    .on_click(cx.listener(|view, _, window, cx| view.copy(window, cx))),
            );
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|view, _: &Cancel, window, cx| view.close(window, cx)))
            .child(widgets::dialog_header(
                Some(IconName::Download),
                "Import from ShellFerry",
                None,
                None,
                cx,
            ))
            .child(body)
            .child(footer)
    }
}

fn offer(source: Source, then_next: bool, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| Offer {
        source,
        then_next,
        busy: false,
        replace: false,
        done: None,
        error: None,
        focus: cx.focus_handle(),
        dialog: None,
    });
    let id = widgets::open(&view, 448., false, Offer::copy, window, cx);
    let focus = view.update(cx, |view, _| {
        view.dialog = Some(id);
        view.focus.clone()
    });
    focus.focus(window, cx);
}
