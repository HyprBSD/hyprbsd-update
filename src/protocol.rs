//! The lines `hyprbsd update -m` and `hyprbsd upgrade -m` print, as events:
//! those starting `@@` of the forms the scripts and their helpers write
//! (update-events.sh, update-steps.sh, common.sh's update_event, log_phase
//! and ask, common-pkg.sh's pkg_progress and say_removals), and every other
//! line as text.

use std::fmt;

/// The version of these events the window reads; the run's first event says
/// its own (`@@protocol 2`).
pub const VERSION: u32 = 2;

/// A FreeBSD release as major.minor, such as 15.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Release {
    major: u32,
    minor: u32,
}

impl Release {
    /// The release, if the text is major.minor in digits.
    pub fn parse(text: &str) -> Option<Release> {
        let (major, minor) = text.split_once('.')?;
        let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse().ok()).flatten();
        Some(Release { major: number(major)?, minor: number(minor)? })
    }
}

impl fmt::Display for Release {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// The release the text names, for the tests.
#[cfg(test)]
pub fn release(text: &str) -> Release {
    Release::parse(text).expect("a release")
}

/// One line of the run's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The version of the events that follow; none when the header's isn't a number.
    Protocol(Option<u32>),
    /// What the run is doing now.
    Phase(String),
    /// A plan starts: pkg's own update, the update, or one of the upgrade's
    /// two questions.
    Plan(PlanKind),
    /// A package the plan changes.
    Change(Change),
    /// A kernel package the update installs or removes in a new boot
    /// environment.
    Kernel(KernelChange),
    /// The packages the run removes.
    Removes(String),
    /// A question, answered with a line on the run's standard input.
    Ask(String),
    /// The boot environment that holds the system as it was before.
    Be(String),
    /// pkg's own update is installed.
    PkgUpdated,
    /// The run's closing lines start; they end at its outcome.
    Notes,
    /// A pkg run starts: its steps count from 1 again.
    Run,
    /// One of pkg's numbered steps.
    Step(Step),
    /// The boot environment that holds the new kernel.
    KernelBe(String),
    /// A restart the run asks for.
    Restart(String),
    /// How a run that ended well ended.
    Outcome(Outcome),
    /// The run's exit status.
    Result(i32),
    /// Why its log couldn't be written.
    LogFailed(String),
    /// Any other line.
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanKind {
    Pkg,
    Update,
    /// Whether to download the release and prepare it.
    Prepare(Release),
    /// Whether to start the prepared release at the next restart.
    Start(Release),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Install,
    Upgrade,
    Downgrade,
    Reinstall,
    Remove,
}

/// A package's change: its versions before and after, where they apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: Kind,
    pub name: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelAction {
    Install,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelChange {
    pub action: KernelAction,
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Fetch,
    Install,
    Remove,
}

/// pkg's step `n` of `total`, on the package `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub stage: Stage,
    pub n: u32,
    pub total: u32,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The update was installed.
    Updated,
    /// A question was answered no.
    Declined,
    /// Everything is up to date.
    Current,
    /// Nothing to update but what's held back or kept.
    Held,
    /// The new release is set to start at the next restart.
    Prepared,
}

/// The event a line stands for; text when it isn't one of the forms.
pub fn parse(line: &str) -> Event {
    event(line).unwrap_or_else(|| Event::Text(line.to_owned()))
}

fn event(line: &str) -> Option<Event> {
    let rest = line.strip_prefix("@@")?;
    if let Some(fields) = rest.strip_prefix("change\t") {
        return change(fields).map(Event::Change);
    }
    if let Some(fields) = rest.strip_prefix("kernel\t") {
        return kernel(fields).map(Event::Kernel);
    }
    let (word, text) = rest.split_once(' ').unwrap_or((rest, ""));
    let said = || Some(text.to_owned()).filter(|t| !t.trim().is_empty());
    Some(match word {
        "protocol" => Event::Protocol(text.parse().ok()),
        "phase" => Event::Phase(said()?),
        "plan" => Event::Plan(match text.split_once(' ') {
            None if text == "pkg" => PlanKind::Pkg,
            None if text == "update" => PlanKind::Update,
            Some(("prepare", release)) => PlanKind::Prepare(Release::parse(release)?),
            Some(("start", release)) => PlanKind::Start(Release::parse(release)?),
            _ => return None,
        }),
        "removes" => Event::Removes(said()?),
        "ask" => Event::Ask(said()?),
        "be" => Event::Be(said()?),
        "pkg-updated" if text.is_empty() => Event::PkgUpdated,
        "notes" if text.is_empty() => Event::Notes,
        "run" if text.is_empty() => Event::Run,
        "step" => Event::Step(step(text)?),
        "kernel-be" => Event::KernelBe(said()?),
        "restart" => Event::Restart(said()?),
        "outcome" => Event::Outcome(match text {
            "updated" => Outcome::Updated,
            "declined" => Outcome::Declined,
            "current" => Outcome::Current,
            "held" => Outcome::Held,
            "prepared" => Outcome::Prepared,
            _ => return None,
        }),
        "result" => Event::Result(text.parse().ok()?),
        "log-failed" => Event::LogFailed(said()?),
        _ => return None,
    })
}

/// A field's value, or none for `-`.
fn field(value: &str) -> Option<String> {
    (value != "-").then(|| value.to_owned())
}

/// `kind<TAB>name<TAB>old<TAB>new<TAB>repository`; the repository isn't kept.
fn change(fields: &str) -> Option<Change> {
    let [kind, name, old, new, _repo] = fields.split('\t').collect::<Vec<_>>()[..] else { return None };
    let kind = match kind {
        "install" => Kind::Install,
        "upgrade" => Kind::Upgrade,
        "downgrade" => Kind::Downgrade,
        "reinstall" => Kind::Reinstall,
        "remove" => Kind::Remove,
        _ => return None,
    };
    let name = field(name).filter(|n| !n.is_empty())?;
    Some(Change { kind, name, old: field(old), new: field(new) })
}

/// `install|remove<TAB>name<TAB>version`.
fn kernel(fields: &str) -> Option<KernelChange> {
    let [action, name, version] = fields.split('\t').collect::<Vec<_>>()[..] else { return None };
    let action = match action {
        "install" => KernelAction::Install,
        "remove" => KernelAction::Remove,
        _ => return None,
    };
    (!name.is_empty() && !version.is_empty()).then(|| KernelChange {
        action,
        name: name.to_owned(),
        version: version.to_owned(),
    })
}

/// `fetch|install|remove n total name`, n from 1 to total.
fn step(text: &str) -> Option<Step> {
    let [stage, n, total, name] = text.split(' ').collect::<Vec<_>>()[..] else { return None };
    let stage = match stage {
        "fetch" => Stage::Fetch,
        "install" => Stage::Install,
        "remove" => Stage::Remove,
        _ => return None,
    };
    let (n, total): (u32, u32) = (n.parse().ok()?, total.parse().ok()?);
    (n >= 1 && n <= total && !name.is_empty()).then(|| Step { stage, n, total, name: name.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(line: &str) -> Event {
        Event::Text(line.to_owned())
    }

    #[test]
    fn reads_the_protocol_s_version() {
        assert_eq!(parse("@@protocol 2"), Event::Protocol(Some(2)));
    }

    #[test]
    fn a_protocol_that_isn_t_a_number_has_no_version() {
        assert_eq!(parse("@@protocol 2.0"), Event::Protocol(None));
    }

    #[test]
    fn a_bare_protocol_has_no_version() {
        assert_eq!(parse("@@protocol"), Event::Protocol(None));
    }

    #[test]
    fn reads_a_plan_for_pkg() {
        assert_eq!(parse("@@plan pkg"), Event::Plan(PlanKind::Pkg));
    }

    #[test]
    fn reads_a_plan_for_the_update() {
        assert_eq!(parse("@@plan update"), Event::Plan(PlanKind::Update));
    }

    #[test]
    fn reads_the_upgrade_s_first_question() {
        assert_eq!(parse("@@plan prepare 15.2"), Event::Plan(PlanKind::Prepare(release("15.2"))));
    }

    #[test]
    fn reads_the_upgrade_s_second_question() {
        assert_eq!(parse("@@plan start 15.2"), Event::Plan(PlanKind::Start(release("15.2"))));
    }

    #[test]
    fn an_upgrade_s_plan_without_a_release_is_text() {
        assert_eq!(parse("@@plan prepare"), text("@@plan prepare"));
    }

    #[test]
    fn an_upgrade_s_plan_for_a_release_that_isn_t_major_minor_is_text() {
        let lines = ["@@plan start 15", "@@plan start 15.2.1", "@@plan prepare 15.2-RELEASE", "@@plan prepare .2"];
        assert_eq!(lines.map(parse), lines.map(text));
    }

    #[test]
    fn a_plan_of_another_kind_is_text() {
        assert_eq!(parse("@@plan pkg 15.2"), text("@@plan pkg 15.2"));
    }

    #[test]
    fn a_release_is_major_minor_in_digits() {
        let found = ["15.2", "15.10", "15", "15.", ".2", "15.2a", "+15.2", "15.+2", "15.2 ", "15.99999999999"]
            .map(|t| Release::parse(t).is_some());
        assert_eq!(found, [true, true, false, false, false, false, false, false, false, false]);
    }

    #[test]
    fn a_release_says_itself() {
        assert_eq!(release("15.2").to_string(), "15.2");
    }

    #[test]
    fn reads_a_phase() {
        assert_eq!(
            parse("@@phase Checking the package repositories"),
            Event::Phase("Checking the package repositories".into())
        );
    }

    #[test]
    fn a_phase_without_its_text_is_text() {
        assert_eq!(parse("@@phase "), text("@@phase "));
    }

    #[test]
    fn reads_an_upgrade() {
        let change = Change {
            kind: Kind::Upgrade,
            name: "hyprland".into(),
            old: Some("0.56.2_4".into()),
            new: Some("0.57.1_1".into()),
        };
        assert_eq!(parse("@@change\tupgrade\thyprland\t0.56.2_4\t0.57.1_1\tHyprBSD"), Event::Change(change));
    }

    #[test]
    fn reads_a_new_package_without_an_old_version() {
        let change = Change { kind: Kind::Install, name: "newlib".into(), old: None, new: Some("2.0".into()) };
        assert_eq!(parse("@@change\tinstall\tnewlib\t-\t2.0\t-"), Event::Change(change));
    }

    #[test]
    fn reads_a_removal_without_a_new_version() {
        let change = Change { kind: Kind::Remove, name: "gone".into(), old: Some("1".into()), new: None };
        assert_eq!(parse("@@change\tremove\tgone\t1\t-\t-"), Event::Change(change));
    }

    #[test]
    fn reads_each_kind_of_change() {
        let kinds: Vec<Option<Kind>> = ["install", "upgrade", "downgrade", "reinstall", "remove"]
            .iter()
            .map(|k| match parse(&format!("@@change\t{k}\tx\t1\t1\t-")) {
                Event::Change(c) => Some(c.kind),
                _ => None,
            })
            .collect();
        assert_eq!(
            kinds,
            [
                Some(Kind::Install),
                Some(Kind::Upgrade),
                Some(Kind::Downgrade),
                Some(Kind::Reinstall),
                Some(Kind::Remove)
            ]
        );
    }

    #[test]
    fn a_change_missing_a_field_is_text() {
        assert_eq!(parse("@@change\tupgrade\tx\t1\t2"), text("@@change\tupgrade\tx\t1\t2"));
    }

    #[test]
    fn a_change_of_an_unknown_kind_is_text() {
        assert_eq!(parse("@@change\tswap\tx\t1\t2\t-"), text("@@change\tswap\tx\t1\t2\t-"));
    }

    #[test]
    fn a_change_without_a_name_is_text() {
        assert_eq!(parse("@@change\tupgrade\t-\t1\t2\t-"), text("@@change\tupgrade\t-\t1\t2\t-"));
    }

    #[test]
    fn reads_a_kernel_removal() {
        let change = KernelChange {
            action: KernelAction::Remove,
            name: "FreeBSD-kernel-generic".into(),
            version: "15.1p7".into(),
        };
        assert_eq!(parse("@@kernel\tremove\tFreeBSD-kernel-generic\t15.1p7"), Event::Kernel(change));
    }

    #[test]
    fn a_kernel_line_of_another_action_is_text() {
        assert_eq!(parse("@@kernel\tupgrade\tk\t1"), text("@@kernel\tupgrade\tk\t1"));
    }

    #[test]
    fn reads_a_question() {
        assert_eq!(parse("@@ask Update now?"), Event::Ask("Update now?".into()));
    }

    #[test]
    fn reads_the_removals() {
        assert_eq!(parse("@@removes a b"), Event::Removes("a b".into()));
    }

    #[test]
    fn reads_the_boot_environment() {
        assert_eq!(parse("@@be update-20261129-101500"), Event::Be("update-20261129-101500".into()));
    }

    #[test]
    fn reads_pkg_updated() {
        assert_eq!(parse("@@pkg-updated"), Event::PkgUpdated);
    }

    #[test]
    fn reads_the_start_of_the_notes() {
        assert_eq!(parse("@@notes"), Event::Notes);
    }

    #[test]
    fn reads_a_run() {
        assert_eq!(parse("@@run"), Event::Run);
    }

    #[test]
    fn reads_a_step() {
        let step = Step { stage: Stage::Install, n: 3, total: 28, name: "nvidia-driver".into() };
        assert_eq!(parse("@@step install 3 28 nvidia-driver"), Event::Step(step));
    }

    #[test]
    fn reads_each_stage() {
        let stages: Vec<Option<Stage>> = ["fetch", "install", "remove"]
            .iter()
            .map(|s| match parse(&format!("@@step {s} 1 2 x")) {
                Event::Step(step) => Some(step.stage),
                _ => None,
            })
            .collect();
        assert_eq!(stages, [Some(Stage::Fetch), Some(Stage::Install), Some(Stage::Remove)]);
    }

    #[test]
    fn a_step_past_its_total_is_text() {
        assert_eq!(parse("@@step install 3 2 x"), text("@@step install 3 2 x"));
    }

    #[test]
    fn a_step_numbered_0_is_text() {
        assert_eq!(parse("@@step install 0 2 x"), text("@@step install 0 2 x"));
    }

    #[test]
    fn a_step_with_extra_words_is_text() {
        assert_eq!(parse("@@step install 1 2 x y"), text("@@step install 1 2 x y"));
    }

    #[test]
    fn reads_the_kernel_s_boot_environment() {
        assert_eq!(parse("@@kernel-be kernel-20261129-1015"), Event::KernelBe("kernel-20261129-1015".into()));
    }

    #[test]
    fn reads_a_restart() {
        assert_eq!(
            parse("@@restart Restart to use the new kernel modules."),
            Event::Restart("Restart to use the new kernel modules.".into())
        );
    }

    #[test]
    fn reads_each_outcome() {
        let outcomes: Vec<Event> = ["updated", "declined", "current", "held", "prepared"]
            .iter()
            .map(|o| parse(&format!("@@outcome {o}")))
            .collect();
        assert_eq!(
            outcomes,
            [
                Event::Outcome(Outcome::Updated),
                Event::Outcome(Outcome::Declined),
                Event::Outcome(Outcome::Current),
                Event::Outcome(Outcome::Held),
                Event::Outcome(Outcome::Prepared)
            ]
        );
    }

    #[test]
    fn an_unknown_outcome_is_text() {
        assert_eq!(parse("@@outcome maybe"), text("@@outcome maybe"));
    }

    #[test]
    fn reads_the_result() {
        assert_eq!(parse("@@result 1"), Event::Result(1));
    }

    #[test]
    fn a_result_that_isn_t_a_number_is_text() {
        assert_eq!(parse("@@result one"), text("@@result one"));
    }

    #[test]
    fn reads_a_log_failure() {
        assert_eq!(
            parse("@@log-failed tee: /var/log/x: No space"),
            Event::LogFailed("tee: /var/log/x: No space".into())
        );
    }

    #[test]
    fn an_unknown_event_is_text() {
        assert_eq!(parse("@@later thing"), text("@@later thing"));
    }

    #[test]
    fn an_event_without_its_text_is_text() {
        assert_eq!(parse("@@ask "), text("@@ask "));
    }

    #[test]
    fn pkg_s_own_lines_are_text() {
        assert_eq!(parse("[ 1/28] Upgrading foo from 1 to 2..."), text("[ 1/28] Upgrading foo from 1 to 2..."));
    }
}
