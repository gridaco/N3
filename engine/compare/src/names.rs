//! Names for people. `/Table/ChessSet/White/Pawns[5]/Geom_Top/Render` is "White, pawns 5, geom top".

use std::collections::HashMap;

/// Last parts of a path that only say that something is a shape.
const EMPTY_WORDS: [&str; 7] = [
    "mesh", "submesh", "geom", "geometry", "geo", "render", "shape",
];

/// A short name for each path: its last three parts that say something. Where two would get
/// the same name, they use as many more parts as it takes to tell them apart.
pub fn short(paths: &[&str]) -> Vec<String> {
    let parts: Vec<Vec<&str>> = paths
        .iter()
        .map(|path| path.trim_start_matches('/').split('/').collect())
        .collect();
    let shared = shared_start(&parts);
    let own: Vec<&[&str]> = parts.iter().map(|parts| &parts[shared..]).collect();
    let longest = own.iter().map(|parts| parts.len()).max().unwrap_or(0);
    let mut names: Vec<String> = own
        .iter()
        .map(|parts| sentence(telling(parts, 3)))
        .collect();
    for count in 4..=longest {
        for i in repeated(&names) {
            names[i] = sentence(telling(own[i], count));
        }
    }
    // Some differ only by words that say nothing, like `Mesh` and `Geom`.
    for i in repeated(&names) {
        names[i] = sentence(own[i]);
    }
    names
}

/// Where the names are that occur more than once.
fn repeated(names: &[String]) -> Vec<usize> {
    let mut used: HashMap<&String, usize> = HashMap::new();
    for name in names {
        *used.entry(name).or_default() += 1;
    }
    (0..names.len()).filter(|&i| used[&names[i]] > 1).collect()
}

/// How many parts all paths have in common at their start. The last part never counts.
fn shared_start(paths: &[Vec<&str>]) -> usize {
    let Some(first) = paths.first() else { return 0 };
    let same = |i: usize| {
        paths
            .iter()
            .all(|path| i + 1 < path.len() && path[i] == first[i])
    };
    (0..first.len()).take_while(|&i| same(i)).count()
}

/// The last `count` parts without the words at the end that say nothing.
fn telling<'a, 'b>(parts: &'a [&'b str], count: usize) -> &'a [&'b str] {
    let empty = |part: &&str| EMPTY_WORDS.contains(&part.to_lowercase().as_str());
    let end = parts
        .iter()
        .rposition(|part| !empty(part))
        .map_or(1, |last| last + 1);
    &parts[end.saturating_sub(count)..end]
}

fn sentence(parts: &[&str]) -> String {
    let text = parts
        .iter()
        .map(|part| words(part))
        .collect::<Vec<_>>()
        .join(", ");
    let mut letters = text.chars();
    letters.next().map_or(text.clone(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// `TallBox` and `tall_box` as "tall box", `Pawns[5]` as "pawns 5".
fn words(part: &str) -> String {
    let letters: Vec<char> = part.chars().collect();
    let mut words = vec![String::new()];
    for (i, &letter) in letters.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| letters[i]);
        let before_small = letters.get(i + 1).is_some_and(|after| after.is_lowercase());
        let starts_word = letter.is_uppercase()
            && before.is_some_and(|before| !before.is_uppercase() || before_small);
        if starts_word || !letter.is_alphanumeric() {
            words.push(String::new());
        }
        if letter.is_alphanumeric() {
            words.last_mut().expect("there is always one").push(letter);
        }
    }
    words.retain(|word| !word.is_empty());
    // A word in capitals is a short form and stays, like the UV in `UVTest`.
    let small = |word: String| match word.chars().any(char::is_lowercase) {
        true => word.to_lowercase(),
        false => word,
    };
    words.into_iter().map(small).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room() {
        let paths = [
            "/Room/Light",
            "/Room/ShortBox/Mesh",
            "/Room/TallBox/Mesh",
            "/Room/Walls/Back",
        ];
        assert_eq!(
            short(&paths),
            ["Light", "Short box", "Tall box", "Walls, back"]
        );
    }

    #[test]
    fn copies_keep_their_number() {
        let paths = [
            "/Table/ChessSet/White/Pawns[5]/Geom_Top/Render",
            "/Table/ChessSet/Black/King/Geom/Render",
            "/Table/ChessSet/Chessboard/Geom/Render",
        ];
        assert_eq!(
            short(&paths),
            ["White, pawns 5, geom top", "Black, king", "Chessboard"]
        );
        assert_eq!(
            short(&["/City/Blocks[54][81][70]", "/City/Ground"])[0],
            "Blocks 54 81 70"
        );
    }

    #[test]
    fn one_object_alone_has_a_name() {
        assert_eq!(short(&["/World/Ball"]), ["Ball"]);
        assert_eq!(short(&["/mesh"]), ["Mesh"]);
    }

    #[test]
    fn long_paths_are_cut_unless_two_would_be_the_same() {
        let paths = [
            "/M/Pieces/Live/A/Ball/Base",
            "/M/Pieces/Twin/A/Ball/Base",
            "/M/Signs/B/C/D/Back",
        ];
        let names = short(&paths);
        assert_eq!(names[0], "Live, A, ball, base");
        assert_eq!(names[1], "Twin, A, ball, base");
        assert_eq!(names[2], "C, D, back");
    }

    #[test]
    fn two_shapes_of_one_object_are_told_apart() {
        let paths = ["/Lamp/Shade/Mesh", "/Lamp/Shade/Geom", "/Lamp/Foot/Mesh"];
        assert_eq!(short(&paths), ["Shade, mesh", "Shade, geom", "Foot"]);
    }

    #[test]
    fn short_forms_stay_in_capitals() {
        assert_eq!(words("UVTest"), "UV test");
        assert_eq!(words("PlasticBall_025"), "plastic ball 025");
        assert_eq!(words("Cart1_StackR_High"), "cart1 stack R high");
    }
}
