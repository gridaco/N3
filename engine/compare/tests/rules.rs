//! Runs the tests of the Python side, so that one command covers both.

use std::path::Path;
use std::process::Command;

#[test]
fn the_written_rules_hold() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("cycles/tests");
    let mut command = Command::new("python3");
    command
        .args(["-B", "-m", "unittest", "discover", "-s"])
        .arg(tests);
    let output = command.output().expect("python3 is there");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(!said.contains("Ran 0 tests"), "{said}");
}
