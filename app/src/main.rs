// En las versiones finales, Windows no abre una consola junto a la ventana.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod champion;
mod images;
mod ladder;
mod live;
#[cfg(windows)]
mod noactivate;
mod overlay;
mod profile;
mod root;
mod theme;
mod tier_list;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use lol_core::data::DataService;

use crate::root::RootView;

pub const APP_NAME: &str = "LoL Desktop";

fn main() -> anyhow::Result<()> {
    let data = DataService::new()?;
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        // La primera ventana que se abre es la principal: sin ella se sale,
        // para que el overlay no se quede abierto.
        cx.on_window_closed(|cx, _| {
            let main_open = cx
                .windows()
                .iter()
                .any(|window| window.downcast::<RootView>().is_some());
            if !main_open {
                cx.quit();
            }
        })
        .detach();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_NAME.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| RootView::new(data, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
