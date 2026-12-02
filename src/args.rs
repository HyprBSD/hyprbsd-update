//! The command line: `--protocol`, or what the window runs.

use crate::protocol::Release;
use std::ffi::OsString;

pub const USAGE: &str = "usage: hyprbsd-update [--protocol | --next release | --upgrade release]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Print the version of the events the window reads.
    Protocol,
    Window(Mode),
}

/// What the window runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// hyprbsd update.
    Update,
    /// hyprbsd update, then the move to the release once the update has
    /// ended well and asks for no restart.
    Next(Release),
    /// hyprbsd upgrade to the release.
    Upgrade(Release),
}

/// The command the arguments after the program's name ask for; none when
/// they don't make one.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Option<Command> {
    let args: Vec<String> = args.into_iter().map(OsString::into_string).collect::<Result<_, _>>().ok()?;
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => Some(Command::Window(Mode::Update)),
        ["--protocol"] => Some(Command::Protocol),
        ["--next", text] => Some(Command::Window(Mode::Next(Release::parse(text)?))),
        ["--upgrade", text] => Some(Command::Window(Mode::Upgrade(Release::parse(text)?))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::release;
    use std::os::unix::ffi::OsStringExt;

    fn parsed(args: &[&str]) -> Option<Command> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_is_the_update() {
        assert_eq!(parsed(&[]), Some(Command::Window(Mode::Update)));
    }

    #[test]
    fn protocol() {
        assert_eq!(parsed(&["--protocol"]), Some(Command::Protocol));
    }

    #[test]
    fn next_with_its_release() {
        assert_eq!(parsed(&["--next", "15.2"]), Some(Command::Window(Mode::Next(release("15.2")))));
    }

    #[test]
    fn upgrade_with_its_release() {
        assert_eq!(parsed(&["--upgrade", "15.2"]), Some(Command::Window(Mode::Upgrade(release("15.2")))));
    }

    #[test]
    fn a_release_that_isn_t_major_minor_is_refused() {
        assert_eq!(
            [&["--next", "15.2-RELEASE"][..], &["--upgrade", "15"], &["--upgrade", "-m"]].map(parsed),
            [None; 3]
        );
    }

    #[test]
    fn a_flag_without_its_release_is_refused() {
        assert_eq!([&["--next"][..], &["--upgrade"]].map(parsed), [None; 2]);
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(
            [&["--protocol", "x"][..], &["--next", "15.2", "--upgrade", "15.2"], &["15.2"], &["--help"]].map(parsed),
            [None; 4]
        );
    }

    #[test]
    fn an_argument_that_isn_t_utf8_is_refused() {
        assert_eq!(parse([OsString::from("--next"), OsString::from_vec(vec![0xff])]), None);
    }
}
