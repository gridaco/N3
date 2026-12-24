//! Materials and their pictures, on the way from Hydra to a target.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use glam::{DAffine3, Vec3};
use n3_render::Error;

use crate::material::{Axes, Library, Look, Network, Node, Surroundings, Wants, look};
use crate::pictures::{Finder, Pictures};
use crate::shared::{Shared, remove_all};
use crate::target::{Material, Target, if_there, refused};
use crate::{bridge, networks};

/// The materials that things have, and those for things that only have a color.
pub struct Materials<T: Target> {
    /// By where Hydra keeps them.
    all: HashMap<String, Known<T>>,
    /// Things of one color share a material.
    matte: Shared<Option<[u32; 3]>, T::Material>,
    pictures: Pictures<T>,
    /// The nodes of MaterialX. Reading them takes a moment, so that waits until a material
    /// has one.
    library: Option<Result<Rc<Library>, String>>,
    surroundings: Surroundings,
    /// Nobody needs these any more, but until the end of an update things may still have them.
    retired: Vec<T::Material>,
    /// How many materials were read.
    #[cfg(test)]
    pub read: usize,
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
    /// Why the renderer did not want all of it.
    refused: Option<String>,
    /// How many pieces of surfaces have it.
    users: usize,
}

impl<T: Target> Materials<T> {
    pub fn new(to_ours: DAffine3, meters: f64) -> Self {
        Self {
            all: HashMap::new(),
            matte: Shared::default(),
            pictures: Pictures::default(),
            library: None,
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
        target: &mut T,
    ) -> Result<Option<Rc<Wants>>, Error> {
        if !self.all.contains_key(path) {
            let read = self.read(path, hydra, target)?;
            self.pictures.take(&read.pictures);
            self.all.insert(path.to_owned(), read);
        }
        let known = self.all.get_mut(path).expect("it was just read");
        known.users += 1;
        Ok(known.wants())
    }

    /// One piece less has it.
    pub fn release(&mut self, path: &str) {
        self.known(path).users -= 1;
    }

    fn known(&mut self, path: &str) -> &mut Known<T> {
        self.all
            .get_mut(path)
            .expect("materials stay as long as something has them")
    }

    /// What is not shown of it.
    pub fn missing(&self, path: &str) -> impl Iterator<Item = &String> {
        let known = self.all.get(path).into_iter();
        known.flat_map(|known| known.missing.iter().chain(&known.refused))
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
            looks.chain(self.matte.ids()).collect(),
            used.flatten().collect(),
        )
    }

    /// Reads those of these materials again that something has, and passes on what is
    /// different. Returns the ones that now want to know something else about their shapes.
    pub fn refresh<'a>(
        &mut self,
        changed: impl Iterator<Item = &'a str>,
        hydra: &bridge::Hydra,
        target: &mut T,
    ) -> Result<HashSet<&'a str>, Error> {
        let mut others = HashSet::new();
        for path in changed {
            if !self.all.contains_key(path) {
                continue;
            }
            let new = self.read(path, hydra, target)?;
            self.pictures.take(&new.pictures);
            let known = self.all.get_mut(path).expect("it was there");
            self.pictures.release(&known.pictures);
            let is_same = new.look == known.look && new.pictures == known.pictures;
            let wanted = known.wants();
            *known = Known {
                id: known.id,
                refused: known.refused.take(),
                users: known.users,
                ..new
            };
            if known.wants() != wanted {
                others.insert(path);
            }
            match known.id {
                Some(id) if known.look.is_none() => {
                    self.retired.push(id);
                    known.id = None;
                }
                Some(_) if !is_same => known.send(&self.pictures, target)?,
                _ => {}
            }
        }
        Ok(others)
    }

    /// Its name in the target. Only for materials that can be shown.
    pub fn id(&mut self, path: &str, target: &mut T) -> Result<T::Material, Error> {
        let known = self.all.get_mut(path).expect("something has it");
        if known.id.is_none() {
            known.send(&self.pictures, target)?;
        }
        Ok(known.id.expect("it was just sent"))
    }

    fn read(
        &mut self,
        path: &str,
        hydra: &bridge::Hydra,
        target: &mut T,
    ) -> Result<Known<T>, Error> {
        #[cfg(test)]
        {
            self.read += 1;
        }
        let mut known = Known {
            look: None,
            wants: Rc::default(),
            pictures: Vec::new(),
            missing: Vec::new(),
            id: None,
            refused: None,
            users: 0,
        };
        let networks = match hydra.networks(path) {
            Ok(networks) => networks,
            Err(error) => {
                known.missing = vec![format!("It cannot be read: {error}.")];
                return Ok(known);
            }
        };
        let networks = match networks::choose(networks) {
            Ok(networks) => networks,
            Err(names) => {
                let names = names.join("`, `");
                known.missing = vec![format!("It is only made for other renderers: `{names}`.")];
                return Ok(known);
            }
        };
        if networks.is_empty() {
            known.missing = vec!["It has no surface.".to_owned()];
        }
        for network in networks {
            let (network, mut missing) = networks::read(network);
            let library = match self.library_for(&network) {
                Ok(library) => library,
                Err(why) => {
                    known.missing.push(why);
                    continue;
                }
            };
            let mut finder = Finder::new(&mut self.pictures, target);
            let (look, more) = look(&network, &library, &mut finder, &self.surroundings);
            if let Some(error) = finder.failed {
                return Err(error);
            }
            missing.extend(more);
            missing.extend(finder.missing);
            missing.retain(|what| !what.is_empty());
            known.missing.extend(missing);
            if let Some(look) = look {
                known.wants = Rc::new(look.wants());
                known.pictures = finder.used;
                known.look = Some(look);
                break;
            }
        }
        Ok(known)
    }

    /// Nodes from other places than MaterialX need no library.
    fn library_for(&mut self, network: &Network) -> Result<Rc<Library>, String> {
        let is_materialx = |node: &Node| node.identifier.starts_with("ND_");
        if !network.nodes.iter().any(is_materialx) {
            return Ok(Rc::default());
        }
        let library = self.library.get_or_insert_with(|| {
            let folders = bridge::materialx_folders().map_err(|error| error.to_string())?;
            let folders: Vec<PathBuf> = folders.into_iter().map(PathBuf::from).collect();
            Ok(Rc::new(Library::read(&folders)?))
        });
        library.clone().map_err(|why| {
            format!("It needs the library of MaterialX, which cannot be read: {why}.")
        })
    }

    /// The material for things that only have a color. Without one, it is the shape's own.
    pub fn matte(&mut self, color: Option<Vec3>, target: &mut T) -> Result<T::Material, Error> {
        let key = color.map(bits);
        if let Some(known) = self.matte.find(&key) {
            return Ok(known);
        }
        let material = target.add_material(Material::Matte(color))?;
        self.matte.add(key, material);
        Ok(material)
    }

    /// One more thing has it.
    pub fn take_matte(&mut self, id: T::Material) {
        self.matte.take(id);
    }

    /// One less thing has it.
    pub fn release_matte(&mut self, id: T::Material) {
        self.matte.release(id);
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
        let (old, key) = (Some(bits(old)), Some(bits(new)));
        let Some(id) = self.matte.find(&old) else {
            return Ok(false);
        };
        if self.matte.users(id) != users || self.matte.find(&key).is_some() {
            return Ok(false);
        }
        target.set_material(id, Material::Matte(Some(new)))?;
        self.matte.rename(id, key);
        Ok(true)
    }

    /// Takes away what nobody uses any more.
    pub fn sweep(&mut self, target: &mut T) -> Result<(), Error> {
        self.retired.extend(self.matte.take_unused());
        for (_, known) in self.all.extract_if(|_, known| known.users == 0) {
            self.pictures.release(&known.pictures);
            self.retired.extend(known.id);
        }
        remove_all(&mut self.retired, |id| target.remove_material(id))?;
        self.pictures.sweep(target)
    }

    /// Takes everything away, as far as it is there.
    pub fn clear(&self, target: &mut T) -> Result<(), Error> {
        let looks = self.all.values().filter_map(|known| known.id);
        let retired = self.retired.iter().copied();
        for id in looks.chain(self.matte.ids()).chain(retired) {
            if_there(target.remove_material(id))?;
        }
        self.pictures.clear(target)
    }
}

impl<T: Target> Known<T> {
    fn wants(&self) -> Option<Rc<Wants>> {
        self.look.is_some().then(|| self.wants.clone())
    }

    /// Passes it on, or as much of it as the renderer wants.
    fn send(&mut self, pictures: &Pictures<T>, target: &mut T) -> Result<(), Error> {
        let look = self.look.as_ref().expect("there is something to send");
        let pictures = pictures.ids(&self.pictures);
        let mut send = |look: &Look| {
            let material = Material::Look {
                look,
                pictures: &pictures,
            };
            refused(match self.id {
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
                    let is_all = instead.is_empty();
                    self.refused = (!is_all).then(|| format!("{why} {instead}"));
                    self.id = Some(id);
                    return Ok(());
                }
                Err(reason) => why = reason,
            }
        }
        unreachable!("nothing is wrong with the settings that the renderer starts with")
    }
}

pub fn bits(color: Vec3) -> [u32; 3] {
    color.to_array().map(f32::to_bits)
}
