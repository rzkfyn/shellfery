//! The context menu of a row, or of the empty space below the rows.

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::Icon;
use gpui_kit::*;
use shellferry_core::models::FileEntry;

use super::{FilesPane, Side};

fn item(
    view: &WeakEntity<FilesPane>,
    label: impl Into<SharedString>,
    icon: IconName,
    run: impl Fn(&mut FilesPane, &mut Window, &mut Context<FilesPane>) + 'static,
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label)
        .icon(Icon::new(icon))
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |this, cx| run(this, window, cx));
        })
}

impl FilesPane {
    pub(super) fn context_menu(
        &self,
        side: Side,
        menu: PopupMenu,
        view: WeakEntity<Self>,
    ) -> PopupMenu {
        let pane = self.pane(side);
        let target = self.ui(side).menu_target.as_deref();
        let Some(entry) = target.and_then(|path| pane.entry(path)).cloned() else {
            return menu
                .item(item(
                    &view,
                    "New File",
                    IconName::FilePlus,
                    move |this, window, cx| this.new_entry(side, false, window, cx),
                ))
                .item(item(
                    &view,
                    "New Folder",
                    IconName::FolderPlus,
                    move |this, window, cx| this.new_entry(side, true, window, cx),
                ))
                .item(item(
                    &view,
                    "Refresh",
                    IconName::RotateCw,
                    move |this, window, cx| this.refresh_or_home(side, window, cx),
                ));
        };

        let targets: Vec<FileEntry> = pane.targets(&entry.path);
        let many = targets.len() > 1;
        let count = targets.len();
        let suffix = if many {
            format!(" {count} Items")
        } else {
            String::new()
        };
        let title = if many {
            format!("{count} items selected")
        } else {
            entry.name.clone()
        };
        let mut menu = menu.item(PopupMenuItem::label(title));

        // Edit, rename and permissions only make sense for one item.
        if !entry.is_dir {
            let e = entry.clone();
            menu = menu.item(
                item(
                    &view,
                    "Edit File",
                    IconName::FilePen,
                    move |this, window, cx| this.edit(side, e.clone(), window, cx),
                )
                .disabled(many),
            );
            let e = entry.clone();
            menu = menu.item(
                item(
                    &view,
                    "Open in External Editor",
                    IconName::ExternalLink,
                    move |this, window, cx| this.open_external(side, e.clone(), window, cx),
                )
                .disabled(many),
            );
        }
        if self.session.is_some() {
            let paths: Vec<String> = targets.iter().map(|e| e.path.clone()).collect();
            let (verb, icon) = match side {
                Side::Local => ("Upload", IconName::ArrowUpFromLine),
                Side::Remote => ("Download", IconName::ArrowDownToLine),
            };
            menu = menu.item(item(
                &view,
                format!("{verb}{suffix}"),
                icon,
                move |this, window, cx| {
                    this.transfer(side == Side::Local, paths.clone(), None, window, cx)
                },
            ));
        }
        let e = entry.clone();
        menu = menu.item(
            item(
                &view,
                "Rename",
                IconName::Pencil,
                move |this, window, cx| this.rename(side, e.clone(), window, cx),
            )
            .disabled(many),
        );
        if side == Side::Remote {
            let e = entry.clone();
            menu = menu.item(
                item(
                    &view,
                    "Permissions",
                    IconName::Shield,
                    move |this, window, cx| this.chmod(e.clone(), window, cx),
                )
                .disabled(many),
            );
        }
        if entry.is_dir && self.session.is_some() {
            let e = entry.clone();
            menu = menu.item(
                item(
                    &view,
                    "Bookmark Folder",
                    IconName::Bookmark,
                    move |this, window, cx| this.bookmark_folder(side, e.clone(), window, cx),
                )
                .disabled(many),
            );
        }
        let joined = targets
            .iter()
            .map(|e| e.path.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let (paths_label, files_label) = if many {
            ("Copy Paths", "Copy Files (Ctrl+C)")
        } else {
            ("Copy Path", "Copy File (Ctrl+C)")
        };
        menu.item(item(&view, paths_label, IconName::Copy, move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(joined.clone()))
        }))
        .item(item(
            &view,
            files_label,
            IconName::Copy,
            move |this, window, cx| this.copy_files(side, window, cx),
        ))
        .separator()
        .item(item(
            &view,
            format!("Delete{suffix}"),
            IconName::Trash,
            move |this, window, cx| this.delete(side, targets.clone(), window, cx),
        ))
    }
}
