//! How the program ends, for scripts that only look at that.

use std::path::Path;
use std::process::Command;

/// Runs the program from the folder of the fixtures.
fn ends_with(arguments: &[&str]) -> Option<i32> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_n3-compare"));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd");
    let output = command.current_dir(fixtures).args(arguments).output();
    output.unwrap().status.code()
}

#[test]
fn trouble_is_not_the_same_as_a_difference() {
    assert_eq!(ends_with(&["--help"]), Some(0));
    assert_eq!(ends_with(&["--there-is-no-such-thing"]), Some(2));
    assert_eq!(ends_with(&["sheet", "there-is-no-such-file.usda"]), Some(2));
}

#[test]
#[ignore = "draws with Blender, a few seconds"]
fn a_picture_that_is_not_right_ends_with_one() {
    let folder = std::env::temp_dir().join(format!("n3-compare-ends-{}", std::process::id()));
    // Every pixel of this scene must be 0.5.
    for (value, code) in [("0.5", 0), ("0.6", 1)] {
        let mut arguments = vec!["known", "n3/white-ball.usda", "--value", value];
        arguments.extend(["--size", "96x54", "--samples", "16"]);
        arguments.extend(["--out", folder.to_str().unwrap()]);
        assert_eq!(ends_with(&arguments), Some(code), "{value}");
        assert!(folder.join("sheet.png").exists());
    }
    std::fs::remove_dir_all(folder).unwrap();
}
