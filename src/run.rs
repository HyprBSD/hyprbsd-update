//! The update's process (libexec/hyprbsd/update -m, as root through pkexec)
//! and the commands around it.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// Noto Sans, from noto-sans, under the build's LOCALBASE (build.rs).
pub const FONTS: &str = concat!(env!("UPDATE_LOCALBASE"), "/share/fonts/noto");

/// What the update's process says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// A line of its output, standard output and standard error together.
    Line(String),
    /// It exited, with its status (none for a signal, or if it couldn't be
    /// waited for).
    Exited(Option<i32>),
}

/// The running update: where its answers go, and what it says.
pub struct Worker {
    answers: Option<ChildStdin>,
    pub messages: Receiver<Message>,
}

impl Worker {
    /// Answers the update's question.
    pub fn answer(&mut self, yes: bool) -> io::Result<()> {
        let answers = self.answers.as_mut().ok_or_else(|| io::Error::other("the update takes no more answers"))?;
        answers.write_all(if yes { b"y\n" } else { b"n\n" })?;
        answers.flush()
    }

    /// Ends the update's standard input: a question it asks then is answered
    /// no.
    pub fn close(&mut self) {
        self.answers = None;
    }
}

/// Starts the command with its standard input a pipe for the answers and its
/// output read, a line at a time, on a thread of its own; `wake` is called
/// after each message.
pub fn start(mut command: Command, wake: impl Fn() + Send + 'static) -> io::Result<Worker> {
    let (reader, writer) = io::pipe()?;
    command.stdin(Stdio::piped()).stdout(writer.try_clone()?).stderr(writer);
    let mut child = command.spawn()?;
    // Drops our copies of the pipe's write end, so reading ends when the
    // update and all it started have closed theirs.
    drop(command);
    let answers = child.stdin.take();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let send = |message| {
            // Fails only once the window has gone.
            let _ = tx.send(message);
            wake();
        };
        let mut reader = BufReader::new(reader);
        let mut buf = Vec::new();
        while matches!(reader.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
            send(Message::Line(String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_owned()));
            buf.clear();
        }
        send(Message::Exited(child.wait().ok().and_then(|status| status.code())));
    });
    Ok(Worker { answers, messages: rx })
}

/// `pkexec <prefix>/libexec/hyprbsd/update -m`.
pub fn update_command(prefix: &Path) -> Command {
    let mut command = Command::new("pkexec");
    command.arg(prefix.join("libexec/hyprbsd/update")).arg("-m");
    command
}

/// "FreeBSD <freebsd-version -u> (<uname -p>)".
pub fn release() -> Option<String> {
    let said = |program: &str, arg: &str| {
        let out = Command::new(program).arg(arg).stderr(Stdio::null()).output().ok().filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    Some(format!("FreeBSD {} ({})", said("freebsd-version", "-u")?, said("uname", "-p")?))
}

/// Has the bar's update icon check again (updates refresh), waited for on a
/// thread of its own.
pub fn refresh_bar(prefix: &Path) {
    let started = Command::new(prefix.join("libexec/hyprbsd/updates")).arg("refresh").stdin(Stdio::null()).spawn();
    match started {
        Ok(mut child) => {
            thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("hyprbsd-update: couldn't have the bar check again: {e}"),
    }
}

/// HyprBSD's prefix: HYPRBSD_PREFIX, else the one this program is in
/// (`<prefix>/bin/hyprbsd-update`), else /usr/local.
pub fn prefix() -> PathBuf {
    std::env::var_os("HYPRBSD_PREFIX")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok().and_then(|exe| prefix_of(&exe)))
        .unwrap_or_else(|| PathBuf::from("/usr/local"))
}

fn prefix_of(exe: &Path) -> Option<PathBuf> {
    exe.parent()?.parent().map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(5);

    fn sh(script: &str) -> Worker {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        start(command, || {}).expect("sh starts")
    }

    /// Every message until the exit.
    fn rest(worker: &Worker) -> Vec<Message> {
        let mut all = Vec::new();
        while let Ok(m) = worker.messages.recv_timeout(WAIT) {
            let exited = matches!(m, Message::Exited(_));
            all.push(m);
            if exited {
                break;
            }
        }
        all
    }

    fn line(s: &str) -> Message {
        Message::Line(s.to_owned())
    }

    #[test]
    fn a_line_arrives_while_the_update_is_still_running() {
        let dir = std::env::temp_dir().join(format!("hyprbsd-update-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let go = dir.join("go");
        let worker = sh(&format!(
            "echo '@@plan update'; i=0; while [ ! -e '{}' ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i + 1)); done; echo after",
            go.display()
        ));
        let first = worker.messages.recv_timeout(WAIT);
        std::fs::write(&go, "").unwrap();
        let after = rest(&worker);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((first.ok(), after), (Some(line("@@plan update")), vec![line("after"), Message::Exited(Some(0))]));
    }

    #[test]
    fn a_yes_reaches_the_update() {
        let mut worker = sh("echo '@@ask Update now?'; read a; echo \"got $a\"");
        assert_eq!(worker.messages.recv_timeout(WAIT).ok(), Some(line("@@ask Update now?")));
        worker.answer(true).unwrap();
        assert_eq!(rest(&worker), [line("got y"), Message::Exited(Some(0))]);
    }

    #[test]
    fn a_no_reaches_the_update() {
        let mut worker = sh("read a; echo \"got $a\"");
        worker.answer(false).unwrap();
        assert_eq!(rest(&worker), [line("got n"), Message::Exited(Some(0))]);
    }

    #[test]
    fn closing_the_answers_is_the_end_of_its_input() {
        let mut worker = sh("read a || echo eof");
        worker.close();
        assert_eq!(rest(&worker), [line("eof"), Message::Exited(Some(0))]);
    }

    #[test]
    fn an_answer_after_closing_fails() {
        let mut worker = sh("true");
        worker.close();
        assert!(worker.answer(true).is_err());
    }

    #[test]
    fn its_errors_are_lines_too() {
        assert_eq!(rest(&sh("echo oops >&2")), [line("oops"), Message::Exited(Some(0))]);
    }

    #[test]
    fn its_exit_status_comes_last() {
        assert_eq!(rest(&sh("echo a; exit 3")), [line("a"), Message::Exited(Some(3))]);
    }

    #[test]
    fn reads_past_a_line_that_isn_t_utf8() {
        assert_eq!(rest(&sh("printf 'caf\\351\\n'")), [line("caf\u{fffd}"), Message::Exited(Some(0))]);
    }

    #[test]
    fn runs_the_update_through_pkexec_for_the_window() {
        let command = update_command(Path::new("/p"));
        let words: Vec<String> = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|w| w.to_string_lossy().into_owned())
            .collect();
        assert_eq!(words, ["pkexec", "/p/libexec/hyprbsd/update", "-m"]);
    }

    #[test]
    fn noto_is_under_the_build_s_localbase() {
        let localbase = option_env!("HYPRBSD_UPDATE_LOCALBASE").unwrap_or("/usr/local");
        assert_eq!(FONTS, format!("{localbase}/share/fonts/noto"));
    }

    #[test]
    fn the_prefix_is_above_bin() {
        assert_eq!(prefix_of(Path::new("/opt/h/bin/hyprbsd-update")), Some(PathBuf::from("/opt/h")));
    }
}
