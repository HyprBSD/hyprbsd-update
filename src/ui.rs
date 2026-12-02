//! The window: the heading, pkg's progress, the plan, what followed, the
//! run's log and the buttons; with `--next`, the offer of the next release.

use crate::args::Mode;
use crate::protocol::{KernelAction, Kind};
use crate::run::{self, Message, Worker};
use crate::session::{End, Row, Run, Session, State, Status};
use crate::view::{self, After, Closing};
use eframe::egui::{self, Align, Color32, Id, Layout, Margin, Rect, RichText, Sense, Ui, Vec2, ViewportCommand, vec2};
use hyprbsd_gui_common::polkit;
use hyprbsd_gui_common::theme::{self, BACKGROUND, DIM, FAINT, ORANGE, RADIUS, RED, SURFACE, TEAL, TEXT, button};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;

/// The window's size when it opens.
pub const SIZE: Vec2 = vec2(760.0, 640.0);
/// The smallest the window can be made.
pub const MIN_SIZE: Vec2 = vec2(560.0, 420.0);
const BUTTON: Vec2 = vec2(124.0, 36.0);
/// A button that names a release.
const WIDE_BUTTON: Vec2 = vec2(220.0, 36.0);
const LOG_HEIGHT: f32 = 200.0;

pub struct UpdateWindow {
    prefix: PathBuf,
    release: Option<String>,
    mode: Mode,
    session: Session,
    worker: Option<Worker>,
    /// The window closes once the run ends.
    closing: bool,
    /// A close was refused while the run installs.
    refused: bool,
}

impl UpdateWindow {
    /// The window with its first session started: the upgrade with
    /// `--upgrade`, else the update.
    pub fn new(prefix: PathBuf, mode: Mode, ctx: &egui::Context) -> Self {
        let session = match &mode {
            Mode::Upgrade(release) => Session::upgrade(*release),
            Mode::Update | Mode::Next(_) => Session::default(),
        };
        let mut window = UpdateWindow {
            release: run::release(),
            prefix,
            mode,
            session,
            worker: None,
            closing: false,
            refused: false,
        };
        window.start(ctx);
        window
    }

    /// Starts the session's run through pkexec, unless no polkit agent could
    /// ask for the password.
    fn start(&mut self, ctx: &egui::Context) {
        debug_assert!(self.worker.is_none(), "a session starts once the last one's run has ended");
        if !polkit::agent_running() {
            self.session.failed(polkit::NO_AGENT.into());
            return;
        }
        let command = match self.session.run {
            Run::Update => run::update_command(&self.prefix),
            Run::Upgrade(release) => run::upgrade_command(&self.prefix, &release),
        };
        let wake = ctx.clone();
        self.worker = run::start(command, move || wake.request_repaint())
            .inspect_err(|e| self.session.failed(format!("Couldn't start pkexec: {e}")))
            .ok();
    }

    /// The upgrade to the release `--next` offered, in a session of its own.
    fn move_on(&mut self, ctx: &egui::Context) {
        let Mode::Next(release) = self.mode else { return };
        self.session = Session::upgrade(release);
        self.closing = false;
        self.refused = false;
        self.start(ctx);
    }

    /// Reads what the run said, ending its input once its events turn out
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
            eprintln!("hyprbsd-update: couldn't answer the run: {e}");
        }
        self.session.answered(yes);
    }

    /// A request to close: what view::closing says for the run's state.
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

    /// With `--next`, while the update's session lasts and view::offer_shown
    /// says so: the offer of the release, its button enabled once the update
    /// has ended well and asks for no restart; whether that was clicked.
    fn offer(&self, ui: &mut Ui) -> bool {
        let (Mode::Next(release), Run::Update) = (&self.mode, &self.session.run) else { return false };
        if !view::offer_shown(&self.session) {
            return false;
        }
        let (line, label) = view::offer(release);
        let mut clicked = false;
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(line).font(theme::semibold(15.0)).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (rect, _) = ui.allocate_exact_size(WIDE_BUTTON, Sense::hover());
                clicked = button(ui, rect, Id::new("move"), &label, TEAL, self.session.may_move_on()).clicked();
            });
        });
        clicked
    }

    /// The heading, the line under it, and pkg's progress while the run lasts.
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
            ui.label(RichText::new(view::refused(&self.session)).color(ORANGE));
        }
    }

    /// The answer the person chose, and whether they closed the window.
    fn buttons(&self, ui: &mut Ui) -> (Option<bool>, bool) {
        let mut answer = None;
        let mut close = false;
        if self.session.state() == State::Asking
            && let Some(question) = view::question(&self.session)
        {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                ui.label(RichText::new(question).font(theme::semibold(15.0)).color(TEXT));
            });
            ui.add_space(6.0);
        }
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| match self.session.state() {
            State::Asking => {
                let size = if matches!(self.session.run, Run::Update) { BUTTON } else { WIDE_BUTTON };
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                if button(ui, rect, Id::new("yes"), &view::yes(&self.session), TEAL, true).clicked() {
                    answer = Some(true);
                }
                let (rect, _) = ui.allocate_exact_size(BUTTON, Sense::hover());
                if button(ui, rect, Id::new("not-now"), view::NOT_NOW, DIM, true).clicked() {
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

    /// A frame: what the run said, the buttons, the page, then what was
    /// clicked.
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.close_requested(&ctx);
        let mut chosen = (None, false);
        let mut moving = false;
        let bottom =
            egui::Frame::new().fill(BACKGROUND).inner_margin(Margin { left: 24, right: 24, top: 10, bottom: 18 });
        egui::Panel::bottom("buttons").frame(bottom).show_separator_line(false).show(ui, |ui| {
            chosen = self.buttons(ui);
        });
        let frame = egui::Frame::new().fill(BACKGROUND).inner_margin(Margin::symmetric(24, 20));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            self.header(ui);
            moving = self.offer(ui);
            ui.add_space(16.0);
            self.status(ui);
            ui.add_space(12.0);
            egui::ScrollArea::vertical().id_salt("page").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if view::plan_shown(&self.session) {
                    plan_view(ui, &self.session);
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
        if moving {
            self.move_on(&ctx);
        }
        if close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

impl eframe::App for UpdateWindow {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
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

/// The plan's table, the kernel move, the removals and the run's notes.
fn plan_view(ui: &mut Ui, session: &Session) {
    let Some(plan) = &session.plan else { return };
    let answered = session.answered_yes();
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
        ui.label(RichText::new(view::removes(session, names)).font(theme::semibold(15.0)).color(RED));
    }
    for note in &plan.notes {
        ui.add(egui::Label::new(RichText::new(note).color(TEXT)).selectable(true).wrap());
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

/// The lines once the run has ended.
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

/// Whether the run failed, or sent what this window can't read.
fn failed(session: &Session) -> bool {
    matches!(session.end, Some(End::Failed(_) | End::Incompatible(_)))
}

/// The run's own lines, folded away until it fails.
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

#[cfg(test)]
mod tests {
    use super::{MIN_SIZE, SIZE, UpdateWindow};
    use crate::args::Mode;
    use crate::protocol::{VERSION, release};
    use crate::session::Session;
    use eframe::egui::{self, Id, Rect, Vec2, pos2};
    use hyprbsd_gui_common::theme;
    use std::path::{Path, PathBuf};

    const PREPARE: [&str; 3] = [
        "@@plan prepare 15.2",
        "FreeBSD 15.2 is set up beside the system you're running, which stays as it is.",
        "@@ask Download FreeBSD 15.2 and set it up?",
    ];
    const START: [&str; 3] = [
        "@@plan start 15.2",
        "It has HyprBSD's kernel, for this machine's Intel Wi-Fi.",
        "@@ask Start FreeBSD 15.2 at the next restart?",
    ];

    /// The session after the protocol's header and the lines.
    fn session(mut session: Session, lines: &[&str]) -> Session {
        session.line(&format!("@@protocol {VERSION}"));
        for line in lines {
            session.line(line);
        }
        session
    }

    fn upgrade() -> Session {
        Session::upgrade(release("15.2"))
    }

    /// Frames drawn before the buttons are read.
    const FRAMES: usize = 10;

    /// The window showing the session, with no run behind it.
    fn window(session: Session) -> UpdateWindow {
        UpdateWindow {
            prefix: PathBuf::new(),
            release: None,
            mode: Mode::Update,
            session,
            worker: None,
            closing: false,
            refused: false,
        }
    }

    /// A context with the window's theme.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        theme::apply(&ctx, "ui-test", Path::new("/nonexistent/hyprbsd-update-fonts"));
        ctx
    }

    /// Draws the window at `size` for FRAMES frames and returns the window's
    /// rectangle.
    fn draw(ctx: &egui::Context, window: &mut UpdateWindow, size: Vec2) -> Rect {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), size);
        for _ in 0..FRAMES {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| window.draw(ui)).drop_without_applying_deltas();
        }
        screen
    }

    /// Where the named button was last drawn.
    fn button(ctx: &egui::Context, id: &str) -> Rect {
        ctx.read_response(Id::new(id)).unwrap_or_else(|| panic!("no {id} button")).rect
    }

    /// The named buttons are inside the window at its first size and at its
    /// smallest.
    fn assert_inside(session: impl Fn() -> Session, ids: &[&str]) {
        for size in [SIZE, MIN_SIZE] {
            let ctx = context();
            let screen = draw(&ctx, &mut window(session()), size);
            for id in ids {
                let rect = button(&ctx, id);
                assert!(screen.contains_rect(rect), "{id} at {rect:?}, outside {screen:?}");
            }
        }
    }

    #[test]
    fn the_upgrade_s_first_question_s_buttons_are_in_the_window() {
        assert_inside(|| session(upgrade(), &PREPARE), &["yes", "not-now"]);
    }

    #[test]
    fn the_upgrade_s_second_question_s_buttons_are_in_the_window() {
        let second = || {
            let mut s = session(upgrade(), &PREPARE);
            s.answered(true);
            for line in START {
                s.line(line);
            }
            s
        };
        assert_inside(second, &["yes", "not-now"]);
    }

    #[test]
    fn the_update_s_buttons_are_in_the_window() {
        assert_inside(|| session(Session::default(), &["@@plan update", "@@ask Update now?"]), &["yes", "not-now"]);
    }

    #[test]
    fn the_close_button_is_in_the_window() {
        assert_inside(|| session(upgrade(), &PREPARE[..1]), &["close"]);
    }

    #[test]
    fn the_close_button_is_where_it_was_before_the_question_once_answered() {
        let ctx = context();
        draw(&ctx, &mut window(session(upgrade(), &PREPARE[..1])), SIZE);
        let before = button(&ctx, "close");
        let ctx = context();
        let mut asked = window(session(upgrade(), &PREPARE));
        draw(&ctx, &mut asked, SIZE);
        asked.answer(true);
        draw(&ctx, &mut asked, SIZE);
        assert_eq!(button(&ctx, "close"), before);
    }
}
