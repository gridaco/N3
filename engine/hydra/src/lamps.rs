//! Lights and all their copies, on the way from Hydra to a target.

use std::collections::{BTreeMap, HashMap};

use glam::{DAffine3, Vec3};
use n3_render::Error;

use crate::bridge::{self, Topics};
use crate::lights::Kind;
use crate::material::{Colors, File, Pictures as _};
use crate::pictures::{Finder, Pictures};
use crate::scene::DomeLight;
use crate::target::{self, Target, if_there, refused};
use crate::things::Visit;
use crate::{color, lights};

/// Everything that is only a light, by where Hydra keeps it.
pub struct Lamps<T: Target> {
    /// The length of the scene's unit.
    meters: f64,
    /// Those with a place or a direction.
    lamps: HashMap<String, Lamp<T>>,
    /// Those that shine from everywhere.
    domes: HashMap<String, Dome<T>>,
    /// All domes without a picture together, as the target has them: their light, and what the
    /// camera sees.
    sky: Option<(Vec3, Option<Vec3>)>,
}

struct Lamp<T: Target> {
    light: Light,
    sent: Sent<T>,
    /// The first copy that does not look the way it should, and what is shown instead.
    instead: Option<(usize, &'static str)>,
}

struct Dome<T: Target> {
    light: Light,
    shine: Shine,
    /// What is not shown of its picture.
    missing: Vec<String>,
    /// Those that give light.
    copies: Vec<(usize, DomeLight)>,
    /// With a picture, each copy is a light in the target.
    sent: Sent<T>,
}

/// What a dome shows.
#[derive(Clone, Copy)]
enum Shine {
    OneColor,
    /// By its number among all pictures. It may be one that cannot be shown.
    Picture(usize),
    /// Its picture was not even looked at.
    Nothing,
}

/// The copies of a light that are in the target, by their numbers.
struct Sent<T: Target>(BTreeMap<usize, T::Light>);

/// A light as Hydra describes it, with linear colors.
#[derive(Default)]
struct Light {
    /// `None` when it was not read, or cannot be.
    read: Option<bridge::Light>,
    missing: Vec<String>,
}

impl Light {
    /// Reads the light again if it is out of date, and says whether it was.
    fn refresh(&mut self, visit: &Visit) -> bool {
        if self.read.is_some() && !visit.about.light {
            return false;
        }
        self.missing.clear();
        self.read = match visit.hydra.light(&visit.prim.path) {
            Ok(mut light) => {
                for (color, space) in [
                    (&mut light.color, &light.color_space),
                    (&mut light.focus_tint, &light.focus_tint_space),
                ] {
                    self.missing.extend(color::make_linear(color, space).err());
                }
                self.missing
                    .extend(lights::missing(&light).into_iter().map(str::to_owned));
                Some(light)
            }
            Err(error) => {
                let what = format!("It cannot be read and is left out: {error}.");
                self.missing.push(what);
                None
            }
        };
        true
    }

    /// Makes something for each copy.
    fn each<Made>(
        &self,
        visit: &Visit,
        missing: &mut Vec<String>,
        make: impl Fn(String, &bridge::Light, DAffine3) -> Result<Made, &'static str>,
    ) -> Vec<(usize, Made)> {
        missing.extend(self.missing.iter().cloned());
        let Some(light) = &self.read else {
            return Vec::new();
        };
        let copies = visit
            .found
            .each(|path, to_world| make(path, light, to_world));
        copies.unwrap_or_else(|what| {
            missing.push(what);
            Vec::new()
        })
    }

    fn is(&self, what: fn(&bridge::Light) -> bool) -> bool {
        self.read.as_ref().is_some_and(what)
    }
}

impl<T: Target> Lamps<T> {
    /// `meters` is the length of the scene's unit.
    pub fn new(meters: f64) -> Self {
        Self {
            meters,
            lamps: HashMap::new(),
            domes: HashMap::new(),
            sky: None,
        }
    }

    /// Follows a change of a light with a place or a direction.
    pub fn refresh(
        &mut self,
        visit: &Visit,
        kind: Kind,
        missing: &mut Vec<String>,
        target: &mut T,
    ) -> Result<(), Error> {
        let known = self.lamps.remove(&visit.prim.path);
        let mut lamp = known.unwrap_or_else(|| Lamp {
            light: Light::default(),
            sent: Sent(BTreeMap::new()),
            instead: None,
        });
        lamp.light.refresh(visit);
        let copies = lamp.light.each(visit, missing, |_, light, to_world| {
            lights::placed(kind, light, to_world, self.meters)
        });
        if lamp.light.is(|light| !light.picture.is_empty()) {
            missing.push("It shines with a picture. It has one color instead.".to_owned());
        }
        // Copies can be stretched each in its own way, so one is named that really is.
        let mut instead = copies.iter();
        lamp.instead = instead.find_map(|(copy, (_, instead))| Some((*copy, (*instead)?)));
        let copies = copies.into_iter();
        let copies = copies.map(|(copy, (light, _))| (copy, target::Light::Lamp(light)));
        let sent = lamp.sent.send(copies.collect(), missing, target);
        // Also when it failed: this is how we know what is in the target.
        self.lamps.insert(visit.prim.path.clone(), lamp);
        sent
    }

    /// Follows a change of a light that shines from everywhere.
    pub fn refresh_dome(
        &mut self,
        visit: &Visit,
        pictures: &mut Pictures<T>,
        missing: &mut Vec<String>,
        target: &mut T,
    ) -> Result<(), Error> {
        let mut dome = self.domes.remove(&visit.prim.path).unwrap_or_default();
        let done = dome.follow(visit, pictures, missing, target);
        self.domes.insert(visit.prim.path.clone(), dome);
        done
    }

    /// Takes a dome out of sight, but keeps its picture, because people hide and show skies
    /// again and again.
    pub fn hide_dome(&mut self, path: &str, about: Topics, target: &mut T) -> Result<(), Error> {
        let Some(dome) = self.domes.get_mut(path) else {
            return Ok(());
        };
        if about.light {
            dome.light.read = None;
        }
        dome.copies.clear();
        dome.sent.clear(target)
    }

    pub fn remove(&mut self, path: &str, target: &mut T) -> Result<(), Error> {
        if let Some(lamp) = self.lamps.get_mut(path) {
            lamp.sent.clear(target)?;
            self.lamps.remove(path);
        }
        Ok(())
    }

    pub fn remove_dome(
        &mut self,
        path: &str,
        pictures: &mut Pictures<T>,
        target: &mut T,
    ) -> Result<(), Error> {
        if let Some(dome) = self.domes.get_mut(path) {
            dome.sent.clear(target)?;
            pictures.release(dome.shine.picture().as_slice());
            self.domes.remove(path);
        }
        Ok(())
    }

    /// Adds up all domes without a picture. By name, because the order makes a difference in
    /// the last digit.
    pub fn send_sky(&mut self, target: &mut T) -> Result<(), Error> {
        let mut domes: Vec<_> = self.domes().filter(|dome| !dome.has_picture()).collect();
        domes.sort_by(|a, b| a.path.cmp(&b.path));
        let light = domes.iter().map(|dome| dome.radiance).sum();
        let seen = domes.iter().filter(|dome| dome.seen_by_camera);
        // Where there is no dome, there is nothing.
        let backdrop = seen
            .map(|dome| dome.radiance)
            .reduce(|sum, more| sum + more);
        let sky = (light, backdrop);
        if self.sky != Some(sky) {
            target.set_sky(light, backdrop)?;
            self.sky = Some(sky);
        }
        Ok(())
    }

    /// Their pictures have the numbers that they have among all pictures.
    pub fn domes(&self) -> impl Iterator<Item = &DomeLight> {
        let domes = self.domes.values();
        domes.flat_map(|dome| dome.copies.iter().map(|(_, dome)| dome))
    }

    /// The pictures of all domes, also of hidden ones.
    #[cfg(test)]
    pub fn pictures(&self) -> Vec<usize> {
        let domes = self.domes.values();
        domes.filter_map(|dome| dome.shine.picture()).collect()
    }

    /// Whether the target has any copy of a light, however dark that is now.
    pub fn has(&self, path: &str) -> bool {
        let is_lamp = |lamp: &Lamp<T>| !lamp.sent.0.is_empty();
        let is_dome = |dome: &Dome<T>| !dome.copies.is_empty();
        self.lamps.get(path).is_some_and(is_lamp) || self.domes.get(path).is_some_and(is_dome)
    }

    /// A copy of a light that does not look the way it should, and what is shown instead.
    pub fn instead(&self, path: &str) -> Option<(usize, &'static str)> {
        self.lamps.get(path)?.instead
    }

    /// Every light with a place or a direction: where Hydra keeps it, the number of the
    /// copy and its name in the target.
    pub fn sent(&self) -> impl Iterator<Item = (&str, usize, T::Light)> {
        self.lamps.iter().flat_map(|(path, lamp)| {
            let sent = lamp.sent.0.iter();
            sent.map(|(&copy, &light)| (path.as_str(), copy, light))
        })
    }

    /// Takes everything away, as far as it is there.
    pub fn clear(&self, target: &mut T) -> Result<(), Error> {
        let lamps = self.lamps.values().map(|lamp| &lamp.sent);
        let domes = self.domes.values().map(|dome| &dome.sent);
        for light in lamps.chain(domes).flat_map(|sent| sent.0.values()) {
            if_there(target.remove_light(*light))?;
        }
        Ok(())
    }
}

impl<T: Target> Default for Dome<T> {
    fn default() -> Self {
        Self {
            light: Light::default(),
            shine: Shine::OneColor,
            missing: Vec::new(),
            copies: Vec::new(),
            sent: Sent(BTreeMap::new()),
        }
    }
}

impl Shine {
    fn picture(self) -> Option<usize> {
        match self {
            Self::Picture(picture) => Some(picture),
            Self::OneColor | Self::Nothing => None,
        }
    }
}

impl<T: Target> Dome<T> {
    fn follow(
        &mut self,
        visit: &Visit,
        pictures: &mut Pictures<T>,
        missing: &mut Vec<String>,
        target: &mut T,
    ) -> Result<(), Error> {
        if self.light.refresh(visit) {
            self.look_for_picture(pictures, target)?;
        }
        self.copies = self.light.each(visit, missing, lights::dome);
        missing.extend(self.missing.iter().cloned());
        if self.light.is(lights::has_beam) {
            missing.push("It is narrowed to a cone or focused, which is not shown.".to_owned());
        }
        let mut lights = Vec::new();
        match self.shine {
            Shine::OneColor => {}
            Shine::Picture(number) if let Some(picture) = pictures.id(number) => {
                let mut is_whole = true;
                for (copy, dome) in &mut self.copies {
                    dome.picture = Some(number);
                    let (to_world, is_only_turned) = lights::turn_of_sky(dome.to_world);
                    is_whole &= is_only_turned;
                    let light = target::Light::Sky {
                        picture,
                        to_world,
                        radiance: dome.radiance,
                        seen_by_camera: dome.seen_by_camera,
                    };
                    lights.push((*copy, light));
                }
                if !is_whole {
                    let what = "It is stretched or skewed. Its picture is only turned.";
                    missing.push(what.to_owned());
                }
            }
            Shine::Picture(_) | Shine::Nothing => self.copies.clear(),
        }
        self.sent.send(lights, missing, target)
    }

    fn look_for_picture(
        &mut self,
        pictures: &mut Pictures<T>,
        target: &mut T,
    ) -> Result<(), Error> {
        self.missing.clear();
        let mut shine = Shine::OneColor;
        if let Some(light) = &self.light.read
            && !light.picture.is_empty()
        {
            let mut finder = Finder::new(pictures, target);
            let found = match light.picture_format.as_str() {
                "" | "automatic" | "latlong" => {
                    let file = File {
                        path: light.picture.as_str().into(),
                        is_found: light.picture_is_found,
                        color_space: light.picture_space.as_str().into(),
                    };
                    // Without a word from the scene, the file has to know.
                    let colors = match light.picture_space.as_str() {
                        "" => Colors::Auto,
                        space => Colors::named(space),
                    };
                    finder.find(&file, colors, 3)
                }
                known @ ("mirroredBall" | "angular" | "cubeMapVerticalCross") => Err(format!(
                    "Its picture is laid out as `{known}`, which cannot be shown yet."
                )),
                other => Err(format!(
                    "Its picture is laid out as `{other}`, which is not known."
                )),
            };
            if let Some(error) = finder.failed {
                return Err(error);
            }
            self.missing = finder.missing;
            let nothing = |why| format!("{why} It gives no light.");
            self.missing.extend(found.err().map(nothing));
            let picture = finder.used.first().copied();
            shine = picture.map_or(Shine::Nothing, Shine::Picture);
        }
        // First the new one and then the old one, so that nothing is read twice.
        pictures.take(shine.picture().as_slice());
        pictures.release(self.shine.picture().as_slice());
        self.shine = shine;
        Ok(())
    }
}

impl<T: Target> Sent<T> {
    /// Changes the copies in the target to these.
    fn send(
        &mut self,
        copies: Vec<(usize, target::Light<T>)>,
        missing: &mut Vec<String>,
        target: &mut T,
    ) -> Result<(), Error> {
        let mut why_not = None;
        let stay: Vec<usize> = copies.iter().map(|(copy, _)| *copy).collect();
        for (copy, light) in copies {
            let answer = match self.0.get(&copy) {
                Some(&id) => target.set_light(id, light).map(|()| id),
                None => target.add_light(light),
            };
            match refused(answer)? {
                Ok(id) => {
                    self.0.insert(copy, id);
                }
                Err(why) => {
                    self.remove(copy, target)?;
                    why_not = Some(why);
                }
            }
        }
        missing.extend(why_not);
        let gone = self.0.keys().copied();
        let gone: Vec<_> = gone
            .filter(|copy| stay.binary_search(copy).is_err())
            .collect();
        for copy in gone {
            self.remove(copy, target)?;
        }
        Ok(())
    }

    fn clear(&mut self, target: &mut T) -> Result<(), Error> {
        self.send(Vec::new(), &mut Vec::new(), target)
    }

    fn remove(&mut self, copy: usize, target: &mut T) -> Result<(), Error> {
        if let Some(&id) = self.0.get(&copy) {
            target.remove_light(id)?;
            self.0.remove(&copy);
        }
        Ok(())
    }
}
