//! `SecurityTab.tsx`: the security owner's view, mounted in Settings.

use gpui_kit::*;

use crate::security::{ReportIssue, SecuritySettings};
use crate::shell::bug_report;

struct Mounted(Entity<SecuritySettings>);

pub(super) fn tab(window: &mut Window, cx: &mut App) -> Div {
    let mounted = window.use_keyed_state("security-settings", cx, |window, cx| {
        let view = cx.new(|cx| SecuritySettings::new(window, cx));
        window
            .subscribe(&view, cx, |_, _: &ReportIssue, window, cx| {
                bug_report::open(window, cx)
            })
            .detach();
        Mounted(view)
    });
    div().child(mounted.read(cx).0.clone())
}
