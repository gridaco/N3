//! A picture with two deliberate mistakes must be caught, and only those two.

use std::path::Path;

use n3_compare::{Cycles, Drawing, Goals, How, Look, Request, Verdict, compare};

/// Side of the squares in which the library looks for visible differences.
const SPOT: usize = 24;

#[test]
#[ignore = "draws with Blender, a long time when the pictures are not in the cache yet"]
fn a_brighter_box_and_a_shifted_box_are_caught() {
    let cycles = Cycles::pinned().unwrap();
    let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd/n3/room.usda");
    let view = cycles.open(&Request::new(scene)).unwrap();
    let mut wrong = cycles.draw(&view, How::new(Look::Fair, 2)).unwrap();
    brighten(&mut wrong, "/Room/ShortBox/Mesh", 1.03);
    shift(&mut wrong, "/Room/TallBox/Mesh", 2);
    let tall = number(&wrong, "/Room/TallBox/Mesh");

    let ours = wrong.picture;
    let comparison = compare(&cycles, &view, 2048, Goals::FINISHED, |_| Ok(ours)).unwrap();
    comparison
        .write(&cycles.cache().join("sheets/room-with-two-mistakes"))
        .unwrap();

    let numbers = &comparison.numbers;
    let off = |verdict: Verdict| verdict == Verdict::Off;
    let worst = &numbers.objects[0];
    assert_eq!(worst.path.as_deref(), Some("/Room/ShortBox/Mesh"));
    assert!(
        off(worst.verdict) && (worst.ours.off() - 0.03).abs() < 0.005,
        "{worst:#?}"
    );
    // Where the tall box was, ours now shows a little of the wall, so its place may have
    // another brightness as well. Nothing else may be named.
    for object in numbers.objects[1..].iter().filter(|m| off(m.verdict)) {
        assert_eq!(
            object.path.as_deref(),
            Some("/Room/TallBox/Mesh"),
            "{object:#?}"
        );
    }

    // Every spot that stands out is on the edge of the box that moved.
    let spots: Vec<_> = numbers.spots.iter().filter(|s| off(s.verdict)).collect();
    assert!(!spots.is_empty(), "{:#?}", numbers.spots);
    let width = view.size[0] as usize;
    for spot in spots {
        let [left, top] = spot.spot.corner;
        let inside = (0..SPOT * SPOT).map(|i| (top + i / SPOT) * width + left + i % SPOT);
        let shows_it = inside
            .filter(|&i| comparison.reference.shown[i] == tall)
            .count();
        assert!((1..SPOT * SPOT).contains(&shows_it), "{spot:?}");
    }
}

fn number(drawing: &Drawing, path: &str) -> u32 {
    let at = drawing
        .objects
        .iter()
        .position(|object| object.path == path);
    at.expect("the scene has this object") as u32 + 1
}

fn brighten(drawing: &mut Drawing, path: &str, factor: f32) {
    let number = number(drawing, path);
    change(drawing, |i, shown, old| match shown[i] == number {
        true => old[i].map(|v| v * factor),
        false => old[i],
    });
}

/// Moves what an object shows to the right. What it leaves open gets the colors next to it.
fn shift(drawing: &mut Drawing, path: &str, by: usize) {
    let number = number(drawing, path);
    change(drawing, |i, shown, old| {
        let moved_here = i >= by && shown[i - by] == number;
        let left_open = shown[i] == number && !moved_here;
        old[if moved_here || left_open {
            i.saturating_sub(by)
        } else {
            i
        }]
    });
}

fn change(drawing: &mut Drawing, new: impl Fn(usize, &[u32], &[[f32; 3]]) -> [f32; 3]) {
    let old = drawing.picture.pixels();
    let pixels = (0..old.len())
        .map(|i| new(i, &drawing.shown, old))
        .collect();
    drawing.picture = n3_compare::Picture::new(drawing.picture.size(), pixels).unwrap();
}
