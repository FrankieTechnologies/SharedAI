#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod core;
mod ui;

fn main() -> anyhow::Result<()> {
    studio_ui::install_crash_handlers(config::APP_NAME);

    let args: Vec<String> = std::env::args().skip(1).collect();

    // Comandos del menú contextual del Explorador de Windows ("Mantener en offline" / "Liberar espacio")
    if let Some(w) = args.windows(2).find(|w| w[0] == "--sync-pin") {
        let _ = core::sync::enqueue_sync_cli_command("pin", &w[1]);
        return Ok(());
    }
    if let Some(w) = args.windows(2).find(|w| w[0] == "--sync-unpin") {
        let _ = core::sync::enqueue_sync_cli_command("unpin", &w[1]);
        return Ok(());
    }

    let start_in_background = args
        .iter()
        .any(|arg| arg == "--background" || arg == "--minimized");

    let screenshot_dir = args
        .windows(2)
        .find(|w| w[0] == "--capture-screenshots")
        .map(|w| std::path::PathBuf::from(&w[1]));

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let handle = rt.handle().clone();
    let initial_visible = screenshot_dir.is_some() || !start_in_background;
    ui::run_app(handle, initial_visible, screenshot_dir)
}
