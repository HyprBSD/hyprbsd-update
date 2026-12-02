//! HyprBSD Update: `hyprbsd update` in a window. It runs
//! libexec/hyprbsd/update -m as root through pkexec, shows its plan, answers
//! its question with the person's choice, and shows its progress and how it
//! ended. With `--next <release>` it then offers the move to that release,
//! once the update has ended well and asks for no restart; with
//! `--upgrade <release>` it runs libexec/hyprbsd/upgrade -m to that release
//! instead, the same way.
//! `hyprbsd-update --protocol` prints the version of the events it reads.
//!
//! SPDX-License-Identifier: BSD-2-Clause

mod args;
mod protocol;
mod run;
mod session;
mod ui;
mod view;

use args::Command;
use eframe::egui;
use hyprbsd_gui_common::theme;
use std::path::Path;
use std::process::ExitCode;

/// The window's title, app ID and sizes, drawn without vsync.
fn options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HyprBSD Update")
            .with_app_id("hyprbsd-update")
            .with_inner_size(ui::SIZE)
            .with_min_inner_size(ui::MIN_SIZE),
        glow_options: eframe::egui_glow::GlowConfiguration { vsync: false, ..Default::default() },
        ..Default::default()
    }
}

fn main() -> ExitCode {
    let mode = match args::parse(std::env::args_os().skip(1)) {
        Some(Command::Protocol) => {
            println!("{}", protocol::VERSION);
            return ExitCode::SUCCESS;
        }
        Some(Command::Window(mode)) => mode,
        None => {
            eprintln!("{}", args::USAGE);
            return ExitCode::from(2);
        }
    };
    let prefix = run::prefix();
    let run = eframe::run_native(
        "HyprBSD Update",
        options(),
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx, "hyprbsd-update", Path::new(run::FONTS));
            Ok(Box::new(ui::UpdateWindow::new(prefix, mode, &cc.egui_ctx)))
        }),
    );
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hyprbsd-update: {e}");
            ExitCode::FAILURE
        }
    }
}
