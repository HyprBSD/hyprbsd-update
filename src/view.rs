//! The window's words: its heading, each row's status, pkg's step, the
//! answers' buttons, the offer of the next release, the lines after the run,
//! and what closing the window does.

use crate::protocol::{Kind, PlanKind, Release, Stage, Step, VERSION};
use crate::session::{End, Mismatch, Row, Run, Session, State, Status, UNSAID};

/// What closing the window does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// It closes; a run still checking stops at its question.
    Now,
    /// The question is answered no, and it closes when the run ends.
    DeclineFirst,
    /// It closes when the run ends.
    AfterEnd,
    /// It stays open while the run installs.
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
    match (session.run, &session.end) {
        (_, None) => running(session),
        (_, Some(End::Incompatible(found))) => incompatible(session, *found),
        (_, Some(End::Cancelled)) => words("No password given", "Nothing was changed."),
        (Run::Update, Some(End::Updated)) => words("Updated", ""),
        (Run::Update, Some(End::Declined)) if session.pkg_updated => {
            words("pkg was updated", "The rest wasn't installed.")
        }
        (Run::Update, Some(End::Declined)) => words("Nothing was installed", "Nothing was changed."),
        (Run::Update, Some(End::Current)) => words("Everything is up to date", ""),
        (Run::Update, Some(End::Held)) => {
            words("Nothing else to update", "What's held back waits for the next update.")
        }
        (Run::Upgrade(release), Some(End::Prepared)) => {
            (format!("FreeBSD {release} starts at the next restart"), String::new())
        }
        (Run::Upgrade(_), Some(End::Declined)) => words("Nothing was changed", ""),
        (_, Some(End::Failed(why))) => (format!("The {} failed", noun(session)), why.clone()),
        // Session::exited ends a run only with its own outcomes.
        (Run::Update, Some(End::Prepared)) | (Run::Upgrade(_), Some(End::Updated | End::Current | End::Held)) => {
            (format!("The {} failed", noun(session)), UNSAID.to_owned())
        }
    }
}

/// The heading and the line under it while the run hasn't ended.
fn running(session: &Session) -> (String, String) {
    let plan = session.plan.as_ref().map(|p| p.kind);
    match (session.run, session.state()) {
        (Run::Update, State::Asking) if plan == Some(PlanKind::Pkg) => {
            words("pkg has an update of its own", "It goes first, on its own; the rest is planned after it.")
        }
        (Run::Update, State::Asking) => words("Updates are ready", "Nothing is installed until you choose Update now."),
        (Run::Update, State::Working) => ("Installing updates".to_owned(), doing(session)),
        (Run::Update, State::Stopping) => words("Stopping", "Nothing more is installed."),
        (Run::Update, State::Checking | State::Finished) => ("Checking for updates".to_owned(), doing(session)),
        (Run::Upgrade(release), State::Asking) if matches!(plan, Some(PlanKind::Start(_))) => {
            (format!("FreeBSD {release} is ready"), String::new())
        }
        (Run::Upgrade(release), State::Asking) => (format!("FreeBSD {release} is available"), String::new()),
        (Run::Upgrade(release), State::Working) => (format!("Preparing FreeBSD {release}"), doing(session)),
        (Run::Upgrade(_), State::Stopping) => words("Stopping", ""),
        (Run::Upgrade(release), State::Checking | State::Finished) => {
            (format!("Checking FreeBSD {release}"), doing(session))
        }
    }
}

fn words(heading: &str, under: &str) -> (String, String) {
    (heading.to_owned(), under.to_owned())
}

/// What the session runs: hyprbsd update or hyprbsd upgrade.
fn noun(session: &Session) -> &'static str {
    match session.run {
        Run::Update => "update",
        Run::Upgrade(_) => "upgrade",
    }
}

/// The plan's removals.
pub fn removes(session: &Session, names: &str) -> String {
    format!("This {} removes {names}.", noun(session))
}

/// What the run is doing now; while it checks, its latest line without a phase.
fn doing(session: &Session) -> String {
    match (&session.phase, session.state()) {
        (Some(phase), _) => phase.clone(),
        (None, State::Checking) => session.log.last().cloned().unwrap_or_default(),
        (None, _) => String::new(),
    }
}

/// The heading and the line under it for a run that sent what the window
/// can't read.
fn incompatible(session: &Session, mismatch: Mismatch) -> (String, String) {
    let line = match mismatch {
        Mismatch::Version(version) => {
            let sends =
                version.map_or_else(|| "doesn't send one it can read".to_owned(), |v| format!("sends version {v}"));
            let command = format!("hyprbsd {}", noun(session));
            format!(
                "The window reads version {VERSION} of {command}'s window output, and this system's hyprbsd \
                 {sends}. Run {command} in a terminal instead."
            )
        }
        Mismatch::Plan(plan) => {
            let planned = match plan {
                PlanKind::Pkg | PlanKind::Update => Run::Update,
                PlanKind::Prepare(release) | PlanKind::Start(release) => Run::Upgrade(release),
            };
            let command = match session.run {
                Run::Update => "hyprbsd update".to_owned(),
                Run::Upgrade(release) => format!("hyprbsd upgrade {release}"),
            };
            format!(
                "The window asked for {}, and this system's hyprbsd planned {}. Run {command} in a terminal \
                 instead.",
                run_words(session.run),
                run_words(planned)
            )
        }
    };
    ("HyprBSD Update doesn't match this system's hyprbsd".to_owned(), line)
}

/// A run in words: an update, or the upgrade to its release.
fn run_words(run: Run) -> String {
    match run {
        Run::Update => "an update".to_owned(),
        Run::Upgrade(release) => format!("the upgrade to FreeBSD {release}"),
    }
}

/// The button for no at a question.
pub const NOT_NOW: &str = "Not now";

/// The button for yes at the question.
pub fn yes(session: &Session) -> String {
    match (session.run, session.plan.as_ref().map(|p| p.kind)) {
        (Run::Upgrade(release), Some(PlanKind::Prepare(_))) => format!("Prepare FreeBSD {release}"),
        (Run::Upgrade(_), Some(PlanKind::Start(_))) => "Start at the next restart".to_owned(),
        _ => "Update now".to_owned(),
    }
}

/// The upgrade's question, shown above its buttons.
pub fn question(session: &Session) -> Option<&str> {
    match session.run {
        Run::Upgrade(_) => session.question.as_deref(),
        Run::Update => None,
    }
}

/// The offer of the next release while the update runs, and its button.
pub fn offer(release: &Release) -> (String, String) {
    (format!("FreeBSD {release} is available."), format!("Move to FreeBSD {release}"))
}

/// Whether the offer is shown: while the update runs, and after it only if
/// the move may follow.
pub fn offer_shown(session: &Session) -> bool {
    session.end.is_none() || session.may_move_on()
}

/// Why the window stays open.
pub fn refused(session: &Session) -> String {
    match &session.run {
        Run::Update => "The update is installing; the window can close once it ends.".to_owned(),
        Run::Upgrade(release) => format!("FreeBSD {release} is being prepared; the window can close once that ends."),
    }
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

/// Whether the plan is shown: an upgrade's only until it ends.
pub fn plan_shown(session: &Session) -> bool {
    !(matches!(session.run, Run::Upgrade(_)) && session.end.is_some())
}

/// A line shown once the run has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    Plain(String),
    Strong(String),
    Warning(String),
}

/// The lines shown once the run has ended: its closing lines (what's held
/// back and why, how the first start is judged), the boot environment to go
/// back to, the new kernel's, the restarts it asks for, a log it couldn't
/// write.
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
        lines.push(After::Warning(format!("The {}'s log couldn't be written: {why}", noun(session))));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Change;
    use crate::protocol::release;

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
    fn an_upgrade_s_plan_in_an_update_names_both() {
        assert_eq!(
            heading(&session(&["@@plan prepare 15.2"])).1,
            "The window asked for an update, and this system's hyprbsd planned the upgrade to FreeBSD 15.2. \
             Run hyprbsd update in a terminal instead."
        );
    }

    #[test]
    fn a_plan_for_another_release_names_both() {
        assert_eq!(
            heading(&upgrade(&["@@plan start 15.3"])).1,
            "The window asked for the upgrade to FreeBSD 15.2, and this system's hyprbsd planned the upgrade to \
             FreeBSD 15.3. Run hyprbsd upgrade 15.2 in a terminal instead."
        );
    }

    #[test]
    fn an_update_s_plan_in_an_upgrade_names_both() {
        assert_eq!(
            heading(&upgrade(&["@@plan update"])).1,
            "The window asked for the upgrade to FreeBSD 15.2, and this system's hyprbsd planned an update. \
             Run hyprbsd upgrade 15.2 in a terminal instead."
        );
    }

    #[test]
    fn pkg_s_plan_in_an_upgrade_names_an_update() {
        assert_eq!(
            heading(&upgrade(&["@@plan pkg"])).1,
            "The window asked for the upgrade to FreeBSD 15.2, and this system's hyprbsd planned an update. \
             Run hyprbsd upgrade 15.2 in a terminal instead."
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

    #[test]
    fn the_phase_under_the_heading_while_checking() {
        assert_eq!(
            heading(&session(&["Downloading the updates; nothing is changed yet.", "@@phase Downloading the updates"])),
            ("Checking for updates".to_owned(), "Downloading the updates".to_owned())
        );
    }

    /// An upgrade session to 15.2 after the protocol's header and the lines.
    fn upgrade(lines: &[&str]) -> Session {
        let mut s = Session::upgrade(release("15.2"));
        s.line(&format!("@@protocol {VERSION}"));
        for l in lines {
            s.line(l);
        }
        s
    }

    const PREPARE: [&str; 3] = [
        "@@phase Checking the repositories for FreeBSD 15.2",
        "@@plan prepare 15.2",
        "@@ask Download FreeBSD 15.2 and set it up?",
    ];
    const START: [&str; 2] = ["@@plan start 15.2", "@@ask Start FreeBSD 15.2 at the next restart?"];

    #[test]
    fn an_upgrade_checking_says_its_release_and_phase() {
        assert_eq!(
            heading(&upgrade(&PREPARE[..1])),
            words("Checking FreeBSD 15.2", "Checking the repositories for FreeBSD 15.2")
        );
    }

    #[test]
    fn its_first_question() {
        let s = upgrade(&PREPARE);
        assert_eq!(
            (heading(&s), yes(&s), question(&s)),
            (
                words("FreeBSD 15.2 is available", ""),
                "Prepare FreeBSD 15.2".to_owned(),
                Some("Download FreeBSD 15.2 and set it up?")
            )
        );
    }

    #[test]
    fn preparing_says_so_with_its_phase() {
        let mut s = upgrade(&PREPARE);
        s.answered(true);
        s.line("@@phase Upgrading the packages");
        assert_eq!(heading(&s), words("Preparing FreeBSD 15.2", "Upgrading the packages"));
    }

    fn at_the_second_question() -> Session {
        let mut s = upgrade(&PREPARE);
        s.answered(true);
        for l in START {
            s.line(l);
        }
        s
    }

    #[test]
    fn its_second_question() {
        let s = at_the_second_question();
        assert_eq!(
            (heading(&s), yes(&s), question(&s)),
            (
                words("FreeBSD 15.2 is ready", ""),
                "Start at the next restart".to_owned(),
                Some("Start FreeBSD 15.2 at the next restart?")
            )
        );
    }

    #[test]
    fn the_update_s_question_isn_t_shown_above_its_buttons() {
        let s = session(&["@@plan update", "@@ask Update now?"]);
        assert_eq!((yes(&s), question(&s)), ("Update now".to_owned(), None));
    }

    /// The update ended by the lines, its result and exit status.
    fn update_ended(lines: &[&str], result: i32) -> Session {
        let mut s = session(lines);
        s.line(&format!("@@result {result}"));
        s.exited(Some(result), true);
        s
    }

    #[test]
    fn the_offer_is_shown_while_the_update_runs_and_after_it_if_the_move_may_follow() {
        let running = session(&["@@plan update", "@@ask Update now?"]);
        let well = update_ended(&["@@outcome current"], 0);
        let restart = update_ended(&["@@restart Restart to use the new kernel.", "@@outcome updated"], 0);
        let failed = update_ended(&["ERROR: no"], 1);
        assert_eq!([&running, &well, &restart, &failed].map(offer_shown), [true, true, false, false]);
    }

    /// The upgrade after its second answer, the lines, its result and exit.
    fn upgrade_ended(yes: bool, lines: &[&str], result: i32) -> Session {
        let mut s = at_the_second_question();
        s.answered(yes);
        for l in lines {
            s.line(l);
        }
        s.line(&format!("@@result {result}"));
        s.exited(Some(result), true);
        s
    }

    #[test]
    fn prepared_says_when_it_starts_then_the_check_and_the_restart_line() {
        let s = upgrade_ended(
            true,
            &[
                "FreeBSD 15.2-RELEASE is in boot environment upgrade-15.2-x.",
                "@@notes",
                "The first start is checked.",
                "@@restart Restart when you're ready.",
                "@@outcome prepared",
            ],
            0,
        );
        assert_eq!(
            (heading(&s), after(&s)),
            (
                words("FreeBSD 15.2 starts at the next restart", ""),
                vec![
                    After::Plain("The first start is checked.".into()),
                    After::Strong("Restart when you're ready.".into())
                ]
            )
        );
    }

    #[test]
    fn prepared_with_a_log_that_failed_warns_and_stays_prepared() {
        let s = upgrade_ended(true, &["@@outcome prepared", "@@log-failed no space"], 0);
        assert_eq!(
            (heading(&s).0, after(&s).last().cloned()),
            (
                "FreeBSD 15.2 starts at the next restart".to_owned(),
                Some(After::Warning("The upgrade's log couldn't be written: no space".into()))
            )
        );
    }

    #[test]
    fn an_upgrade_s_plan_is_shown_until_it_ends() {
        let ended = [
            upgrade_ended(true, &["@@outcome prepared"], 0),
            upgrade_ended(false, &["@@outcome declined"], 0),
            upgrade_ended(true, &["ERROR: no"], 1),
        ];
        assert_eq!(
            (plan_shown(&at_the_second_question()), ended.iter().map(plan_shown).collect::<Vec<_>>()),
            (true, vec![false, false, false])
        );
    }

    #[test]
    fn an_update_s_plan_is_shown_once_it_has_ended() {
        let mut s = session(&["@@plan update", "@@ask Update now?"]);
        s.answered(true);
        s.line("@@outcome updated");
        s.line("@@result 0");
        s.exited(Some(0), true);
        assert!(plan_shown(&s));
    }

    #[test]
    fn a_no_says_nothing_was_changed() {
        assert_eq!(heading(&upgrade_ended(false, &["@@outcome declined"], 0)), words("Nothing was changed", ""));
    }

    #[test]
    fn a_failed_upgrade_says_why() {
        let s = upgrade_ended(true, &["ERROR: bectl couldn't set boot environment x to start once."], 1);
        assert_eq!(heading(&s), words("The upgrade failed", "Bectl couldn't set boot environment x to start once."));
    }

    #[test]
    fn a_refused_upgrade_says_the_shell_s_why() {
        let mut s = upgrade(&["ERROR: boot environment kernel-1 is set to start once at the next restart."]);
        s.line("@@result 1");
        s.exited(Some(1), true);
        assert_eq!(
            heading(&s),
            words("The upgrade failed", "Boot environment kernel-1 is set to start once at the next restart.")
        );
    }

    #[test]
    fn an_upgrade_of_another_version_says_to_run_hyprbsd_upgrade() {
        let mut s = Session::upgrade(release("15.2"));
        s.line("@@protocol 1");
        assert!(heading(&s).1.ends_with("Run hyprbsd upgrade in a terminal instead."));
    }

    #[test]
    fn closing_while_preparing_is_refused_and_says_why() {
        let mut s = upgrade(&PREPARE);
        s.answered(true);
        assert_eq!(
            (closing(s.state()), refused(&s)),
            (Closing::Refused, "FreeBSD 15.2 is being prepared; the window can close once that ends.".to_owned())
        );
    }

    #[test]
    fn the_removals_name_what_removes_them() {
        assert_eq!(
            [removes(&session(&[]), "a b"), removes(&upgrade(&[]), "a b")],
            ["This update removes a b.", "This upgrade removes a b."]
        );
    }

    #[test]
    fn the_offer_names_the_release() {
        assert_eq!(
            offer(&release("15.2")),
            ("FreeBSD 15.2 is available.".to_owned(), "Move to FreeBSD 15.2".to_owned())
        );
    }
}
