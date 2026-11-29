//! The window: the heading, pkg's progress, the plan, what followed, the
//! update's log and the buttons.

use crate::protocol::{KernelAction, Kind};
use crate::run::{self, Message, Worker};
use crate::session::{End, Plan, Row, Session, State, Status};
use crate::view::{self, After, Closing};
use eframe::egui::{self, Align, Color32, Id, Layout, Margin, Rect, RichText, Sense, Ui, Vec2, ViewportCommand, vec2};
use hyprbsd_gui_common::polkit;
use hyprbsd_gui_common::theme::{self, BACKGROUND, DIM, FAINT, ORANGE, RADIUS, RED, SURFACE, TEAL, TEXT, button};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;

const BUTTON: Vec2 = vec2(124.0, 36.0);
const LOG_HEIGHT: f32 = 200.0;

pub struct UpdateWindow {
    prefix: PathBuf,
    release: Option<String>,
    session: Session,
    worker: Option<Worker>,
    /// The window closes once the update ends.
    closing: bool,
    /// A close was refused while the update installs.
    refused: bool,
}

impl UpdateWindow {
    /// The window, the update started through pkexec unless no polkit agent
    /// could ask for the password.
    pub fn new(prefix: PathBuf, ctx: &egui::Context) -> Self {
        let mut session = Session::default();
        let worker = if polkit::agent_running() {
            let wake = ctx.clone();
            run::start(run::update_command(&prefix), move || wake.request_repaint())
                .map_err(|e| session.failed(format!("Couldn't start pkexec: {e}")))
                .ok()
        } else {
            session.failed(polkit::NO_AGENT.into());
            None
        };
        UpdateWindow { release: run::release(), prefix, session, worker, closing: false, refused: false }
    }

    /// Reads what the update said, ending its input once its events turn out
    /// incompatible; once it has ended, has the bar check again.
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(worker) = &mut self.worker else { return };
        let status = loop {
            match worker.messages.try_recv() {
                Ok(Message::Line(line)) => {
                    self.session.line(&line);
                    if self.session.incompatible() {
                        worker.close();
                    }
                }
                Ok(Message::Exited(status)) => break status,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => break None,
            }
        };
        self.worker = None;
        self.session.exited(status, polkit::in_wheel());
        run::refresh_bar(&self.prefix);
        if self.closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn answer(&mut self, yes: bool) {
        if let Some(worker) = &mut self.worker
            && let Err(e) = worker.answer(yes)
        {
            eprintln!("hyprbsd-update: couldn't answer the update: {e}");
        }
        self.session.answered(yes);
    }

    /// A request to close: what view::closing says for the update's state.
    fn close_requested(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        match view::closing(self.session.state()) {
            Closing::Now => {
                if let Some(worker) = &mut self.worker {
                    worker.close();
                }
            }
            Closing::DeclineFirst => {
                self.answer(false);
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
            Closing::AfterEnd => {
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
            Closing::Refused => {
                self.refused = true;
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
    }

    fn header(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::title(" Update"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(release) = &self.release {
                    ui.label(RichText::new(release).font(theme::body(13.0)).color(DIM));
                }
            });
        });
    }

    /// The heading, the line under it, and pkg's progress while the update runs.
    fn status(&self, ui: &mut Ui) {
        let (heading, under) = view::heading(&self.session);
        ui.label(RichText::new(heading).font(theme::semibold(19.0)).color(TEXT));
        let state = self.session.state();
        if !under.is_empty() {
            let color = if failed(&self.session) { RED } else { DIM };
            let label = egui::Label::new(RichText::new(under).color(color));
            ui.add(if state == State::Checking { label.truncate() } else { label.wrap() });
        }
        if matches!(state, State::Checking | State::Working | State::Stopping) {
            ui.add_space(6.0);
            progress(ui, self.session.fraction(), self.session.step.as_ref().map(view::step));
        }
        if self.refused && state == State::Working {
            ui.label(RichText::new("The update is installing; the window can close once it ends.").color(ORANGE));
        }
    }

    /// The answer the person chose, and whether they closed the window.
    fn buttons(&self, ui: &mut Ui) -> (Option<bool>, bool) {
        let mut answer = None;
        let mut close = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| match self.session.state() {
            State::Asking => {
                let (rect, _) = ui.allocate_exact_size(BUTTON, Sense::hover());
                if button(ui, rect, Id::new("update-now"), "Update now", TEAL, true).clicked() {
                    answer = Some(true);
                }
                let (rect, _) = ui.allocate_exact_size(BUTTON, Sense::hover());
                if button(ui, rect, Id::new("not-now"), "Not now", DIM, true).clicked() {
                    answer = Some(false);
                }
            }
            state => {
                let (rect, _) = ui.allocate_exact_size(BUTTON, Sense::hover());
                let fill = if state == State::Finished { TEAL } else { DIM };
                let enabled = view::closing(state) == Closing::Now;
                close = button(ui, rect, Id::new("close"), "Close", fill, enabled).clicked();
            }
        });
        (answer, close)
    }
}

impl eframe::App for UpdateWindow {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.close_requested(&ctx);
        let mut chosen = (None, false);
        let bottom =
            egui::Frame::new().fill(BACKGROUND).inner_margin(Margin { left: 24, right: 24, top: 10, bottom: 18 });
        egui::Panel::bottom("buttons").frame(bottom).show_separator_line(false).show(ui, |ui| {
            chosen = self.buttons(ui);
        });
        let frame = egui::Frame::new().fill(BACKGROUND).inner_margin(Margin::symmetric(24, 20));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            self.header(ui);
            ui.add_space(16.0);
            self.status(ui);
            ui.add_space(12.0);
            egui::ScrollArea::vertical().id_salt("page").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if let Some(plan) = &self.session.plan {
                    plan_view(ui, plan, self.session.answered_yes());
                }
                if self.session.state() == State::Finished {
                    after_view(ui, &self.session);
                }
                log_view(ui, &self.session);
            });
        });
        let (answer, close) = chosen;
        if let Some(yes) = answer {
            self.answer(yes);
        }
        if close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

/// A bar of how far pkg's run has got, or a band sweeping across while that
/// isn't known, with its step under it.
fn progress(ui: &mut Ui, fraction: Option<f32>, step: Option<String>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    ui.painter().rect_filled(rect, RADIUS, FAINT);
    match fraction {
        Some(done) => {
            let bar = Rect::from_min_size(rect.min, vec2(rect.width() * done, rect.height()));
            ui.painter().rect_filled(bar, RADIUS, ORANGE);
        }
        None => theme::sweep(ui, rect),
    }
    if let Some(step) = step {
        ui.label(RichText::new(step).font(theme::body(13.0)).color(DIM));
    }
}

/// The plan's table, the kernel move, the removals and the update's notes.
fn plan_view(ui: &mut Ui, plan: &Plan, answered: bool) {
    if !plan.rows.is_empty() {
        egui::Frame::new().fill(SURFACE).corner_radius(RADIUS).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new("plan").num_columns(4).spacing(vec2(28.0, 6.0)).show(ui, |ui| {
                for heading in ["Package", "Installed", "Available", "Status"] {
                    ui.label(RichText::new(heading).font(theme::body(13.0)).color(DIM));
                }
                ui.end_row();
                for row in &plan.rows {
                    plan_row(ui, row, answered);
                }
            });
        });
    }
    if !plan.kernel.is_empty() {
        ui.label(RichText::new("Kernel packages, in a new boot environment:").color(DIM));
        for change in &plan.kernel {
            let (what, color) = match change.action {
                KernelAction::Install => ("installed", TEXT),
                KernelAction::Remove => ("removed", RED),
            };
            ui.label(RichText::new(format!("{} {}: {what}", change.name, change.version)).color(color));
        }
    }
    if let Some(names) = &plan.removes {
        ui.label(RichText::new(format!("This update removes {names}.")).font(theme::semibold(15.0)).color(RED));
    }
    for note in &plan.notes {
        ui.add(egui::Label::new(RichText::new(note).color(TEXT)).wrap());
    }
}

/// A package's row: removals in red, its status coloured as it goes.
fn plan_row(ui: &mut Ui, row: &Row, answered: bool) {
    let removal = row.change.kind == Kind::Remove;
    let color = if removal { RED } else { TEXT };
    ui.label(RichText::new(&row.change.name).color(color));
    ui.label(RichText::new(row.change.old.as_deref().unwrap_or("-")).color(color));
    ui.label(RichText::new(row.change.new.as_deref().unwrap_or("-")).color(color));
    ui.label(RichText::new(view::status(row, answered)).color(status_color(row.status, removal)));
    ui.end_row();
}

fn status_color(status: Status, removal: bool) -> Color32 {
    match status {
        Status::Stopped | Status::Removing | Status::Removed => RED,
        _ if removal => RED,
        Status::Installing | Status::Done => TEAL,
        Status::Waiting => DIM,
    }
}

/// The lines once the update has ended.
fn after_view(ui: &mut Ui, session: &Session) {
    for line in view::after(session) {
        let text = match line {
            After::Plain(text) => RichText::new(text).color(TEXT),
            After::Strong(text) => RichText::new(text).font(theme::semibold(15.0)).color(TEXT),
            After::Warning(text) => RichText::new(text).color(ORANGE),
        };
        ui.add(egui::Label::new(text).wrap());
    }
}

/// Whether the update failed, or isn't one this window can read.
fn failed(session: &Session) -> bool {
    matches!(session.end, Some(End::Failed(_) | End::Incompatible(_)))
}

/// The update's own lines, folded away until it fails.
fn log_view(ui: &mut Ui, session: &Session) {
    let failed = failed(session);
    egui::CollapsingHeader::new(RichText::new("Log").color(DIM)).id_salt(("log", failed)).default_open(failed).show(
        ui,
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("log-lines")
                .max_height(LOG_HEIGHT)
                .auto_shrink([false, true])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    let text = session.log.join("\n");
                    ui.add(egui::Label::new(RichText::new(text).monospace().color(TEXT)).selectable(true).wrap());
                });
        },
    );
}
