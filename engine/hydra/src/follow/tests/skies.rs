//! Skies that shine with a picture.

use glam::{Vec3, vec3};
use n3_render::wgpu::TextureFormat;

use super::live::{Live, Work};
use super::{follow_text, only, picture, say};
use crate::target::Light;

fn shows(name: &str) -> String {
    format!("asset inputs:texture:file = @{}@", picture(name))
}

/// A sky that shows a picture, and a thing that shows the same one.
fn sky() -> Live {
    let text = r#"
def DomeLight "Sky"
{
    color3f inputs:color = (1, 0.5, 0.25)
    float inputs:intensity = 4
    SKY
    float xformOp:rotateY = 90
    uniform token[] xformOpOrder = ["xformOp:rotateY"]
}
def Mesh "Photo" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    uniform token subdivisionScheme = "none"
    int[] faceVertexCounts = [3]
    int[] faceVertexIndices = [0, 1, 2]
    point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
    rel material:binding = </Paper>
}
def Material "Paper"
{
    token outputs:surface.connect = </Paper/Surface.outputs:surface>
    def Shader "Surface"
    {
        uniform token info:id = "UsdPreviewSurface"
        color3f inputs:diffuseColor.connect = </Paper/Picture.outputs:rgb>
        token outputs:surface
    }
    def Shader "Picture"
    {
        uniform token info:id = "UsdUVTexture"
        asset inputs:file = @FILE@
        float3 outputs:rgb
    }
}
"#;
    let text = text.replace("SKY", &shows("tiles.png"));
    follow_text("sky", &text.replace("FILE", &picture("tiles.png")))
}

/// All skies with a picture: its format, how it is turned, and what it is multiplied by.
fn skies(live: &Live) -> Vec<(TextureFormat, glam::Mat3, Vec3)> {
    let plain = &live.target.plain;
    let lights = plain.lights.iter().flatten();
    let skies = lights.filter_map(|light| match light {
        Light::Lamp(_) => None,
        Light::Sky {
            picture,
            to_world,
            radiance,
            ..
        } => {
            let picture = plain.pictures[*picture].as_ref().unwrap();
            Some((picture.format, *to_world, *radiance))
        }
    });
    skies.collect()
}

fn pictures(live: &Live) -> usize {
    live.target.plain.pictures.iter().flatten().count()
}

#[test]
fn a_sky_shines_with_its_picture() {
    let live = sky();
    let scene = live.scene();
    assert_eq!(scene.missing, []);
    let [dome] = &scene.dome_lights[..] else {
        panic!("{:?}", scene.dome_lights);
    };
    assert!(dome.has_picture());
    let found = skies(&live);
    let &[(format, to_world, radiance)] = &found[..] else {
        panic!("{found:?}");
    };
    // It is made for screens.
    assert_eq!(format, TextureFormat::Rgba8UnormSrgb);
    assert_eq!(radiance, vec3(4.0, 2.0, 1.0));
    // The middle of the picture is seen along Z, and a quarter turn brings that to X.
    let ahead = to_world * Vec3::Z;
    assert!(ahead.abs_diff_eq(Vec3::X, 1e-6), "{ahead}");
    assert_eq!(pictures(&live), 1, "both have the same");
}

#[test]
fn changes_of_a_sky_are_small() {
    let mut live = sky();
    let one_light = only(|_, sent| sent.lights = 1);
    say(&mut live, "/Sky", "float inputs:intensity = 2");
    // Hydra describes lights again when something about them changes.
    let described = |work: Work| Work {
        described: 0,
        ..work
    };
    assert_eq!(described(live.update()), one_light);
    say(&mut live, "/Sky", "float xformOp:rotateY = 45");
    assert_eq!(described(live.update()), one_light);
    // People hide and show things again and again.
    for hidden in ["token visibility = \"invisible\"", ""] {
        say(&mut live, "/Sky", hidden);
        assert_eq!(described(live.update()), one_light, "{hidden}");
    }

    say(&mut live, "/Sky", &shows("fmt_8bit.png"));
    let another = only(|_, sent| (sent.lights, sent.pictures) = (1, 1));
    assert_eq!(described(live.update()), another);
    assert_eq!(pictures(&live), 2, "the photo still has the old one");
    say(&mut live, "/Sky", "asset inputs:texture:file = @@");
    let one_color = only(|_, sent| (sent.lights, sent.pictures, sent.skies) = (1, 1, 1));
    assert_eq!(described(live.update()), one_color);
    assert_eq!((skies(&live).len(), pictures(&live)), (0, 1));
    let dome = &live.scene().dome_lights[0];
    assert!(!dome.has_picture());
    assert_eq!(dome.radiance, vec3(4.0, 2.0, 1.0));
}

/// Nobody looks at it then, but what happens to it counts later.
#[test]
fn a_hidden_sky_changes_and_goes() {
    let mut live = sky();
    let usual = skies(&live);
    let hidden = "token visibility = \"invisible\"\n";
    let another = shows("fmt_16bit.png") + "\nfloat inputs:intensity = 2\n";
    say(&mut live, "/Sky", hidden);
    live.update();
    say(&mut live, "/Sky", &(hidden.to_owned() + &another));
    live.update();
    assert_eq!(skies(&live), []);
    say(&mut live, "/Sky", &another);
    live.update();
    let [(format, to_world, radiance)] = skies(&live)[..] else {
        panic!("{:?}", skies(&live));
    };
    assert_ne!(format, usual[0].0, "it shows the new picture");
    assert_eq!((to_world, radiance), (usual[0].1, vec3(2.0, 1.0, 0.5)));
    assert_eq!(pictures(&live), 2);

    say(&mut live, "/Sky", &(hidden.to_owned() + &another));
    live.update();
    live.stage
        .overlay("over \"Sky\" (\nactive = false\n)\n{\n}\n");
    live.update();
    assert_eq!(pictures(&live), 1, "only the photo has one now");
    live.stage.overlay("");
    live.update();
    assert_eq!(skies(&live), usual);
}

#[test]
fn a_picture_that_cannot_be_shown_leaves_the_sky_dark() {
    let mut live = sky();
    let format = |word: &str| format!("token inputs:texture:format = \"{word}\"");
    for (what, why) in [
        (shows("nowhere.png"), "nowhere.png was not found."),
        (
            shows("../../textures.usda"),
            "textures.usda cannot be read:",
        ),
        // UsdLux has this one.
        (
            format("mirroredBall"),
            "Its picture is laid out as `mirroredBall`, which cannot be shown yet.",
        ),
        (
            format("doughnut"),
            "Its picture is laid out as `doughnut`, which is not known.",
        ),
    ] {
        say(&mut live, "/Sky", &what);
        live.update();
        let scene = live.scene();
        assert_eq!((scene.dome_lights.len(), skies(&live).len()), (0, 0));
        let [missing] = &scene.missing[..] else {
            panic!("{:?}", scene.missing);
        };
        assert_eq!(missing.path, "/Sky");
        assert!(missing.what.contains(why), "{missing:?}");
        assert!(missing.what.ends_with("It gives no light."), "{missing:?}");
    }
    say(&mut live, "/Sky", &format("latlong"));
    live.update();
    assert_eq!((live.scene().missing.len(), skies(&live).len()), (0, 1));
}

/// Trying again for each change, or for each thing that shows it, takes as long as the first
/// time.
#[test]
fn a_damaged_picture_is_remembered() {
    let mut live = sky();
    let name = format!("n3-hydra-{}-damaged.png", std::process::id());
    let path = std::env::temp_dir().join(name);
    let show = |live: &mut Live, number: &str| {
        let file = path.display();
        live.stage.overlay(&format!(
            "over \"Sky\"\n{{\nasset inputs:texture:file = @{file}@\nfloat inputs:intensity = {number}\n}}\n\
             over \"Paper\"\n{{\nover \"Picture\"\n{{\nasset inputs:file = @{file}@\nfloat4 inputs:fallback = ({number}, 0, 0, 1)\n}}\n}}\n"
        ));
        let work = live.follow().unwrap();
        assert_eq!(work.materials_read, 1);
        let missing = live.scene().missing;
        missing
            .into_iter()
            .filter(|missing| missing.what.contains("damaged.png"))
            .count()
    };
    std::fs::write(&path, "no picture").unwrap();
    assert_eq!(show(&mut live, "0.25"), 2);
    // It is one now, but nobody looks.
    std::fs::copy(picture("tiles.png"), &path).unwrap();
    assert_eq!(show(&mut live, "0.5"), 2);
    live.stage.overlay("");
    live.follow().unwrap();
    assert_eq!(show(&mut live, "0.5"), 0, "nothing used it in between");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_sky_knows_what_its_picture_means() {
    let mut live = sky();
    let mut format = |space: &str| {
        let what = format!("{} (\ncolorSpace = \"{space}\"\n)", shows("tiles.png"));
        say(&mut live, "/Sky", &what);
        live.update();
        assert_eq!(live.scene().missing, []);
        skies(&live)[0].0
    };
    assert_eq!(format("raw"), TextureFormat::Rgba8Unorm);
    assert_eq!(format("srgb_rec709_scene"), TextureFormat::Rgba8UnormSrgb);
    assert_eq!(format("lin_rec2020_scene"), TextureFormat::Rgba16Float);
}

/// Instancers can copy skies too, each turned in its own way.
#[test]
fn a_sky_that_is_stretched_is_only_turned() {
    let mut live = sky();
    let stretch = "float3 xformOp:scale = (1, 2, 1)\nuniform token[] xformOpOrder = [\"xformOp:rotateY\", \"xformOp:scale\"]";
    say(&mut live, "/Sky", stretch);
    live.update();
    let missing = live.scene().missing;
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(
        missing[0].what,
        "It is stretched or skewed. Its picture is only turned."
    );
    let ahead = skies(&live)[0].1 * Vec3::Z;
    assert!(ahead.abs_diff_eq(Vec3::X, 1e-6), "{ahead}");
}

#[test]
fn without_a_sky_there_is_nothing_behind_things() {
    let dome = |name: &str, what: &str| format!("def DomeLight \"{name}\"\n{{\n{what}\n}}\n");
    let dark = "float inputs:intensity = 0";
    let mut live = follow_text("nothing", &dome("Dark", dark));
    // A black sky is a sky.
    assert_eq!(live.target.backdrop, Some(Vec3::ZERO));
    say(&mut live, "/Dark", "token visibility = \"invisible\"");
    live.update();
    assert_eq!(live.target.backdrop, None);
    say(&mut live, "/Dark", "float inputs:intensity = 2");
    live.update();
    assert_eq!(live.target.backdrop, Some(Vec3::splat(2.0)));
}
