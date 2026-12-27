//! Materials and their pictures, on the way from Hydra to a target.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use glam::{DAffine3, Vec3, Vec4};
use n3_render::Error;

use crate::material::{Axes, Library, Look, Network, Node, Surroundings, Wants, look};
use crate::pictures::{Finder, Pictures, Wishes};
use crate::shared::{Shared, remove_all};
use crate::target::{Material, Target, if_there, refused};
use crate::things::Things;
use crate::{bridge, networks};

/// The materials that things have, and those for things that only have a color.
pub struct Materials<T: Target> {
    /// By where Hydra keeps them.
    all: HashMap<String, Known<T>>,
    /// Those that the scene does not have as such. Things for which they would be equal share
    /// one.
    made: Shared<Made, T::Material>,
    /// Why the renderer did not want all of some of them.
    refused: HashMap<T::Material, String>,
    /// Skies use them too.
    pub pictures: Pictures<T>,
    surroundings: Surroundings,
    /// Nobody needs these any more, but until the end of an update things may still have them.
    retired: Vec<T::Material>,
    /// How many materials were read.
    #[cfg(test)]
    pub read: usize,
}

/// What a material is made from.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Made {
    /// Only this color. Without one, it is the shape's own.
    Matte(Option<[u32; 3]>),
    /// From a material of the scene, and values of these names that a copy brings along.
    With(String, Vec<(Arc<str>, [u32; 4])>),
}

/// A material that something has.
struct Known<T: Target> {
    /// Nothing when it cannot be shown. Things then have only their color.
    look: Option<Look>,
    wants: Rc<Wants>,
    /// Its pictures.
    pictures: Vec<usize>,
    /// What is not shown of it.
    missing: Vec<String>,
    /// Its name in the target.
    id: Option<T::Material>,
    /// How many pieces of surfaces have it.
    users: usize,
    /// How many of these are not hidden.
    shown: usize,
}

impl<T: Target> Materials<T> {
    pub fn new(to_ours: DAffine3, meters: f64) -> Self {
        Self {
            all: HashMap::new(),
            made: Shared::default(),
            refused: HashMap::new(),
            pictures: Pictures::default(),
            surroundings: Surroundings {
                axes: Axes::new(to_ours),
                meters: meters as f32,
            },
            retired: Vec::new(),
            #[cfg(test)]
            read: 0,
        }
    }

    /// One more piece of a surface has it. Says what it wants to know about the piece, or
    /// nothing when it cannot be shown.
    pub fn take(
        &mut self,
        path: &str,
        hydra: &bridge::Hydra,
        things: &Things,
        target: &mut T,
    ) -> Result<Option<Rc<Wants>>, Error> {
        if !self.all.contains_key(path) {
            let read = self.read(path, hydra, things, target)?;
            self.pictures.take(&read.pictures);
            self.all.insert(path.to_owned(), read);
        }
        let known = self.all.get_mut(path).expect("it was just read");
        known.users += 1;
        known.shown += 1;
        Ok(known.wants())
    }

    /// One piece less has it.
    pub fn release(&mut self, path: &str, was_shown: bool) {
        let known = self.known(path);
        known.users -= 1;
        known.shown -= usize::from(was_shown);
    }

    /// One of the pieces that have it is hidden now. It stays, but wants to know nothing.
    pub fn hide(&mut self, path: &str) {
        self.known(path).shown -= 1;
    }

    fn known(&mut self, path: &str) -> &mut Known<T> {
        self.all
            .get_mut(path)
            .expect("materials stay as long as something has them")
    }

    /// What is not shown of it.
    pub fn missing(&self, path: &str) -> impl Iterator<Item = &String> {
        let known = self.all.get(path);
        let is_it = move |id| {
            let made_from = |made: &Made| matches!(made, Made::With(from, _) if from == path);
            known.is_some_and(|known| known.id == Some(id))
                || self.made.key(id).is_some_and(made_from)
        };
        let refused = self.refused.iter().filter(move |(id, _)| is_it(**id));
        let missing = known.into_iter().flat_map(|known| &known.missing);
        missing.chain(refused.map(|(_, why)| why))
    }

    /// The names of all values that they want to know about the shapes that are shown.
    pub fn wanted(&self) -> BTreeSet<Arc<str>> {
        let shown = self.all.values().filter(|known| known.shown > 0);
        shown
            .flat_map(|known| known.wants.values.iter().cloned())
            .collect()
    }

    /// Where all are that something has.
    #[cfg(test)]
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        self.all.keys()
    }

    /// Everything that has to be in the target.
    #[cfg(test)]
    pub fn needed(&self) -> (HashSet<T::Material>, HashSet<T::Picture>) {
        let looks = self.all.values().filter_map(|known| known.id);
        let used = self
            .all
            .values()
            .map(|known| self.pictures.ids(&known.pictures));
        (
            looks.chain(self.made.ids()).collect(),
            used.flatten().collect(),
        )
    }

    /// Reads those of these materials again that something has, and passes on what is
    /// different. Returns the ones that now want to know something else about their shapes.
    pub fn refresh<'a>(
        &mut self,
        changed: impl Iterator<Item = &'a str>,
        hydra: &bridge::Hydra,
        things: &Things,
        target: &mut T,
    ) -> Result<HashSet<&'a str>, Error> {
        let mut others = HashSet::new();
        for path in changed {
            if !self.all.contains_key(path) {
                continue;
            }
            let new = self.read(path, hydra, things, target)?;
            self.pictures.take(&new.pictures);
            let known = self.all.get_mut(path).expect("it was there");
            self.pictures.release(&known.pictures);
            let is_same = new.look == known.look && new.pictures == known.pictures;
            let wanted = known.wants();
            *known = Known {
                id: known.id,
                users: known.users,
                shown: known.shown,
                ..new
            };
            if known.wants() != wanted {
                others.insert(path);
            }
            let Some(look) = known.look.clone() else {
                self.retired.extend(known.id.take());
                continue;
            };
            if is_same {
                continue;
            }
            if let Some(id) = known.id {
                self.send(path, &look, Some(id), target)?;
            }
            let made = self.made.iter().filter_map(|(made, id)| match made {
                Made::With(from, brought) if from == path => Some((look.with(&back(brought)), id)),
                _ => None,
            });
            for (look, id) in made.collect::<Vec<_>>() {
                self.send(path, &look, Some(id), target)?;
            }
        }
        Ok(others)
    }

    /// Its name in the target. Only for materials that can be shown.
    pub fn id(&mut self, path: &str, target: &mut T) -> Result<T::Material, Error> {
        let known = self.known(path);
        if let Some(id) = known.id {
            return Ok(id);
        }
        let look = known.look.clone().expect("there is something to show");
        let id = self.send(path, &look, None, target)?;
        self.known(path).id = Some(id);
        Ok(id)
    }

    /// The same for copies that bring values of these names, which their shape does not have.
    pub fn with(
        &mut self,
        path: &str,
        brought: &[(Arc<str>, Vec4)],
        target: &mut T,
    ) -> Result<T::Material, Error> {
        let bits = |value: &Vec4| value.to_array().map(f32::to_bits);
        let values = brought
            .iter()
            .map(|(name, value)| (name.clone(), bits(value)));
        let key = Made::With(path.to_owned(), values.collect());
        if let Some(known) = self.made.find(&key) {
            return Ok(known);
        }
        let look = self.known(path).look.as_ref();
        let look = look.expect("there is something to show").with(brought);
        let id = self.send(path, &look, None, target)?;
        self.made.add(key, id);
        Ok(id)
    }

    fn read(
        &mut self,
        path: &str,
        hydra: &bridge::Hydra,
        things: &Things,
        target: &mut T,
    ) -> Result<Known<T>, Error> {
        #[cfg(test)]
        {
            self.read += 1;
        }
        let mut pictures = Vec::new();
        let (look, missing) = read(path, hydra, things, |network, library| {
            let mut finder = Finder::new(&mut self.pictures, target);
            let (look, mut missing) = look(network, library, &mut finder, &self.surroundings);
            if let Some(error) = finder.failed {
                return Err(error);
            }
            missing.extend(finder.missing);
            if look.is_some() {
                pictures = finder.used;
            }
            Ok((look, missing))
        })?;
        let wants = look.as_ref().map(Look::wants);
        Ok(Known {
            look,
            wants: Rc::new(wants.unwrap_or_default()),
            pictures,
            missing,
            id: None,
            users: 0,
            shown: 0,
        })
    }

    /// Reads the pictures of materials that nobody has yet, but somebody will take soon. In large
    /// scenes that is most of the work, and here several are read at the same time.
    pub fn read_ahead<'a>(
        &mut self,
        paths: impl Iterator<Item = &'a str>,
        hydra: &bridge::Hydra,
        things: &Things,
        target: &mut T,
    ) -> Result<(), Error> {
        let mut wishes = Wishes::default();
        for path in paths.filter(|path| !self.all.contains_key(*path)) {
            let note = |network: &_, library: &_| {
                Ok(look(network, library, &mut wishes, &self.surroundings))
            };
            read(path, hydra, things, note)?;
        }
        self.pictures.read_ahead(wishes, target)
    }

    /// The material for things that only have a color. Without one, it is the shape's own.
    pub fn matte(&mut self, color: Option<Vec3>, target: &mut T) -> Result<T::Material, Error> {
        let key = Made::Matte(color.map(bits));
        if let Some(known) = self.made.find(&key) {
            return Ok(known);
        }
        let material = target.add_material(Material::Matte(color))?;
        self.made.add(key, material);
        Ok(material)
    }

    /// One more thing has one of those that the scene does not have as such.
    pub fn take_made(&mut self, id: T::Material) {
        self.made.take(id);
    }

    /// One less thing has it.
    pub fn release_made(&mut self, id: T::Material) {
        self.made.release(id);
    }

    /// Changes the color of all `users` things that have one color. That takes one change
    /// when nobody else has it. Says whether it was possible.
    pub fn recolor(
        &mut self,
        old: Vec3,
        new: Vec3,
        users: usize,
        target: &mut T,
    ) -> Result<bool, Error> {
        let [old, key] = [old, new].map(|color| Made::Matte(Some(bits(color))));
        let Some(id) = self.made.find(&old) else {
            return Ok(false);
        };
        if self.made.users(id) != users || self.made.find(&key).is_some() {
            return Ok(false);
        }
        target.set_material(id, Material::Matte(Some(new)))?;
        self.made.rename(id, key);
        Ok(true)
    }

    /// Passes a look on, or as much of it as the renderer wants. The pictures are those of a
    /// material of the scene.
    fn send(
        &mut self,
        path: &str,
        look: &Look,
        id: Option<T::Material>,
        target: &mut T,
    ) -> Result<T::Material, Error> {
        let pictures = self.pictures.ids(&self.all[path].pictures);
        let mut send = |look: &Look| {
            let material = Material::Look {
                look,
                pictures: &pictures,
            };
            refused(match id {
                Some(id) => target.set_material(id, material).map(|()| id),
                None => target.add_material(material),
            })
        };
        let (constant, plain) = (look.without_steps(), Look::default());
        let mut why = String::new();
        for (look, instead) in [
            (look, ""),
            (&constant, "What changes along its surface is left out."),
            (&plain, "It is shown as light gray plastic."),
        ] {
            match send(look)? {
                Ok(id) => {
                    if instead.is_empty() {
                        self.refused.remove(&id);
                    } else {
                        self.refused.insert(id, format!("{why} {instead}"));
                    }
                    return Ok(id);
                }
                Err(reason) => why = reason,
            }
        }
        unreachable!("nothing is wrong with the settings that the renderer starts with")
    }

    /// Takes away what nobody uses any more.
    pub fn sweep(&mut self, target: &mut T) -> Result<(), Error> {
        self.retired.extend(self.made.take_unused());
        for (_, known) in self.all.extract_if(|_, known| known.users == 0) {
            self.pictures.release(&known.pictures);
            self.retired.extend(known.id);
        }
        remove_all(&mut self.retired, |id| {
            self.refused.remove(&id);
            target.remove_material(id)
        })?;
        self.pictures.sweep(target)
    }

    /// Takes everything away, as far as it is there.
    pub fn clear(&self, target: &mut T) -> Result<(), Error> {
        let looks = self.all.values().filter_map(|known| known.id);
        let retired = self.retired.iter().copied();
        for id in looks.chain(self.made.ids()).chain(retired) {
            if_there(target.remove_material(id))?;
        }
        self.pictures.clear(target)
    }
}

impl<T: Target> Known<T> {
    fn wants(&self) -> Option<Rc<Wants>> {
        self.look.is_some().then(|| self.wants.clone())
    }
}

/// Reads what a material looks like, and lists what is not shown of it. `look` gets its networks one
/// after the other, until something is there to show.
fn read(
    path: &str,
    hydra: &bridge::Hydra,
    things: &Things,
    mut look: impl FnMut(&Network, &Library) -> Result<(Option<Look>, Vec<String>), Error>,
) -> Result<(Option<Look>, Vec<String>), Error> {
    let nothing = |why| Ok((None, vec![why]));
    // Hydra also answers for a material inside another one. But that is not part of the scene, and
    // nobody says when it changes.
    if things.get(path).is_none() {
        return nothing("It is not in the scene.".to_owned());
    }
    let networks = match hydra.networks(path) {
        Ok(networks) => networks,
        Err(error) => return nothing(format!("It cannot be read: {error}.")),
    };
    let networks = match networks::choose(networks) {
        Ok(networks) if networks.is_empty() => return nothing("It has no surface.".to_owned()),
        Ok(networks) => networks,
        Err(names) => {
            let names = names.join("`, `");
            return nothing(format!("It is only made for other renderers: `{names}`."));
        }
    };
    let mut missing = Vec::new();
    for network in networks {
        let (network, mut without) = networks::read(network);
        let no_library = Library::default();
        let library = match library_for(&network) {
            Ok(library) => library.unwrap_or(&no_library),
            Err(why) => {
                missing.push(why);
                continue;
            }
        };
        let (look, more) = look(&network, library)?;
        without.extend(more);
        without.retain(|what| !what.is_empty());
        missing.extend(without);
        if look.is_some() {
            return Ok((look, missing));
        }
    }
    Ok((None, missing))
}

/// The nodes of MaterialX, for a material that has some of them.
fn library_for(network: &Network) -> Result<Option<&'static Library>, String> {
    // Reading them takes a moment, so that waits until somebody needs them. They are the same
    // for all files.
    static LIBRARY: OnceLock<Result<Library, String>> = OnceLock::new();

    let is_materialx = |node: &Node| node.identifier.starts_with("ND_");
    if !network.nodes.iter().any(is_materialx) {
        return Ok(None);
    }
    let library = LIBRARY.get_or_init(|| {
        let folders = bridge::materialx_folders().map_err(|error| error.to_string())?;
        let folders: Vec<PathBuf> = folders.into_iter().map(PathBuf::from).collect();
        Library::read(&folders)
    });
    library
        .as_ref()
        .map(Some)
        .map_err(|why| format!("It needs the library of MaterialX, which cannot be read: {why}."))
}

pub fn bits(color: Vec3) -> [u32; 3] {
    color.to_array().map(f32::to_bits)
}

/// The values that a material was made with.
fn back(brought: &[(Arc<str>, [u32; 4])]) -> Vec<(Arc<str>, Vec4)> {
    let value = |bits: [u32; 4]| Vec4::from_array(bits.map(f32::from_bits));
    let values = brought.iter();
    values
        .map(|(name, bits)| (name.clone(), value(*bits)))
        .collect()
}
