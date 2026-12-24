//! Where things are, and what they are called, when they appear more than once.
//!
//! Hydra describes a copied thing once, as part of a prototype, and names the instancer
//! that makes the copies. The instancer has a list with a transform for each copy, and
//! can itself be part of another prototype, to any depth.
//!
//! Copies are counted from the outside in: first all copies that belong to the first copy
//! of the instancer, then those of the second.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use glam::{DAffine3, DMat3, DQuat, DVec3, Vec3};

use crate::bridge::{self, Prim};
use crate::color;
use crate::scene::Missing;
use crate::units::{affine, shrinks_to_a_point, usable};

/// The path of something in the scene, for each of its copies.
#[derive(Debug, Clone)]
pub struct Name {
    /// The prototype it is part of. `None` for something that is there once.
    around: Option<Arc<CopyNames>>,
    /// The path inside the prototype, empty for its root. Without a prototype the whole path.
    inside: String,
}

#[derive(Debug)]
struct CopyNames {
    /// Where the copies are in the instancer's lists. The others are hidden, or show
    /// another prototype.
    places: Vec<usize>,
    of: Of,
}

#[derive(Debug, Clone)]
enum Of {
    /// Every copy is a thing in the file, a native instance.
    Instances(Vec<Name>),
    /// The copies are only numbers in the lists of this point instancer.
    Points(Name),
}

impl Name {
    pub fn text(&self, copy: usize) -> String {
        match &self.around {
            None => self.inside.clone(),
            Some(around) if self.inside.is_empty() => around.text(copy),
            Some(around) => format!("{}/{}", around.text(copy), self.inside),
        }
    }
}

impl CopyNames {
    fn text(&self, copy: usize) -> String {
        let (around, step) = (copy / self.places.len(), copy % self.places.len());
        let place = self.places[step];
        match &self.of {
            Of::Instances(instances) => instances[place].text(around),
            Of::Points(instancer) => format!("{}[{place}]", instancer.text(around)),
        }
    }
}

/// One copy of a thing.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub to_world: DAffine3,
    /// The color that comes with the copy, for shapes that have none of their own.
    pub color: Option<Vec3>,
}

/// Everywhere a thing is shown.
#[derive(Debug, Clone)]
pub struct Places {
    pub name: Name,
    /// Where its prototype is. For something that is there once, where the world is.
    prototype: Rc<Copies>,
    /// From the thing to its prototype, or to the world.
    inside: DAffine3,
}

/// The copies one instancer makes of one prototype. Every pair from the two lists is one,
/// so a million copies fit into a few thousand entries.
#[derive(Debug)]
struct Copies {
    /// The copies of the instancer itself.
    instancer: Vec<Place>,
    /// From the prototype to the instancer.
    steps: Vec<Place>,
}

impl Places {
    pub fn len(&self) -> usize {
        self.prototype.instancer.len() * self.prototype.steps.len()
    }

    /// In the order [`Name::text`] counts them. There is at least one.
    pub fn iter(&self) -> impl Iterator<Item = Place> {
        let Copies { instancer, steps } = &*self.prototype;
        instancer.iter().flat_map(move |around| {
            steps.iter().map(move |step| Place {
                to_world: around.to_world * step.to_world * self.inside,
                // The closest color wins, as with everything that is passed down in USD.
                color: step.color.or(around.color),
            })
        })
    }
}

/// Finds out where things are.
pub struct Placer<'a> {
    hydra: &'a bridge::Scene,
    /// Everything in the scene by its path in Hydra.
    prims: &'a HashMap<&'a str, &'a Prim>,
    world: Rc<Copies>,
    /// By instancer. One often has several prototypes, and its lists can be long.
    lists: HashMap<&'a str, Option<Rc<Lists>>>,
    /// By instancer and prototype. A prototype often has many parts.
    prototypes: HashMap<(&'a str, &'a str), Option<Prototype>>,
    pub missing: Vec<Missing>,
}

/// A prototype that is shown at least once.
type Prototype = (Arc<CopyNames>, Rc<Copies>);

impl<'a> Placer<'a> {
    /// `to_ours` leads from the file's world to meters with Y up.
    pub fn new(
        hydra: &'a bridge::Scene,
        prims: &'a HashMap<&'a str, &'a Prim>,
        to_ours: DAffine3,
    ) -> Self {
        let once = |to_world| {
            vec![Place {
                to_world,
                color: None,
            }]
        };
        let world = Rc::new(Copies {
            instancer: once(to_ours),
            steps: once(DAffine3::IDENTITY),
        });
        Self {
            hydra,
            prims,
            world,
            lists: HashMap::new(),
            prototypes: HashMap::new(),
            missing: Vec::new(),
        }
    }

    /// Everywhere a thing is shown. `None` when it is not shown at all.
    pub fn places(&mut self, prim: &'a Prim) -> Option<Places> {
        let (name, prototype) = self.around(prim)?;
        let inside = if prim.problem.is_empty() {
            affine(&prim.matrix).map_err(|what| format!("{what} It is left out."))
        } else {
            Err(format!(
                "It cannot be read and is left out: {}.",
                prim.problem
            ))
        };
        match inside {
            Ok(inside) if shrinks_to_a_point(&inside) => None,
            Ok(inside) => Some(Places {
                name,
                prototype,
                inside,
            }),
            Err(what) => {
                self.report(prim, what);
                None
            }
        }
    }

    /// The path of a thing, or of its first copy.
    pub fn name(&mut self, prim: &'a Prim) -> String {
        self.around(prim)
            .map_or_else(|| path_inside(prim, None), |(name, _)| name.text(0))
    }

    pub fn report(&mut self, prim: &'a Prim, what: impl Into<String>) {
        let path = self.name(prim);
        self.missing.push(Missing {
            path,
            what: what.into(),
        });
    }

    /// Hydra skips some prototypes, and their copies would be gone without a word: those that
    /// are kept in a `class`, although USD's documentation recommends that place, and those
    /// that have the instancer itself in them.
    pub fn report_lost_prototypes(&mut self, instancer: &'a Prim) -> Result<(), cxx::Exception> {
        let Some(lists) = self.places(instancer).and_then(|_| self.lists(instancer)) else {
            return Ok(());
        };
        if lists.places.prototypes.is_empty() && !lists.places.translations.is_empty() {
            self.report(
                instancer,
                "It has places for copies, but Hydra finds nothing to copy.",
            );
        }
        for prototype in &lists.places.prototypes {
            if self
                .prims
                .get(prototype.as_str())
                .is_some_and(|root| !root.instancers.is_empty())
            {
                continue;
            }
            let copies = self.hydra.copies_of(&instancer.path, prototype)?;
            let shown = copies
                .iter()
                .filter(|&&copy| lists.is_shown(copy as usize))
                .count();
            if shown > 0 {
                // Hydra puts a name of its own behind the path, one for each instancer.
                let path = prototype
                    .rsplit_once("/ForInstancer")
                    .map_or(prototype.as_str(), |(path, _)| path);
                let what = format!(
                    "Hydra has nothing at {path}, and skips what is in a `class`. Copies left out: {shown}."
                );
                self.report(instancer, what);
            }
        }
        Ok(())
    }

    /// The copies of the prototype a thing is part of, and its own name in them.
    fn around(&mut self, prim: &'a Prim) -> Option<(Name, Rc<Copies>)> {
        let Some(path) = prim.instancers.first() else {
            return Some((
                Name {
                    around: None,
                    inside: path_inside(prim, None),
                },
                self.world.clone(),
            ));
        };
        let root = self.prototype_of(prim);
        let (Some(instancer), Some(root)) = (self.prims.get(path.as_str()).copied(), root) else {
            let what = format!(
                "Its copies are made by {path}, which is not in the scene. It is left out."
            );
            self.missing.push(Missing {
                path: path_inside(prim, None),
                what,
            });
            return None;
        };
        let key = (instancer.path.as_str(), root.path.as_str());
        if !self.prototypes.contains_key(&key) {
            let read = self.read(instancer, root);
            self.prototypes.insert(key, read);
        }
        let (names, copies) = self.prototypes[&key].clone()?;
        Some((
            Name {
                around: Some(names),
                inside: path_inside(prim, Some(root)),
            },
            copies,
        ))
    }

    /// The root of the prototype a thing is part of.
    fn prototype_of(&self, prim: &Prim) -> Option<&'a Prim> {
        prim.prototypes
            .first()
            .and_then(|root| self.prims.get(root.as_str()))
            .copied()
    }

    fn read(&mut self, instancer: &'a Prim, root: &'a Prim) -> Option<Prototype> {
        // An instancer that is hidden hides its copies.
        if !instancer.visible {
            return None;
        }
        let outer = self.places(instancer)?;
        let lists = self.lists(instancer)?;
        let listed = match self.hydra.copies_of(&instancer.path, &root.path) {
            Ok(listed) => listed,
            Err(error) => {
                self.report(
                    instancer,
                    format!("Its copies cannot be read. They are left out: {error}."),
                );
                return None;
            }
        };

        let (mut places, mut steps, mut bad) = (Vec::new(), Vec::new(), Vec::new());
        for place in listed.into_iter().map(|place| place as usize) {
            if !lists.is_shown(place) {
                continue;
            }
            let instance = lists
                .places
                .locations
                .get(place)
                .and_then(|path| self.prims.get(path.as_str()));
            let step = match instance {
                Some(instance) if !instance.problem.is_empty() => {
                    Err(format!("It cannot be read: {}.", instance.problem))
                }
                _ => lists.step(place).map_err(str::to_owned),
            };
            match step {
                Ok(step) if shrinks_to_a_point(&step.to_world) => {}
                Ok(step) => {
                    places.push(place);
                    steps.push(step);
                }
                Err(what) => bad.push((place, what)),
            }
        }
        let of = if lists.places.locations.is_empty() {
            Of::Points(outer.name.clone())
        } else {
            // Instances are part of the same prototype as the instancer that Hydra makes for them.
            let around = self.prototype_of(instancer);
            let inside = |path: &String| {
                self.prims
                    .get(path.as_str())
                    .map_or(path.clone(), |prim| path_inside(prim, around))
            };
            let name = |path| Name {
                around: outer.name.around.clone(),
                inside: inside(path),
            };
            Of::Instances(lists.places.locations.iter().map(name).collect())
        };
        if let Some((place, what)) = bad.first() {
            let path = CopyNames {
                places: vec![*place],
                of: of.clone(),
            }
            .text(0);
            let what = format!("{what} Copies left out, with this one: {}.", bad.len());
            self.missing.push(Missing { path, what });
        }
        if places.is_empty() {
            return None;
        }
        Some((
            Arc::new(CopyNames { places, of }),
            Rc::new(Copies {
                instancer: outer.iter().collect(),
                steps,
            }),
        ))
    }

    fn lists(&mut self, instancer: &'a Prim) -> Option<Rc<Lists>> {
        if let Some(known) = self.lists.get(instancer.path.as_str()) {
            return known.clone();
        }
        let lists = match Lists::read(self.hydra, &instancer.path) {
            Ok(lists) => Some(Rc::new(lists)),
            Err(error) => {
                self.report(
                    instancer,
                    format!("Its copies cannot be read. They are left out: {error}."),
                );
                None
            }
        };
        for what in lists.iter().flat_map(|lists| &lists.missing) {
            self.report(instancer, what.clone());
        }
        self.lists.insert(&instancer.path, lists.clone());
        lists
    }
}

/// What an instancer says about its copies.
struct Lists {
    places: bridge::Copies,
    /// One for all copies, or one for each. Empty when they bring no color.
    colors: Vec<Vec3>,
    /// What else it says that is not shown.
    missing: Vec<String>,
}

impl Lists {
    fn read(hydra: &bridge::Scene, instancer: &str) -> Result<Self, cxx::Exception> {
        let places = hydra.copies(instancer)?;
        let (given, mut missing) = color::display(hydra, instancer)?;
        let mut colors: Vec<Vec3> = bytemuck::cast_slice(&given.numbers).to_vec();
        let count = (places.translations.len() / 3).max(places.matrices.len() / 16);
        // Hydra says `instance` when every copy has its own.
        if given.spread == "instance" && colors.len() != count {
            missing.push(format!(
                "It has {} colors, but needs {count}. They are not used.",
                colors.len()
            ));
            colors.clear();
        }
        Ok(Self {
            places,
            colors,
            missing,
        })
    }

    fn is_shown(&self, place: usize) -> bool {
        self.places.shown.get(place) != Some(&false)
    }

    /// From the prototype to the instancer, for one copy.
    fn step(&self, place: usize) -> Result<Place, &'static str> {
        const TOO_SHORT: &str = "One of the lists for its copies is too short.";
        if self.places.translations.is_empty() && self.places.matrices.is_empty() {
            return Err("Nothing says where its copies are.");
        }
        let vector = |list: &[f32], otherwise| match list {
            [] => Ok(otherwise),
            _ => bytemuck::cast_slice(list)
                .get(place)
                .map(|vector: &Vec3| vector.as_dvec3())
                .ok_or(TOO_SHORT),
        };
        let turn = match self.places.rotations.as_chunks().0 {
            [] => DQuat::IDENTITY,
            // USD does not make them one long either.
            list => DQuat::from_array(list.get(place).ok_or(TOO_SHORT)?.map(f64::from)),
        };
        let stretch = DMat3::from_diagonal(vector(&self.places.scales, DVec3::ONE)?);
        let to_instancer = DAffine3::from_mat3_translation(
            DMat3::from_quat(turn) * stretch,
            vector(&self.places.translations, DVec3::ZERO)?,
        );
        let matrix = match self.places.matrices.as_chunks().0 {
            [] => DAffine3::IDENTITY,
            list => affine(list.get(place).ok_or(TOO_SHORT)?)?,
        };
        let color = if let [one] = self.colors[..] {
            Some(one)
        } else {
            self.colors.get(place).copied()
        };
        Ok(Place {
            to_world: usable(to_instancer * matrix)?,
            color,
        })
    }
}

/// The path of a thing in the USD file, counted from its prototype or from the top.
fn path_inside(prim: &Prim, prototype: Option<&Prim>) -> String {
    let path = match prototype {
        // For things that Hydra made up there is only Hydra's own path.
        _ if prim.source.is_empty() => match prototype {
            Some(root) => prim.path.strip_prefix(&root.path).unwrap_or(&prim.path),
            None => return prim.path.clone(),
        },
        None => return prim.source.clone(),
        // Inside a native instance the source already starts there. A dot is the instance.
        Some(root) if root.source == "." => prim.source.trim_start_matches('.'),
        Some(root) => prim
            .source
            .strip_prefix(&root.source)
            .unwrap_or(&prim.source),
    };
    path.trim_start_matches('/').to_owned()
}
