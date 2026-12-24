//! What things are called, for each of their copies.
//!
//! Copies have no path of their own in a USD file. For a native instance this is the path
//! of the instance and then the path inside it, `/Room/TallBox/Mesh`. For a copy made by a
//! point instancer it is the instancer, the number of the copy in its lists and the path
//! inside the prototype, `/Shelf/Books[3]/Cover`.

use std::sync::Arc;

/// The path of something in the scene, for each of its copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// The copies of the prototype it is part of. `None` for something that is there once.
    pub around: Option<Arc<Layout>>,
    /// The path inside the prototype, empty for its root. Without a prototype the whole path.
    pub inside: String,
}

/// Which copies there are of a prototype. They are counted from the outside in: first all
/// that belong to the first copy of the instancer, then those of the second.
#[derive(Debug, PartialEq, Eq)]
pub struct Layout {
    /// What makes the copies.
    pub instancer: Name,
    /// The entries in its lists that have this prototype, in ascending order.
    pub entries: Arc<[u32]>,
    /// Native instances are things in the file. This is where the one for each entry is,
    /// like [`Name::inside`] of the instancer. Empty for a point instancer.
    pub instances: Arc<[String]>,
}

impl Name {
    pub fn text(&self, copy: usize) -> String {
        text(self.around.as_deref(), &self.inside, copy)
    }

    /// The copies that are at this path or below it.
    pub fn copies_at(&self, path: &str) -> Vec<usize> {
        match find(self.around.as_deref(), &self.inside, path) {
            Found::These(these) => these,
            Found::Above(..) | Found::None => Vec::new(),
        }
    }
}

impl Layout {
    pub fn text(&self, copy: usize) -> String {
        let (outer, step) = (copy / self.entries.len(), copy % self.entries.len());
        let entry = self.entries[step];
        match self.instances.get(entry as usize) {
            Some(instance) => text(self.instancer.around.as_deref(), instance, outer),
            None => format!("{}[{entry}]", self.instancer.text(outer)),
        }
    }

    fn find<'a>(&self, path: &'a str) -> Found<'a> {
        let around = self.instancer.around.as_deref();
        let steps = self.entries.len();
        let all_of = |outer: usize| outer * steps..(outer + 1) * steps;
        if self.instances.is_empty() {
            return match find(around, &self.instancer.inside, path) {
                Found::These(outer) => Found::These(outer.into_iter().flat_map(all_of).collect()),
                Found::Above(outer, rest) => {
                    let entry = rest.strip_prefix('[').and_then(|rest| rest.split_once(']'));
                    let step = entry.and_then(|(entry, rest)| {
                        let entry = entry.parse().ok()?;
                        Some((self.entries.binary_search(&entry).ok()?, rest))
                    });
                    match step {
                        Some((step, "")) => Found::These(vec![outer * steps + step]),
                        Some((step, rest)) => {
                            let rest = rest.strip_prefix('/').unwrap_or(rest);
                            Found::Above(outer * steps + step, rest)
                        }
                        None => Found::None,
                    }
                }
                Found::None => Found::None,
            };
        }
        let mut these = Vec::new();
        for (step, &entry) in self.entries.iter().enumerate() {
            match find(around, &self.instances[entry as usize], path) {
                Found::None => {}
                Found::These(outer) => these.extend(outer.iter().map(|outer| outer * steps + step)),
                Found::Above(outer, rest) => return Found::Above(outer * steps + step, rest),
            }
        }
        Found::These(these)
    }
}

fn text(around: Option<&Layout>, inside: &str, copy: usize) -> String {
    match around {
        None => inside.to_owned(),
        Some(around) if inside.is_empty() => around.text(copy),
        Some(around) => format!("{}/{inside}", around.text(copy)),
    }
}

/// Where a path leads, seen from all copies of a thing.
#[derive(Debug, PartialEq)]
enum Found<'a> {
    None,
    /// These copies are there or below.
    These(Vec<usize>),
    /// To something below this copy. This is the rest of the path.
    Above(usize, &'a str),
}

/// Tells this from a handful of names, because a million copies have too many to write
/// them all down.
fn find<'a>(around: Option<&Layout>, inside: &str, path: &'a str) -> Found<'a> {
    let (copy, path) = match around.map(|around| around.find(path)) {
        None => (0, path),
        Some(Found::Above(copy, rest)) if inside.is_empty() => return Found::Above(copy, rest),
        Some(Found::Above(copy, rest)) => (copy, rest),
        Some(found) => return found,
    };
    // What is below a path goes on with a slash, or with the number of a copy.
    let goes_on = |rest: &str| rest.starts_with(['/', '[']);
    match (inside.strip_prefix(path), path.strip_prefix(inside)) {
        (Some(""), _) => Found::These(vec![copy]),
        (Some(below), _) if path.is_empty() || path == "/" || goes_on(below) => {
            Found::These(vec![copy])
        }
        (_, Some(rest)) if goes_on(rest) => {
            Found::Above(copy, rest.strip_prefix('/').unwrap_or(rest))
        }
        _ => Found::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn once(path: &str) -> Name {
        Name {
            around: None,
            inside: path.to_owned(),
        }
    }

    fn part(around: Layout, inside: &str) -> Name {
        Name {
            around: Some(Arc::new(around)),
            inside: inside.to_owned(),
        }
    }

    fn points(instancer: Name, entries: &[u32]) -> Layout {
        Layout {
            instancer,
            entries: entries.into(),
            instances: Arc::default(),
        }
    }

    fn instances(around: Name, paths: &[&str]) -> Layout {
        Layout {
            instancer: around,
            entries: (0..paths.len() as u32).collect(),
            instances: paths.iter().map(|&path| path.to_owned()).collect(),
        }
    }

    /// Two shelves, which are instances. Each has books 0, 2 and 5 of a point instancer,
    /// and the cover is a part of a book.
    fn cover() -> Name {
        let shelves = instances(once("/Made/Up"), &["/Room/Shelf", "/Room/Shelves"]);
        let books = points(part(shelves, "Books"), &[0, 2, 5]);
        part(books, "Cover")
    }

    #[test]
    fn copies_are_counted_from_the_outside_in() {
        let cover = cover();
        let all: Vec<_> = (0..6).map(|copy| cover.text(copy)).collect();
        assert_eq!(
            all,
            [
                "/Room/Shelf/Books[0]/Cover",
                "/Room/Shelf/Books[2]/Cover",
                "/Room/Shelf/Books[5]/Cover",
                "/Room/Shelves/Books[0]/Cover",
                "/Room/Shelves/Books[2]/Cover",
                "/Room/Shelves/Books[5]/Cover",
            ]
        );
        assert_eq!(once("/Room/Wall").text(0), "/Room/Wall");
    }

    #[test]
    fn a_path_finds_what_is_at_it_and_below() {
        let cover = cover();
        let everything = [0, 1, 2, 3, 4, 5];
        assert_eq!(cover.copies_at("/"), everything);
        assert_eq!(cover.copies_at("/Room"), everything);
        assert_eq!(cover.copies_at("/Room/Shelf"), [0, 1, 2]);
        assert_eq!(cover.copies_at("/Room/Shelves/Books"), [3, 4, 5]);
        assert_eq!(cover.copies_at("/Room/Shelves/Books[2]"), [4]);
        assert_eq!(cover.copies_at("/Room/Shelves/Books[2]/Cover"), [4]);
        for nothing in [
            "/Room/She",
            "/Room/Shelves/Books[3]",
            "/Room/Shelves/Books[2]/Cover/Title",
            "/Room/Shelves/Books[2]/Cov",
            "/Room/Shelves/Books/Cover",
            "/Room/Shelves/Books[x]",
            "/Elsewhere",
        ] {
            assert_eq!(cover.copies_at(nothing), [0; 0], "{nothing}");
        }
    }

    #[test]
    fn a_path_finds_copies_of_copies() {
        // The root of the outer prototype is itself an instancer, and so is what it copies.
        let blocks = points(once("/City/Blocks"), &[0, 1, 2]);
        let houses = part(points(part(blocks, ""), &[1, 4]), "");
        assert_eq!(houses.text(3), "/City/Blocks[1][4]");
        assert_eq!(houses.copies_at("/City/Blocks[1]"), [2, 3]);
        assert_eq!(houses.copies_at("/City/Blocks[1][4]"), [3]);
        assert_eq!(houses.copies_at("/City/Blocks[1][4]/Door"), [0; 0]);
        assert_eq!(houses.copies_at("/City/Blocks[1][0]"), [0; 0]);
    }

    #[test]
    fn a_path_finds_a_thing_that_is_there_once() {
        let wall = once("/Room/Wall");
        for path in ["/", "/Room", "/Room/Wall"] {
            assert_eq!(wall.copies_at(path), [0], "{path}");
        }
        for path in ["/Roo", "/Room/Wal", "/Room/Wall/Paper", "/Room/Wallpaper"] {
            assert_eq!(wall.copies_at(path), [0; 0], "{path}");
        }
    }
}
