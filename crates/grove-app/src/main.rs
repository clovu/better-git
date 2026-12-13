//! Grove binary entry point (`docs/02-architecture.md` §4.6).

pub mod bootstrap;
pub mod cli;
pub mod logging;
pub mod menu;

use std::env;
use std::process::ExitCode;
use std::time::Instant;

use grove_theme::Appearance;
use grove_ui::keymap::{Quit, bind_default_keys};
use grove_ui::open_main_window;

fn main() -> ExitCode {
    let startup_instant = Instant::now();
    let cli_args = match cli::CliArgs::parse_from(env::args().skip(1)) {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("grove: {msg}");
            return ExitCode::from(2);
        }
    };

    let boot = match bootstrap::bootstrap() {
        Ok(ctx) => ctx,
        Err(err) => {
            eprintln!("grove failed to initialize: {err:#}");
            return ExitCode::FAILURE;
        }
    };

    if cli_args.print_info_and_exit {
        let git_label = boot
            .git_version
            .map(|v| v.to_string())
            .unwrap_or_else(|| "not-found".to_string());
        println!(
            "Grove v{} (themes: {}, git: {}, startup_prep_ms: {})",
            env!("CARGO_PKG_VERSION"),
            boot.theme_set.len(),
            git_label,
            startup_instant.elapsed().as_millis()
        );
        return ExitCode::SUCCESS;
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);

            let state = boot.into_app_state(Appearance::Light);
            cx.set_global(state);

            bind_default_keys(cx);
            menu::install_menus(cx);
            cx.on_action(|_: &Quit, cx| cx.quit());

            if let Err(err) = open_main_window(cx, startup_instant) {
                tracing::error!(error = %err, "failed to open Grove main window");
                cx.quit();
            }
        });

    ExitCode::SUCCESS
}
