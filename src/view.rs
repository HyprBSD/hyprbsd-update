//! The window's words: its heading, each row's status, pkg's step, the lines
//! after the update, and what closing the window does.

use crate::protocol::{Kind, PlanKind, Stage, Step, VERSION};
use crate::session::{End, Row, Session, State, Status};

/// What closing the window does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// It closes; an update still checking stops at its question.
    Now,
    /// The question is answered no, and it closes when the update ends.
    DeclineFirst,
    /// It closes when the update ends.
    AfterEnd,
    /// It stays open while the update installs.
    Refused,
}

pub fn closing(state: State) -> Closing {
    match state {
        State::Checking | State::Finished => Closing::Now,
        State::Asking => Closing::DeclineFirst,
        State::Stopping => Closing::AfterEnd,
        State::Working => Closing::Refused,
    }
}

/// The heading and the line under it.
pub fn heading(session: &Session) -> (String, String) {
    let incompatible;
    let (heading, under) = match &session.end {
        Some(End::Incompatible(found)) => {
            let sends =
                found.map_or_else(|| "doesn't send one it can read".to_owned(), |v| format!("sends version {v}"));
            incompatible = format!(
                "The window reads version {VERSION} of hyprbsd update's window output, and this system's hyprbsd \
                 {sends}. Run hyprbsd update in a terminal instead."
            );
            ("HyprBSD Update doesn't match this system's hyprbsd", incompatible.as_str())
        }
        Some(End::Updated) => ("Updated", ""),
        Some(End::Declined) if session.pkg_updated => ("pkg was updated", "The rest wasn't installed."),
        Some(End::Declined) => ("Nothing was installed", "Nothing was changed."),
        Some(End::Current) => ("Everything is up to date", ""),
        Some(End::Held) => ("Nothing else to update", "What's held back waits for the next update."),
        Some(End::Failed(why)) => ("The update failed", why.as_str()),
        Some(End::Cancelled) => ("No password given", "Nothing was changed."),
        None => match session.state() {
            State::Asking if session.plan.as_ref().is_some_and(|p| p.kind == PlanKind::Pkg) => {
                ("pkg has an update of its own", "It goes first, on its own; the rest is planned after it.")
            }
            State::Asking => ("Updates are ready", "Nothing is installed until you choose Update now."),
            State::Working => ("Installing updates", ""),
            State::Stopping => ("Stopping", "Nothing more is installed."),
            State::Checking | State::Finished => {
                ("Checking for updates", session.log.last().map_or("", String::as_str))
            }
        },
    };
    (heading.to_owned(), under.to_owned())
}

/// A row's status: its change until the person says yes, then how it's going.
pub fn status(row: &Row, answered: bool) -> &'static str {
    match (row.status, answered) {
        (Status::Waiting, false) => match row.change.kind {
            Kind::Install => "New",
            Kind::Upgrade => "Upgrade",
            Kind::Downgrade => "Downgrade",
            Kind::Reinstall => "Reinstall",
            Kind::Remove => "Remove",
        },
        (Status::Waiting, true) => "Waiting",
        (Status::Installing, _) => "Installing",
        (Status::Removing, _) => "Removing",
        (Status::Done, _) => "Done",
        (Status::Removed, _) => "Removed",
        (Status::Stopped, _) => "Stopped",
    }
}

/// pkg's step, "Installing package 3 of 12".
pub fn step(step: &Step) -> String {
    let doing = match step.stage {
        Stage::Fetch => "Downloading",
        Stage::Install => "Installing",
        Stage::Remove => "Removing",
    };
    format!("{doing} package {} of {}", step.n, step.total)
}

/// A line shown once the update has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    Plain(String),
    Strong(String),
    Warning(String),
}

/// The lines shown once the update has ended: its closing lines (what's held
/// back and why), the boot environment to go back to, the new kernel's, the
/// restarts it asks for, a log it couldn't write.
pub fn after(session: &Session) -> Vec<After> {
    let mut lines: Vec<After> = session.notes.iter().map(|n| After::Plain(n.clone())).collect();
    if let Some(be) = &session.be {
        lines.push(After::Plain(format!("To go back to the system as it was, choose {be} in the boot menu.")));
    }
    if let Some(be) = &session.kernel_be {
        lines.push(After::Plain(format!("The new kernel is in boot environment {be}.")));
    }
    lines.extend(session.restarts.iter().map(|r| After::Strong(r.clone())));
    if let Some(why) = &session.log_failed {
        lines.push(After::Warning(format!("The update's log couldn't be written: {why}")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Change;

    /// The session after the protocol's header and the lines.
    fn session(lines: &[&str]) -> Session {
        let mut s = Session::default();
        s.line(&format!("@@protocol {VERSION}"));
        for l in lines {
            s.line(l);
        }
        s
    }

    #[test]
    fn another_version_names_both() {
        let mut s = Session::default();
        s.line(&format!("@@protocol {}", VERSION + 1));
        assert_eq!(
            heading(&s),
            (
                "HyprBSD Update doesn't match this system's hyprbsd".to_owned(),
                format!(
                    "The window reads version {VERSION} of hyprbsd update's window output, and this system's \
                     hyprbsd sends version {}. Run hyprbsd update in a terminal instead.",
                    VERSION + 1
                )
            )
        );
    }

    #[test]
    fn no_version_says_it_sends_none_it_can_read() {
        let mut s = Session::default();
        s.line("@@plan update");
        assert_eq!(
            heading(&s).1,
            format!(
                "The window reads version {VERSION} of hyprbsd update's window output, and this system's hyprbsd \
                 doesn't send one it can read. Run hyprbsd update in a terminal instead."
            )
        );
    }

    fn ended(lines: &[&str], result: i32) -> Session {
        let mut s = session(lines);
        s.line(&format!("@@result {result}"));
        s.exited(Some(result), true);
        s
    }

    #[test]
    fn closing_while_checking_closes_now() {
        assert_eq!(closing(State::Checking), Closing::Now);
    }

    #[test]
    fn closing_at_the_question_declines_first() {
        assert_eq!(closing(State::Asking), Closing::DeclineFirst);
    }

    #[test]
    fn closing_while_stopping_waits_for_the_end() {
        assert_eq!(closing(State::Stopping), Closing::AfterEnd);
    }

    #[test]
    fn closing_while_installing_is_refused() {
        assert_eq!(closing(State::Working), Closing::Refused);
    }

    #[test]
    fn closing_at_the_end_closes_now() {
        assert_eq!(closing(State::Finished), Closing::Now);
    }

    #[test]
    fn the_heading_while_checking() {
        assert_eq!(heading(&session(&["Checking..."])).0, "Checking for updates");
    }

    #[test]
    fn the_line_under_it_while_checking_is_the_update_s_latest() {
        assert_eq!(
            heading(&session(&["Downloading the updates; nothing is changed yet."])).1,
            "Downloading the updates; nothing is changed yet."
        );
    }

    #[test]
    fn the_heading_for_the_update_s_question() {
        assert_eq!(heading(&session(&["@@plan update", "@@ask Update now?"])).0, "Updates are ready");
    }

    #[test]
    fn says_nothing_is_installed_before_the_answer() {
        assert_eq!(
            heading(&session(&["@@plan update", "@@ask Update now?"])).1,
            "Nothing is installed until you choose Update now."
        );
    }

    #[test]
    fn the_heading_for_pkg_s_question() {
        assert_eq!(heading(&session(&["@@plan pkg", "@@ask Update pkg now?"])).0, "pkg has an update of its own");
    }

    #[test]
    fn the_heading_once_updated() {
        assert_eq!(heading(&ended(&["@@outcome updated"], 0)).0, "Updated");
    }

    #[test]
    fn a_no_after_pkg_updated_says_pkg_was() {
        let s = ended(&["@@plan pkg", "@@ask Update pkg now?", "@@pkg-updated", "@@outcome declined"], 0);
        assert_eq!(heading(&s), ("pkg was updated".to_owned(), "The rest wasn't installed.".to_owned()));
    }

    #[test]
    fn a_no_says_nothing_was_installed() {
        assert_eq!(heading(&ended(&["@@outcome declined"], 0)).0, "Nothing was installed");
    }

    #[test]
    fn up_to_date_says_so() {
        assert_eq!(
            heading(&ended(&["Everything is up to date.", "@@outcome current"], 0)).0,
            "Everything is up to date"
        );
    }

    #[test]
    fn held_back_says_nothing_else_to_update() {
        assert_eq!(heading(&ended(&["@@outcome held"], 0)).0, "Nothing else to update");
    }

    #[test]
    fn a_failure_gives_why_under_the_heading() {
        assert_eq!(
            heading(&ended(&["ERROR: no network"], 1)),
            ("The update failed".to_owned(), "No network".to_owned())
        );
    }

    fn row(kind: Kind, status: Status) -> Row {
        Row { change: Change { kind, name: "x".into(), old: None, new: None }, status }
    }

    #[test]
    fn a_row_before_the_answer_says_its_change() {
        assert_eq!(status(&row(Kind::Install, Status::Waiting), false), "New");
    }

    #[test]
    fn a_removal_before_the_answer_says_so() {
        assert_eq!(status(&row(Kind::Remove, Status::Waiting), false), "Remove");
    }

    #[test]
    fn a_row_after_the_answer_says_it_waits() {
        assert_eq!(status(&row(Kind::Upgrade, Status::Waiting), true), "Waiting");
    }

    #[test]
    fn a_row_being_installed_says_so() {
        assert_eq!(status(&row(Kind::Upgrade, Status::Installing), true), "Installing");
    }

    #[test]
    fn a_step_says_its_number_of_the_total() {
        let s = Step { stage: Stage::Install, n: 3, total: 12, name: "x".into() };
        assert_eq!(step(&s), "Installing package 3 of 12");
    }

    #[test]
    fn a_download_s_step() {
        let s = Step { stage: Stage::Fetch, n: 1, total: 2, name: "x".into() };
        assert_eq!(step(&s), "Downloading package 1 of 2");
    }

    #[test]
    fn after_starts_with_the_update_s_closing_lines() {
        let s = ended(&["@@notes", "Held back for now:", "  config 1: why.", "@@outcome held"], 0);
        assert_eq!(after(&s), [After::Plain("Held back for now:".into()), After::Plain("  config 1: why.".into())]);
    }

    #[test]
    fn after_names_the_boot_environment_to_go_back_to() {
        assert_eq!(
            after(&ended(&["@@be update-1", "@@outcome updated"], 0)),
            [After::Plain("To go back to the system as it was, choose update-1 in the boot menu.".into())]
        );
    }

    #[test]
    fn after_names_the_new_kernel_s_and_the_restart() {
        assert_eq!(
            after(&ended(&["@@kernel-be kernel-1", "@@restart Restart to start it.", "@@outcome updated"], 0)),
            [
                After::Plain("The new kernel is in boot environment kernel-1.".into()),
                After::Strong("Restart to start it.".into())
            ]
        );
    }

    #[test]
    fn after_warns_of_a_log_it_couldn_t_write() {
        assert_eq!(
            after(&ended(&["@@outcome updated", "@@log-failed no space"], 0)),
            [After::Warning("The update's log couldn't be written: no space".into())]
        );
    }

    #[test]
    fn a_plan_kind_is_named() {
        assert_eq!(
            heading(&session(&["@@plan pkg", "@@ask Update pkg now?"])).1,
            "It goes first, on its own; the rest is planned after it."
        );
    }

    #[test]
    fn the_heading_while_installing() {
        let mut s = session(&["@@plan update", "@@ask Update now?"]);
        s.answered(true);
        assert_eq!(heading(&s).0, "Installing updates");
    }

    #[test]
    fn the_heading_once_cancelled() {
        let mut s = Session::default();
        s.exited(Some(hyprbsd_gui_common::polkit::DISMISSED), true);
        assert_eq!(heading(&s), ("No password given".to_owned(), "Nothing was changed.".to_owned()));
    }

    #[test]
    fn a_plan_kind_for_pkg_is_kept() {
        assert_eq!(session(&["@@plan pkg"]).plan.map(|p| p.kind), Some(PlanKind::Pkg));
    }

    #[test]
    fn a_failure_ends_failed() {
        assert!(matches!(ended(&["ERROR: no"], 1).end, Some(End::Failed(_))));
    }
}
