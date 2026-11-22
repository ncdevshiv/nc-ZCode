//! Optional desktop runtime based on NC-UI.
//!
//! The backend is embedded in-process (no stdio child), the frontend is served
//! by NC-UI's loopback asset server, and the page learns the backend origin
//! through the `zcode.backendOrigin` command. See specs/ncui-desktop-runtime.md.

mod appdir;
mod backend;
mod browser_port;
mod commands;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ncui_core::Limits;
use ncui_runtime::application::Application;
use ncui_runtime::commands::CommandRegistration;

/// The loopback port the page is served on. Pinned for the same reason the
/// backend port is: a stable origin keeps origin-scoped storage (localStorage,
/// IndexedDB, service workers) across restarts.
const DEFAULT_PAGE_PORT: u16 = 43118;

fn run() -> Result<(), String> {
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let native_root = crate_dir
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or_else(|| "cannot locate the native workspace root".to_owned())?;
    let web_dist = std::env::var("ZCODE_WEB_DIST")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| native_root.join("../packages/web/dist"));
    let output_root = appdir::output_root()?;
    let app_dir = appdir::prepare(&web_dist, &output_root)?;
    let device_id = commands::device_id(&app_dir)?;

    let tokio_runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("cannot start the async runtime: {error}"))?;
    // The Browser tool port is created after the application exists (it needs the
    // window), so the backend starts without it and the tool is registered onto the
    // running backend through the same channel registry.
    let browser_port = Arc::new(browser_port::NcuiBrowserPort::new());
    let backend = tokio_runtime
        .block_on(backend::start(
            &app_dir.join("public"),
            Some(Arc::clone(&browser_port)
                as Arc<dyn nc_code_host::tools::browser::BrowserControlPort>),
        ))
        .map_err(|error| format!("backend start failed: {error}"))?;
    eprintln!(
        "zcode-ncui-shell: backend at {} (channels={})",
        backend.origin, backend.channels
    );

    let registrations: Arc<Mutex<Vec<CommandRegistration>>> = Arc::new(Mutex::new(Vec::new()));
    let held = Arc::clone(&registrations);
    let origin = backend.origin.clone();
    // The page is served on a pinned port rather than an ephemeral one, so its
    // origin is stable across restarts and origin-scoped storage survives. A
    // second instance that cannot bind gets the runtime's named port error
    // instead of silently moving to a free port.
    let page_port = std::env::var("ZCODE_NCUI_PAGE_PORT")
        .ok()
        .and_then(|value| value.trim().parse::<u16>().ok())
        .unwrap_or(DEFAULT_PAGE_PORT);
    let mut application = Application::launch_with(
        &app_dir,
        Limits::default(),
        Some(app_dir.join("windows.json")),
        Some(page_port),
        |runtime| {
            commands::register(runtime, &origin, &device_id, &held)?;
            Ok(())
        },
    )
    .map_err(|error| format!("cannot launch the NC-UI application: {error}"))?;
    eprintln!("zcode-ncui-shell: page at {}", application.url());

    // Bind the running window's identity into the Browser tool port.
    browser_port.bind_window(application.window());

    // The engine owns its own loop thread on Windows/Linux; this loop only
    // pumps the page bridge, the same way `ncui run` does.
    while application.is_running() {
        application.pump_blocking(Duration::from_millis(50));
    }
    application.pump();
    application.shutdown();
    drop(application);
    drop(registrations);
    drop(tokio_runtime);
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("zcode-ncui-shell: {error}");
        std::process::exit(1);
    }
}
