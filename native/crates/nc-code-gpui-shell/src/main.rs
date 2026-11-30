//! Opt-in GPUI desktop runtime (`zcode-gpui`).
//!
//! The ZCode backend is embedded in-process (same composition as the Tauri and
//! NC-UI shells) and the UI is rendered natively with GPUI — no WebView, no
//! React. The UI talks to the backend over the same channel-RPC WebSocket the
//! web client uses (`/ws?client_mode=desktop-continuous`).
//! See `specs/gpui-desktop-runtime.md`.

mod backend;
mod diff;
mod i18n;
mod icons;
mod markdown;
mod rpc;
mod theme;
mod theme_engine;
mod ui;

use gpui::{
    App, AppContext, Application, Bounds, SharedString, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};

fn main() {
    if let Err(error) = run() {
        eprintln!("zcode-gpui: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let backend = backend::spawn()?;
    eprintln!(
        "zcode-gpui: backend at {} (channels={})",
        backend.origin, backend.channels
    );

    Application::new()
        .with_assets(crate::icons::IconAssets)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some(SharedString::from("ZCode")),
                        // The custom caption bar draws the window controls; the
                        // native caption stays transparent so content extends up.
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |window, cx| {
                    let app = cx.new(|cx| ui::ZcApp::new(backend.origin.clone(), cx));
                    let focus = app.read(cx).composer_focus.clone();
                    window.focus(&focus);
                    app
                },
            )
            .expect("open the ZCode GPUI window");
            cx.activate(true);
        });
    Ok(())
}
