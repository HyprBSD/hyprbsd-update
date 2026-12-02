//! hyprbsd-update's command line.

use std::process::Command;

/// hyprbsd-update run with the arguments and no display: its exit status,
/// standard output and standard error.
fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hyprbsd-update"))
        .args(args)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .expect("hyprbsd-update runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn protocol_prints_the_version_it_reads_and_starts_nothing() {
    assert_eq!(run(&["--protocol"]), (Some(0), "2\n".to_owned(), String::new()));
}

#[test]
fn arguments_it_doesn_t_take_print_the_usage_and_start_nothing() {
    let usage = "usage: hyprbsd-update [--protocol | --next release | --upgrade release]\n";
    let runs = [&["--next"][..], &["--upgrade", "15.2.1"], &["--protocol", "x"]].map(run);
    assert_eq!(runs, [(), (), ()].map(|()| (Some(2), String::new(), usage.to_owned())));
}
