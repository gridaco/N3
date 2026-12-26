//! Things that are not for everybody.

use super::live::{Live, Work};
use super::{follow_text, say};
use crate::follow::Purposes;

const SHELF: &str = r#"
def Xform "Shelf"
{
    def Cube "Always" {}
    def Cube "Finished" { uniform token purpose = "render" }
    def Cube "StandIn" { uniform token purpose = "proxy" }
    def Cube "Handle" { uniform token purpose = "guide" }
    def SphereLight "Lamp" { uniform token purpose = "guide" }
}
"#;

fn shown(live: &Live) -> Vec<String> {
    let scene = live.scene();
    let objects = (0..scene.objects.len()).map(|index| scene.object_path(index));
    let lights = scene.lights.iter().map(|light| light.path.clone());
    let paths = objects.chain(lights);
    let mut names: Vec<_> = paths
        .map(|path| path.rsplit('/').next().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn whoever_follows_a_scene_decides_which_purposes_count() {
    // A line for every property.
    let text = SHELF
        .replace("{ uniform", "\n{\nuniform")
        .replace("\" }", "\"\n}");
    let mut live = follow_text("purposes", &text);
    assert_eq!(shown(&live), ["Always", "Finished"]);
    let work = Purposes {
        render: false,
        proxy: true,
        guide: false,
    };
    live.following.show(work);
    live.follow().unwrap();
    assert_eq!(shown(&live), ["Always", "StandIn"]);
    live.following.show(work);
    assert_eq!(live.follow().unwrap(), Work::default(), "nothing is new");

    let everything = Purposes {
        render: true,
        proxy: true,
        guide: true,
    };
    live.following.show(everything);
    live.follow().unwrap();
    let all = ["Always", "Finished", "Handle", "Lamp", "StandIn"];
    assert_eq!(shown(&live), all);

    // It still counts when something changes, also when that is read from the beginning.
    say(
        &mut live,
        "/Shelf/Always",
        "uniform token purpose = \"guide\"",
    );
    live.follow().unwrap();
    assert_eq!(shown(&live), all);
    live.following.show(Purposes::default());
    live.follow().unwrap();
    assert_eq!(shown(&live), ["Finished"]);
}
