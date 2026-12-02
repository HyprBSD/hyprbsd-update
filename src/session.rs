//! What the window shows, from the run's lines (hyprbsd update's or
//! upgrade's), the person's answers and how the run exited.

use crate::protocol::{Change, Event, KernelChange, Kind, Outcome, PlanKind, Release, Stage, Step, VERSION, parse};
use hyprbsd_gui_common::polkit::{self, Refusal};

/// Why a run that ended well without one of its outcomes failed.
pub const UNSAID: &str = "It ended without saying how; the log has what it did.";

/// What a session runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Run {
    #[default]
    Update,
    /// hyprbsd upgrade to the release.
    Upgrade(Release),
}

/// A plan the run asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub kind: PlanKind,
    pub rows: Vec<Row>,
    /// The kernel move, made in a new boot environment.
    pub kernel: Vec<KernelChange>,
    /// The run's own lines about the plan.
    pub notes: Vec<String>,
    /// The packages it removes, as the run named them.
    pub removes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub change: Change,
    pub status: Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Installing,
    Removing,
    Done,
    Removed,
    /// The update stopped while this one was being installed or removed.
    Stopped,
}

/// How the window's run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Updated,
    /// The person said no (or closed the window) at a question.
    Declined,
    /// Everything is up to date.
    Current,
    /// Nothing to update but what's held back or kept.
    Held,
    /// The new release is set to start at the next restart.
    Prepared,
    /// It failed, and why.
    Failed(String),
    /// The password box was closed.
    Cancelled,
    /// The run sent what the window can't read.
    Incompatible(Mismatch),
}

/// What a run sent that the window can't read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mismatch {
    /// Events of another version than the window reads: the one its header
    /// gave, or none when its header gave no number, an event came before a
    /// header, or it ended well without one.
    Version(Option<u32>),
    /// A plan that isn't the run's.
    Plan(PlanKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Checking,
    Asking,
    Working,
    /// Answered no; waiting for the run to end.
    Stopping,
    Finished,
}

#[derive(Debug, Default)]
pub struct Session {
    pub run: Run,
    pub plan: Option<Plan>,
    pub question: Option<String>,
    pub pkg_updated: bool,
    /// The boot environment to go back to.
    pub be: Option<String>,
    pub kernel_be: Option<String>,
    pub restarts: Vec<String>,
    /// What the run is doing now, until its next plan.
    pub phase: Option<String>,
    /// pkg's step now, in its current run.
    pub step: Option<Step>,
    pub log_failed: Option<String>,
    /// The run's lines that aren't events.
    pub log: Vec<String>,
    /// The run's closing lines, from `@@notes` to its outcome.
    pub notes: Vec<String>,
    pub end: Option<End>,
    outcome: Option<Outcome>,
    result: Option<i32>,
    /// The run's header gave the version the window reads.
    compatible: bool,
    working: bool,
    stopping: bool,
    /// Where plain lines go besides the log.
    collecting: Collecting,
}

/// Where the run's plain lines go besides the log.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Collecting {
    #[default]
    Nothing,
    /// The plan's notes: after a plan, until its question.
    Plan,
    /// The closing lines: after `@@notes`, until the outcome.
    Closing,
}

impl Session {
    /// A session for hyprbsd upgrade to the release.
    pub fn upgrade(release: Release) -> Session {
        Session { run: Run::Upgrade(release), ..Session::default() }
    }

    pub fn state(&self) -> State {
        if self.end.is_some() {
            State::Finished
        } else if self.question.is_some() {
            State::Asking
        } else if self.stopping {
            State::Stopping
        } else if self.working {
            State::Working
        } else {
            State::Checking
        }
    }

    /// Takes in a line of the run's output. Until the header gives the
    /// version the window reads, only plain lines are taken; another version,
    /// any other event, or a plan that isn't the run's ends the session
    /// incompatible, and it takes only plain lines from then on.
    pub fn line(&mut self, line: &str) {
        let event = parse(line);
        if !self.compatible || self.incompatible() {
            match event {
                Event::Text(text) => self.log.push(text),
                Event::Protocol(Some(VERSION)) if !self.incompatible() => self.compatible = true,
                Event::Protocol(found) => self.incompatible_with(Mismatch::Version(found)),
                _ => self.incompatible_with(Mismatch::Version(None)),
            }
            return;
        }
        match event {
            Event::Protocol(_) => {}
            Event::Phase(text) => {
                self.phase = Some(text);
                self.step = None;
            }
            Event::Plan(kind) if !self.runs(kind) => self.incompatible_with(Mismatch::Plan(kind)),
            Event::Plan(kind) => {
                self.plan = Some(Plan { kind, rows: Vec::new(), kernel: Vec::new(), notes: Vec::new(), removes: None });
                self.phase = None;
                self.step = None;
                self.collecting = Collecting::Plan;
            }
            Event::Change(change) => {
                if let Some(plan) = &mut self.plan {
                    plan.rows.push(Row { change, status: Status::Waiting });
                }
            }
            Event::Kernel(change) => {
                if let Some(plan) = &mut self.plan {
                    plan.kernel.push(change);
                }
            }
            Event::Removes(names) => {
                if let Some(plan) = &mut self.plan {
                    plan.removes = Some(names);
                }
            }
            Event::Ask(question) => {
                self.question = Some(question);
                self.collecting = Collecting::Nothing;
            }
            Event::Be(name) => self.be = Some(name),
            Event::Notes => {
                self.notes.clear();
                self.collecting = Collecting::Closing;
            }
            Event::PkgUpdated => {
                self.pkg_updated = true;
                self.working = false;
                self.step = None;
                self.finish_rows();
            }
            Event::Run => {
                self.step = None;
                self.settle_rows();
            }
            Event::Step(step) => {
                self.mark(&step);
                self.step = Some(step);
            }
            Event::KernelBe(name) => self.kernel_be = Some(name),
            Event::Restart(text) => self.restarts.push(text),
            Event::Outcome(outcome) => {
                if outcome == Outcome::Updated {
                    self.finish_rows();
                }
                self.outcome = Some(outcome);
                self.collecting = Collecting::Nothing;
            }
            Event::Result(status) => self.result = Some(status),
            Event::LogFailed(why) => self.log_failed = Some(why),
            Event::Text(text) => {
                match (self.collecting, &mut self.plan) {
                    (Collecting::Plan, Some(plan)) => plan.notes.push(text.clone()),
                    (Collecting::Closing, _) => self.notes.push(text.clone()),
                    _ => {}
                }
                self.log.push(text);
            }
        }
    }

    /// Whether the run is installing what the person said yes to, or has.
    pub fn answered_yes(&self) -> bool {
        self.working
    }

    /// Whether the move to the next release may follow: an update that
    /// ended well (updated, declined, up to date, or nothing but what's held
    /// back) and asks for no restart.
    pub fn may_move_on(&self) -> bool {
        matches!(self.run, Run::Update)
            && matches!(self.end, Some(End::Updated | End::Declined | End::Current | End::Held))
            && self.restarts.is_empty()
    }

    /// Whether the plan is one the session's run asks about: pkg's or the
    /// update's for an update, the upgrade's two to its release for an
    /// upgrade.
    fn runs(&self, plan: PlanKind) -> bool {
        match (self.run, plan) {
            (Run::Update, PlanKind::Pkg | PlanKind::Update) => true,
            (Run::Upgrade(release), PlanKind::Prepare(to) | PlanKind::Start(to)) => to == release,
            _ => false,
        }
    }

    /// Whether the outcome is one the session's run ends with: updated,
    /// declined, up to date or held for an update, declined or prepared for
    /// an upgrade.
    fn ends_with(&self, outcome: Outcome) -> bool {
        match self.run {
            Run::Update => outcome != Outcome::Prepared,
            Run::Upgrade(_) => matches!(outcome, Outcome::Declined | Outcome::Prepared),
        }
    }

    /// The person's answer to the question.
    pub fn answered(&mut self, yes: bool) {
        self.question = None;
        self.working = yes;
        self.stopping = !yes;
    }

    /// Whether the run sent what the window can't read, so its input is to be
    /// closed.
    pub fn incompatible(&self) -> bool {
        matches!(self.end, Some(End::Incompatible(_)))
    }

    /// The session ends incompatible, unless it has ended already.
    fn incompatible_with(&mut self, mismatch: Mismatch) {
        self.question = None;
        self.end.get_or_insert(End::Incompatible(mismatch));
    }

    /// The run ended with the status (none for a signal); `wheel`, whether
    /// the person is in wheel, says what a refusal of pkexec's means. An
    /// incompatible session keeps its end.
    pub fn exited(&mut self, status: Option<i32>, wheel: bool) {
        self.question = None;
        if self.incompatible() {
            return;
        }
        let end = match (self.result, status) {
            (Some(0), _) => match self.outcome.filter(|o| self.ends_with(*o)) {
                Some(Outcome::Updated) => End::Updated,
                Some(Outcome::Declined) => End::Declined,
                Some(Outcome::Current) => End::Current,
                Some(Outcome::Held) => End::Held,
                Some(Outcome::Prepared) => End::Prepared,
                None => End::Failed(UNSAID.into()),
            },
            (Some(code), _) => End::Failed(self.why(code)),
            (None, Some(polkit::DISMISSED)) if !self.compatible => End::Cancelled,
            (None, Some(polkit::REFUSED)) if !self.compatible => match polkit::refusal(&self.log, wheel) {
                Some(Refusal::NoAgent) => End::Failed(polkit::NO_AGENT.into()),
                Some(Refusal::Cancelled) => End::Cancelled,
                Some(Refusal::NotAllowed) => End::Failed(polkit::NOT_ALLOWED.into()),
                None => End::Failed(self.why(polkit::REFUSED)),
            },
            (None, Some(0)) if !self.compatible => End::Incompatible(Mismatch::Version(None)),
            (None, Some(code)) => End::Failed(self.why(code)),
            (None, None) => End::Failed(summary(&self.log).unwrap_or_else(|| "It was stopped.".into())),
        };
        if matches!(end, End::Failed(_)) {
            self.stop_rows();
        }
        self.end = Some(end);
    }

    /// The run couldn't be started, and why.
    pub fn failed(&mut self, why: String) {
        self.end = Some(End::Failed(why));
    }

    /// How far pkg's current run has got, from 0 to 1: a download's line comes
    /// once it's done, an install's or removal's as it starts.
    pub fn fraction(&self) -> Option<f32> {
        let step = self.step.as_ref()?;
        let done = if step.stage == Stage::Fetch { step.n } else { step.n - 1 };
        Some(done as f32 / step.total as f32)
    }

    /// Why the run failed with the exit status.
    fn why(&self, code: i32) -> String {
        summary(&self.log).unwrap_or_else(|| format!("It stopped (exit status {code})."))
    }

    fn rows(&mut self) -> &mut [Row] {
        self.plan.as_mut().map_or(&mut [], |p| &mut p.rows)
    }

    /// An install's or removal's row: being installed or removed, the one
    /// before it done. A download marks none.
    fn mark(&mut self, step: &Step) {
        let status = match step.stage {
            Stage::Fetch => return,
            Stage::Install => Status::Installing,
            Stage::Remove => Status::Removing,
        };
        self.settle_rows();
        if let Some(row) = self.rows().iter_mut().find(|r| r.change.name == step.name) {
            row.status = status;
        }
    }

    /// A row being installed or removed, done.
    fn settle_rows(&mut self) {
        for row in self.rows() {
            row.status = match row.status {
                Status::Installing => Status::Done,
                Status::Removing => Status::Removed,
                other => other,
            };
        }
    }

    /// Every row done.
    fn finish_rows(&mut self) {
        for row in self.rows() {
            row.status = if row.change.kind == Kind::Remove { Status::Removed } else { Status::Done };
        }
    }

    /// A row being installed or removed, stopped.
    fn stop_rows(&mut self) {
        for row in self.rows() {
            if matches!(row.status, Status::Installing | Status::Removing) {
                row.status = Status::Stopped;
            }
        }
    }
}

/// Why the run failed: its last `ERROR:` line, capitalised, else its last
/// line.
fn summary(log: &[String]) -> Option<String> {
    let mut lines = log.iter().rev().map(|l| l.trim()).filter(|l| !l.is_empty());
    match lines.clone().find_map(|l| l.strip_prefix("ERROR: ")) {
        Some(why) => {
            let mut chars = why.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect())
        }
        None => lines.next().map(str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::release;

    /// The session after the lines, without the protocol's header.
    fn raw(lines: &[&str]) -> Session {
        let mut s = Session::default();
        for l in lines {
            s.line(l);
        }
        s
    }

    /// The session after the protocol's header and the lines.
    fn session(lines: &[&str]) -> Session {
        let mut s = raw(&[header(VERSION).as_str()]);
        for l in lines {
            s.line(l);
        }
        s
    }

    const PLAN: [&str; 6] = [
        "Downloading the updates; nothing is changed yet.",
        "@@plan update",
        "@@change\tupgrade\tfoo\t1\t2\tHyprBSD",
        "@@change\tinstall\tbar\t-\t3\tFreeBSD-ports",
        "hyprbsd-test-renamed is now its-new-name in the repositories; the update renames it to match.",
        "@@ask Update now?",
    ];

    fn asked() -> Session {
        session(&PLAN)
    }

    fn statuses(s: &Session) -> Vec<Status> {
        s.plan.as_ref().map(|p| p.rows.iter().map(|r| r.status).collect()).unwrap_or_default()
    }

    #[test]
    fn checks_until_the_update_asks() {
        assert_eq!(session(&PLAN[..4]).state(), State::Checking);
    }

    #[test]
    fn asks_the_update_s_question() {
        assert_eq!(asked().question.as_deref(), Some("Update now?"));
    }

    #[test]
    fn is_asking_at_the_question() {
        assert_eq!(asked().state(), State::Asking);
    }

    #[test]
    fn shows_each_change_of_the_plan() {
        let names: Vec<String> = asked().plan.unwrap().rows.into_iter().map(|r| r.change.name).collect();
        assert_eq!(names, ["foo", "bar"]);
    }

    #[test]
    fn the_lines_after_the_rows_are_the_plan_s_notes() {
        assert_eq!(asked().plan.unwrap().notes, [PLAN[4]]);
    }

    #[test]
    fn the_lines_before_the_plan_are_only_in_the_log() {
        assert_eq!(asked().log, [PLAN[0], PLAN[4]]);
    }

    #[test]
    fn events_stay_out_of_the_log() {
        assert!(asked().log.iter().all(|l| !l.starts_with("@@")));
    }

    #[test]
    fn an_unknown_event_is_in_the_log() {
        assert_eq!(session(&["@@later thing"]).log, ["@@later thing"]);
    }

    #[test]
    fn keeps_the_removals_and_the_kernel_move() {
        let s = session(&[
            "@@plan update",
            "@@change\tremove\tgone\t1\t-\t-",
            "@@kernel\tinstall\tFreeBSD-kernel-hyprbsd\t15.1p7_1",
            "@@removes gone",
            "@@ask Update now?",
        ]);
        let plan = s.plan.unwrap();
        assert_eq!((plan.kernel.len(), plan.removes.as_deref()), (1, Some("gone")));
    }

    #[test]
    fn a_yes_works() {
        let mut s = asked();
        s.answered(true);
        assert_eq!(s.state(), State::Working);
    }

    #[test]
    fn a_no_stops() {
        let mut s = asked();
        s.answered(false);
        assert_eq!(s.state(), State::Stopping);
    }

    #[test]
    fn an_answer_takes_the_question_away() {
        let mut s = asked();
        s.answered(true);
        assert_eq!(s.question, None);
    }

    #[test]
    fn a_second_plan_replaces_the_first() {
        let mut s = session(&["@@plan pkg", "@@change\tupgrade\tpkg\t1\t2\t-", "@@ask Update pkg now?"]);
        s.answered(true);
        for l in ["@@pkg-updated", "@@plan update", "@@change\tupgrade\tfoo\t1\t2\t-", "@@ask Update now?"] {
            s.line(l);
        }
        let names: Vec<String> = s.plan.unwrap().rows.into_iter().map(|r| r.change.name).collect();
        assert_eq!(names, ["foo"]);
    }

    #[test]
    fn keeps_pkg_s_update_past_the_next_plan() {
        let s =
            session(&["@@plan pkg", "@@ask Update pkg now?", "@@pkg-updated", "@@plan update", "@@ask Update now?"]);
        assert!(s.pkg_updated);
    }

    #[test]
    fn checks_again_once_pkg_is_updated() {
        let mut s = session(&["@@plan pkg", "@@ask Update pkg now?"]);
        s.answered(true);
        s.line("@@pkg-updated");
        assert_eq!(s.state(), State::Checking);
    }

    #[test]
    fn a_yes_is_kept_to_the_end() {
        let mut s = asked();
        s.answered(true);
        s.line("@@outcome updated");
        assert!(s.answered_yes());
    }

    #[test]
    fn a_yes_to_pkg_isn_t_a_yes_to_the_next_plan() {
        let mut s = session(&["@@plan pkg", "@@ask Update pkg now?"]);
        s.answered(true);
        s.line("@@pkg-updated");
        assert!(!s.answered_yes());
    }

    #[test]
    fn asks_again_at_the_next_question() {
        let mut s = session(&["@@plan pkg", "@@ask Update pkg now?"]);
        s.answered(true);
        s.line("@@pkg-updated");
        s.line("@@plan update");
        s.line("@@ask Update now?");
        assert_eq!(s.state(), State::Asking);
    }

    #[test]
    fn a_download_marks_no_row() {
        let mut s = asked();
        s.answered(true);
        s.line("@@step fetch 1 2 foo");
        assert_eq!(statuses(&s), [Status::Waiting, Status::Waiting]);
    }

    #[test]
    fn pkg_s_update_ends_its_progress() {
        let mut s = session(&["@@plan pkg", "@@change\tupgrade\tpkg\t1\t2\t-", "@@ask Update pkg now?"]);
        s.answered(true);
        s.line("@@step install 1 1 pkg");
        s.line("@@pkg-updated");
        assert_eq!(s.step, None);
    }

    #[test]
    fn an_install_marks_its_row_installing() {
        let mut s = asked();
        s.answered(true);
        s.line("@@step install 1 2 foo");
        assert_eq!(statuses(&s), [Status::Installing, Status::Waiting]);
    }

    #[test]
    fn the_next_install_marks_the_one_before_done() {
        let mut s = asked();
        s.answered(true);
        s.line("@@step install 1 2 foo");
        s.line("@@step install 2 2 bar");
        assert_eq!(statuses(&s), [Status::Done, Status::Installing]);
    }

    #[test]
    fn the_last_install_stays_installing_until_more_comes() {
        let mut s = asked();
        s.answered(true);
        s.line("@@step install 1 1 foo");
        assert_eq!(statuses(&s), [Status::Installing, Status::Waiting]);
    }

    #[test]
    fn the_next_run_marks_the_last_install_done() {
        let mut s = asked();
        s.answered(true);
        s.line("@@step install 1 1 foo");
        s.line("@@run");
        assert_eq!(statuses(&s), [Status::Done, Status::Waiting]);
    }

    #[test]
    fn a_removal_marks_its_row_removing_then_removed() {
        let mut s = session(&["@@plan update", "@@change\tremove\tgone\t1\t-\t-", "@@ask Update now?"]);
        s.answered(true);
        s.line("@@step remove 1 1 gone");
        s.line("@@run");
        assert_eq!(statuses(&s), [Status::Removed]);
    }

    #[test]
    fn updated_marks_every_row_done() {
        let mut s = asked();
        s.answered(true);
        s.line("@@outcome updated");
        assert_eq!(statuses(&s), [Status::Done, Status::Done]);
    }

    #[test]
    fn a_download_s_line_counts_it_done() {
        let mut s = asked();
        s.line("@@step fetch 1 4 foo");
        assert_eq!(s.fraction(), Some(0.25));
    }

    #[test]
    fn an_install_s_line_counts_it_started() {
        let mut s = asked();
        s.line("@@step install 1 4 foo");
        assert_eq!(s.fraction(), Some(0.0));
    }

    #[test]
    fn a_new_run_doesn_t_know_how_far_it_is() {
        let mut s = asked();
        s.line("@@step install 1 4 foo");
        s.line("@@run");
        assert_eq!(s.fraction(), None);
    }

    /// The session after a yes, the lines, the result line and the exit.
    fn ended(lines: &[&str], result: i32) -> Session {
        let mut s = asked();
        s.answered(true);
        for l in lines {
            s.line(l);
        }
        s.line(&format!("@@result {result}"));
        s.exited(Some(result), true);
        s
    }

    #[test]
    fn ends_updated() {
        assert_eq!(ended(&["@@outcome updated"], 0).end, Some(End::Updated));
    }

    #[test]
    fn is_finished_once_it_ends() {
        assert_eq!(ended(&["@@outcome updated"], 0).state(), State::Finished);
    }

    #[test]
    fn ends_declined() {
        assert_eq!(ended(&["@@outcome declined"], 0).end, Some(End::Declined));
    }

    #[test]
    fn ends_current() {
        assert_eq!(ended(&["@@outcome current"], 0).end, Some(End::Current));
    }

    #[test]
    fn ends_held() {
        assert_eq!(ended(&["@@outcome held"], 0).end, Some(End::Held));
    }

    #[test]
    fn a_success_without_an_outcome_is_a_failure() {
        assert!(matches!(ended(&[], 0).end, Some(End::Failed(_))));
    }

    #[test]
    fn a_failure_says_the_update_s_last_error() {
        let s = ended(&["ERROR: first", "@@be update-1", "ERROR: pkg's update failed (above).", "more"], 1);
        assert_eq!(s.end, Some(End::Failed("Pkg's update failed (above).".into())));
    }

    #[test]
    fn a_failure_keeps_the_boot_environment() {
        let s = ended(&["@@be update-1", "ERROR: no"], 1);
        assert_eq!(s.be.as_deref(), Some("update-1"));
    }

    #[test]
    fn a_failure_stops_the_row_being_installed() {
        let s = ended(&["@@step install 1 2 foo", "ERROR: no"], 1);
        assert_eq!(statuses(&s), [Status::Stopped, Status::Waiting]);
    }

    #[test]
    fn a_failure_without_an_error_line_says_the_last_line() {
        assert_eq!(ended(&["pkg: out of space"], 1).end, Some(End::Failed("pkg: out of space".into())));
    }

    #[test]
    fn keeps_each_restart() {
        let s = ended(&["@@restart A.", "@@restart B.", "@@outcome updated"], 0);
        assert_eq!(s.restarts, ["A.", "B."]);
    }

    const HELD: [&str; 6] = [
        "@@notes",
        "Held back for now; the next update tries them again:",
        "  config 1: pkg held back its update to 2 itself, to solve a problem in its plan.",
        "@@outcome held",
        "Nothing else to update.",
        "@@result 0",
    ];

    #[test]
    fn keeps_the_closing_lines_as_notes() {
        let mut s = session(&HELD);
        s.exited(Some(0), true);
        assert_eq!(s.notes, [HELD[1], HELD[2]]);
    }

    #[test]
    fn keeps_the_closing_lines_after_pkg_s_update_too() {
        let mut s = session(&["@@plan pkg", "@@change\tupgrade\tpkg\t1\t2\t-", "@@ask Update pkg now?"]);
        s.answered(true);
        s.line("@@pkg-updated");
        for l in HELD {
            s.line(l);
        }
        s.exited(Some(0), true);
        assert_eq!((s.end, s.notes.len()), (Some(End::Held), 2));
    }

    #[test]
    fn the_closing_lines_aren_t_the_plan_s_notes() {
        let mut s = session(&["@@plan pkg", "@@ask Update pkg now?"]);
        s.answered(true);
        for l in ["@@pkg-updated"].into_iter().chain(HELD) {
            s.line(l);
        }
        assert_eq!(s.plan.map(|p| p.notes), Some(Vec::new()));
    }

    #[test]
    fn keeps_the_kernel_s_boot_environment() {
        let s = ended(&["@@kernel-be kernel-1", "@@outcome updated"], 0);
        assert_eq!(s.kernel_be.as_deref(), Some("kernel-1"));
    }

    #[test]
    fn keeps_why_the_log_failed() {
        let s = ended(&["@@outcome updated", "@@log-failed tee: no space"], 0);
        assert_eq!(s.log_failed.as_deref(), Some("tee: no space"));
    }

    /// An exit without the run's header or result line.
    fn refused(lines: &[&str], status: i32, wheel: bool) -> Option<End> {
        let mut s = raw(lines);
        s.exited(Some(status), wheel);
        s.end
    }

    #[test]
    fn a_dismissed_password_box_is_a_cancel() {
        assert_eq!(refused(&[], polkit::DISMISSED, true), Some(End::Cancelled));
    }

    #[test]
    fn a_refusal_to_a_member_of_wheel_is_a_cancel() {
        assert_eq!(
            refused(&["Error executing command as another user: Not authorized"], polkit::REFUSED, true),
            Some(End::Cancelled)
        );
    }

    #[test]
    fn a_refusal_to_anyone_else_says_who_may() {
        assert_eq!(refused(&["Not authorized"], polkit::REFUSED, false), Some(End::Failed(polkit::NOT_ALLOWED.into())));
    }

    #[test]
    fn a_refusal_without_an_agent_says_so() {
        let lines = ["Error creating textual authentication agent: no terminal"];
        assert_eq!(refused(&lines, polkit::REFUSED, true), Some(End::Failed(polkit::NO_AGENT.into())));
    }

    #[test]
    fn a_failure_of_pkexec_itself_says_why() {
        let lines = ["Cannot run program /p/libexec/hyprbsd/update: No such file or directory"];
        assert_eq!(refused(&lines, polkit::REFUSED, true), Some(End::Failed(lines[0].into())));
    }

    #[test]
    fn a_clean_exit_without_a_header_is_incompatible() {
        assert_eq!(refused(&[], 0, true), Some(End::Incompatible(Mismatch::Version(None))));
    }

    #[test]
    fn a_clean_exit_with_only_text_and_no_header_is_incompatible() {
        assert_eq!(refused(&["Everything is up to date."], 0, true), Some(End::Incompatible(Mismatch::Version(None))));
    }

    #[test]
    fn a_failure_before_the_update_ran_says_why() {
        let lines = ["ERROR: couldn't open /var/log/hyprbsd-update.log; nothing was changed."];
        assert_eq!(
            refused(&lines, 1, true),
            Some(End::Failed("Couldn't open /var/log/hyprbsd-update.log; nothing was changed.".into()))
        );
    }

    #[test]
    fn a_status_126_after_the_result_is_the_update_s() {
        let mut s = session(&["ERROR: it broke", "@@result 126"]);
        s.exited(Some(126), true);
        assert_eq!(s.end, Some(End::Failed("It broke".into())));
    }

    #[test]
    fn a_start_that_failed_ends_it() {
        let mut s = Session::default();
        s.failed("pkexec: not found".into());
        assert_eq!(s.end, Some(End::Failed("pkexec: not found".into())));
    }

    /// The questions, the plan and the end of a session that read the lines.
    fn seen(s: &Session) -> (Option<&str>, bool, Option<&End>) {
        (s.question.as_deref(), s.plan.is_some(), s.end.as_ref())
    }

    #[test]
    fn the_protocol_s_header_stays_out_of_the_log() {
        assert_eq!(session(&[]).log, Vec::<String>::new());
    }

    /// The protocol's header for the version.
    fn header(version: u32) -> String {
        format!("@@protocol {version}")
    }

    #[test]
    fn takes_no_plan_or_question_before_the_header() {
        let s = raw(&["@@plan pkg", "@@change\tupgrade\tpkg\t1\t2\t-", "@@ask Update pkg now?"]);
        assert_eq!(seen(&s), (None, false, Some(&End::Incompatible(Mismatch::Version(None)))));
    }

    #[test]
    fn another_version_of_the_protocol_is_incompatible() {
        let other = header(VERSION + 1);
        let s = raw(&[other.as_str(), "@@plan update", "@@ask Update now?"]);
        assert_eq!(seen(&s), (None, false, Some(&End::Incompatible(Mismatch::Version(Some(VERSION + 1))))));
    }

    #[test]
    fn a_malformed_header_is_incompatible_at_once() {
        assert_eq!(raw(&["@@protocol one"]).end, Some(End::Incompatible(Mismatch::Version(None))));
    }

    #[test]
    fn the_right_header_after_an_incompatible_end_changes_nothing() {
        let right = header(VERSION);
        let s = raw(&["@@plan update", right.as_str(), "@@plan update", "@@ask Update now?"]);
        assert_eq!(seen(&s), (None, false, Some(&End::Incompatible(Mismatch::Version(None)))));
    }

    #[test]
    fn incompatibility_outlasts_the_run_s_end() {
        let other = header(VERSION + 1);
        let mut s = raw(&[other.as_str(), "@@plan pkg", "@@ask Update pkg now?", "@@outcome declined", "@@result 0"]);
        s.exited(Some(0), true);
        assert_eq!(s.end, Some(End::Incompatible(Mismatch::Version(Some(VERSION + 1)))));
    }

    #[test]
    fn an_incompatible_run_is_finished_and_wants_its_input_closed() {
        let s = raw(&[header(VERSION + 1).as_str()]);
        assert_eq!((s.state(), s.incompatible()), (State::Finished, true));
    }

    #[test]
    fn a_compatible_run_keeps_its_input() {
        assert!(!asked().incompatible());
    }

    #[test]
    fn a_second_header_changes_nothing() {
        let other = header(VERSION + 1);
        let s = session(&[other.as_str(), "@@plan update", "@@ask Update now?"]);
        assert_eq!(seen(&s), (Some("Update now?"), true, None));
    }

    #[test]
    fn text_before_the_header_is_kept_in_the_log() {
        let right = header(VERSION);
        let s = raw(&["Not yet", right.as_str()]);
        assert_eq!((s.log.as_slice(), s.end.as_ref()), (&["Not yet".to_owned()][..], None));
    }

    #[test]
    fn a_126_after_the_header_is_the_update_s_failure_not_a_cancel() {
        let mut s = session(&["ERROR: it was stopped"]);
        s.exited(Some(polkit::DISMISSED), true);
        assert_eq!(s.end, Some(End::Failed("It was stopped".into())));
    }

    #[test]
    fn keeps_the_phase() {
        assert_eq!(session(&["@@phase Downloading the updates"]).phase.as_deref(), Some("Downloading the updates"));
    }

    #[test]
    fn a_phase_clears_the_step() {
        let s = session(&["@@step install 1 2 foo", "@@phase Upgrading the packages"]);
        assert_eq!((s.fraction(), s.step), (None, None));
    }

    #[test]
    fn a_plan_ends_the_phase() {
        assert_eq!(session(&["@@phase Checking the update's plan", "@@plan update"]).phase, None);
    }

    /// An upgrade session to 15.2 after the protocol's header and the lines.
    fn upgrade(lines: &[&str]) -> Session {
        let mut s = Session::upgrade(release("15.2"));
        for l in [header(VERSION).as_str()].iter().chain(lines) {
            s.line(l);
        }
        s
    }

    const PREPARE: [&str; 5] = [
        "@@phase Checking the repositories for FreeBSD 15.2",
        "@@plan prepare 15.2",
        "FreeBSD's packages are now built for FreeBSD 15.2.",
        "FreeBSD 15.2 is set up beside the system you're running, which stays as it is.",
        "@@ask Download FreeBSD 15.2 and set it up?",
    ];
    const START: [&str; 4] = [
        "@@plan start 15.2",
        "It has HyprBSD's kernel, for this machine's Intel Wi-Fi.",
        "@@removes old",
        "@@ask Start FreeBSD 15.2 at the next restart?",
    ];

    #[test]
    fn an_upgrade_session_runs_the_upgrade_to_its_release() {
        assert_eq!(Session::upgrade(release("15.2")).run, Run::Upgrade(release("15.2")));
    }

    #[test]
    fn the_upgrade_s_first_question_with_its_notes() {
        let s = upgrade(&PREPARE);
        let plan = s.plan.expect("a plan");
        assert_eq!(
            (s.question.as_deref(), plan.kind, plan.notes),
            (
                Some("Download FreeBSD 15.2 and set it up?"),
                PlanKind::Prepare(release("15.2")),
                PREPARE[2..4].iter().map(|n| n.to_string()).collect::<Vec<_>>()
            )
        );
    }

    #[test]
    fn the_upgrade_s_second_question_replaces_the_first_with_the_summary() {
        let mut s = upgrade(&PREPARE);
        s.answered(true);
        for l in ["@@phase Upgrading pkg", "@@run", "@@step install 1 3 pkg"].iter().chain(&START) {
            s.line(l);
        }
        let plan = s.plan.clone().expect("a plan");
        assert_eq!(
            (s.state(), plan.kind, plan.notes, plan.removes.as_deref()),
            (State::Asking, PlanKind::Start(release("15.2")), vec![START[1].to_owned()], Some("old"))
        );
    }

    #[test]
    fn preparing_is_working() {
        let mut s = upgrade(&PREPARE);
        s.answered(true);
        s.line("@@phase Upgrading the packages");
        assert_eq!(s.state(), State::Working);
    }

    #[test]
    fn a_plan_for_another_release_is_incompatible() {
        let s = upgrade(&["@@plan prepare 15.3", "@@ask Download FreeBSD 15.3 and set it up?"]);
        assert_eq!(
            (s.end, s.plan.is_some(), s.question),
            (Some(End::Incompatible(Mismatch::Plan(PlanKind::Prepare(release("15.3"))))), false, None)
        );
    }

    #[test]
    fn an_update_s_plan_in_an_upgrade_is_incompatible() {
        assert_eq!(upgrade(&["@@plan update"]).end, Some(End::Incompatible(Mismatch::Plan(PlanKind::Update))));
    }

    #[test]
    fn an_upgrade_s_plan_in_an_update_is_incompatible() {
        assert_eq!(
            session(&["@@plan prepare 15.2"]).end,
            Some(End::Incompatible(Mismatch::Plan(PlanKind::Prepare(release("15.2")))))
        );
    }

    #[test]
    fn another_run_s_plan_outlasts_the_run_s_end() {
        let mut s = upgrade(&["@@plan update", "@@outcome declined", "@@result 0"]);
        s.exited(Some(0), true);
        assert_eq!(s.end, Some(End::Incompatible(Mismatch::Plan(PlanKind::Update))));
    }

    #[test]
    fn an_upgrade_that_ends_with_an_update_s_outcome_didn_t_say_how() {
        let s = prepared(&["@@outcome updated"], 0);
        assert_eq!(s.end, Some(End::Failed("It ended without saying how; the log has what it did.".into())));
    }

    #[test]
    fn an_update_that_ends_prepared_didn_t_say_how() {
        let s = update_ended(&["@@outcome prepared"], Some(0), Some(0));
        assert_eq!(s.end, Some(End::Failed("It ended without saying how; the log has what it did.".into())));
    }

    /// An upgrade that answered yes twice, then the lines, its result and exit.
    fn prepared(lines: &[&str], result: i32) -> Session {
        let mut s = upgrade(&PREPARE);
        s.answered(true);
        for l in START {
            s.line(l);
        }
        s.answered(true);
        for l in lines {
            s.line(l);
        }
        s.line(&format!("@@result {result}"));
        s.exited(Some(result), true);
        s
    }

    const ARMED: [&str; 4] =
        ["@@notes", "The first start is checked.", "@@restart Restart when you're ready.", "@@outcome prepared"];

    #[test]
    fn ends_prepared_with_the_notes_and_the_restart() {
        let s = prepared(&ARMED, 0);
        assert_eq!(
            (s.end, s.notes, s.restarts),
            (
                Some(End::Prepared),
                vec!["The first start is checked.".to_owned()],
                vec!["Restart when you're ready.".to_owned()]
            )
        );
    }

    #[test]
    fn a_log_failure_after_arming_stays_prepared() {
        let s = prepared(&[&ARMED[..], &["@@log-failed tee: no space"]].concat(), 0);
        assert_eq!((s.end, s.log_failed.as_deref()), (Some(End::Prepared), Some("tee: no space")));
    }

    #[test]
    fn an_arming_failure_isn_t_prepared() {
        let s = prepared(&["ERROR: bectl couldn't set boot environment x to start once, so it's removed."], 1);
        assert_eq!(
            s.end,
            Some(End::Failed("Bectl couldn't set boot environment x to start once, so it's removed.".into()))
        );
    }

    /// The update session ended by the lines, the result and the exit status.
    fn update_ended(lines: &[&str], result: Option<i32>, status: Option<i32>) -> Session {
        let mut s = session(lines);
        if let Some(r) = result {
            s.line(&format!("@@result {r}"));
        }
        s.exited(status, true);
        s
    }

    #[test]
    fn the_move_may_follow_an_update_that_ended_well() {
        let ends = ["updated", "declined", "current", "held"]
            .map(|o| update_ended(&[format!("@@outcome {o}").as_str()], Some(0), Some(0)).may_move_on());
        assert_eq!(ends, [true; 4]);
    }

    #[test]
    fn but_not_one_that_failed_was_cancelled_or_didn_t_match() {
        let failed = update_ended(&["ERROR: no"], Some(1), Some(1));
        let unsaid = update_ended(&[], Some(0), Some(0));
        let mut cancelled = Session::default();
        cancelled.exited(Some(polkit::DISMISSED), true);
        let mut other = raw(&[header(VERSION + 1).as_str()]);
        other.exited(Some(0), true);
        assert_eq!(
            [&failed, &unsaid, &cancelled, &other].map(Session::may_move_on),
            [false; 4],
            "{:?}",
            [failed.end, unsaid.end, cancelled.end, other.end]
        );
    }

    #[test]
    fn nor_one_still_running() {
        assert!(!asked().may_move_on());
    }

    #[test]
    fn nor_one_that_asks_for_a_restart() {
        let kernel = update_ended(
            &["@@kernel-be kernel-1", "@@restart Restart to start the new kernel.", "@@outcome updated"],
            Some(0),
            Some(0),
        );
        let health = update_ended(&["@@restart Restart to finish the update.", "@@outcome current"], Some(0), Some(0));
        assert_eq!([&kernel, &health].map(Session::may_move_on), [false; 2]);
    }

    #[test]
    fn nor_an_upgrade() {
        assert!(!prepared(&ARMED, 0).may_move_on());
    }

    #[test]
    fn an_upgrade_session_takes_no_plan_before_its_header() {
        let mut s = Session::upgrade(release("15.2"));
        s.line("@@plan prepare 15.2");
        assert_eq!(
            (s.end, s.plan.is_some(), s.be, s.phase, s.question),
            (Some(End::Incompatible(Mismatch::Version(None))), false, None, None, None)
        );
    }

    #[test]
    fn a_127_after_the_header_is_the_update_s_failure_not_a_refusal() {
        let mut s = session(&["Error executing command as another user: Not authorized"]);
        s.exited(Some(polkit::REFUSED), true);
        assert_eq!(s.end, Some(End::Failed("Error executing command as another user: Not authorized".into())));
    }
}
