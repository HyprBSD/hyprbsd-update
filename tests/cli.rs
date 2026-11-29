//! hyprbsd-update's command line.

use std::process::Command;

#[test]
fn protocol_prints_the_version_it_reads_and_starts_nothing() {
    let out = Command::new(env!("CARGO_BIN_EXE_hyprbsd-update"))
        .arg("--protocol")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .expect("hyprbsd-update runs");
    assert_eq!(
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned()
        ),
        (Some(0), "1\n".to_owned(), String::new())
    );
}
