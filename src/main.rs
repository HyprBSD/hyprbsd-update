//! HyprBSD Update: `hyprbsd update` in a window. It runs
//! libexec/hyprbsd/update -m as root through pkexec, shows its plan, answers
//! its question with the person's choice, and shows its progress and how it
//! ended. `hyprbsd-update --protocol` prints the version of the update's
//! events it reads.
//!
//! SPDX-License-Identifier: BSD-2-Clause

mod protocol;
mod run;
mod session;
mod ui;
mod view;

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
            .with_inner_size([760.0, 640.0])
            .with_min_inner_size([560.0, 420.0]),
        glow_options: eframe::egui_glow::GlowConfiguration { vsync: false, ..Default::default() },
        ..Default::default()
    }
}

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--protocol") {
        println!("{}", protocol::VERSION);
        return ExitCode::SUCCESS;
    }
    let prefix = run::prefix();
    let run = eframe::run_native(
        "HyprBSD Update",
        options(),
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx, "hyprbsd-update", Path::new(run::FONTS));
            Ok(Box::new(ui::UpdateWindow::new(prefix, &cc.egui_ctx)))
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
