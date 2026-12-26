#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod common;
mod files;
mod security;
mod shell;
mod terminal;

use std::time::{Duration, Instant};

use gpui_kit::*;
use shellferry_core::paths;

use common::layout::Layout;
use common::{connections, events, settings, single_instance, state, theme};

/// Never the Tauri app's identifier: the two must not share files or keyring entries.
const IDENTIFIER: &str = "io.github.rzkfyn.shellferry.native";

fn main() {
    // First: everything below reads or writes under it.
    paths::set_identifier(IDENTIFIER);

    let args: Vec<_> = std::env::args_os().collect();
    if let [_, flag, setup, exe] = args.as_slice() {
        if flag == shell::APPLY_UPDATE {
            return shell::apply_update(setup, exe);
        }
    }
    // The version that started this one may still be on its way out.
    let patience = Instant::now() + Duration::from_secs(30);
    let restarted = args
        .iter()
        .any(|a| a == shell::AFTER_UPDATE || a == shell::UPDATE_FAILED);
    let acquired = loop {
        let acquired = paths::config_dir()
            .and_then(|dir| single_instance::acquire(&dir).map_err(|e| e.to_string()));
        if !(restarted && matches!(acquired, Ok(None)) && Instant::now() < patience) {
            break acquired;
        }
        std::thread::sleep(Duration::from_millis(200));
    };

    let instance = match acquired {
        Ok(Some(instance)) => Some(instance),
        Ok(None) => return,
        // Better two windows than none.
        Err(e) => {
            eprintln!("[ShellFerry] single instance check failed: {e}");
            None
        }
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_app_identity(IDENTIFIER, "ShellFerry Native");
            settings::init(cx);
            theme::apply(cx);
            state::init(cx);
            events::init(cx);
            connections::init(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.on_app_quit(|_| async { settings::flush() }).detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(800.)),
                    cx,
                ))),
                window_min_size: Some(size(px(800.), px(550.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("ShellFerry Native".into()),
                    ..Default::default()
                }),
                app_id: Some(IDENTIFIER.into()),
                // Used on X11. Windows takes the icon from the executable (build.rs).
                #[cfg(target_os = "linux")]
                icon: image::load_from_memory(include_bytes!(
                    "../../../src-tauri/icons/128x128.png"
                ))
                .ok()
                .map(|icon| std::sync::Arc::new(icon.into_rgba8())),
                ..Default::default()
            };
            let opened = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Layout::new(window, cx))
            });
            cx.spawn(async move |cx| {
                let (window, _) = opened.await?;
                let Some(instance) = instance else {
                    return anyhow::Ok(());
                };
                loop {
                    instance.launches.recv().await;
                    window.update(cx, |_, window, cx| {
                        cx.activate(true);
                        window.activate_window();
                    })?;
                }
            })
            .detach_and_log_err(cx);
        });
}
