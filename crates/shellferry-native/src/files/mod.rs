//! Owner: files (directory trees, file panes, transfers, bookmarks, file editor).

use gpui_kit::*;

pub struct FilesPane {}

impl FilesPane {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {}
    }
}

impl Render for FilesPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child("SFTP")
    }
}
