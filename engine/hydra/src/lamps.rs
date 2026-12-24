//! Lights and all their copies, on the way from Hydra to a target.

use std::collections::{BTreeMap, HashMap};

use glam::{DAffine3, Vec3};
use n3_render::{self as render, Error};

use crate::bridge;
use crate::lights::Kind;
use crate::scene::DomeLight;
use crate::target::{Target, if_there, refused};
use crate::things::Visit;
use crate::{color, lights};

/// Everything that is only a light, by where Hydra keeps it.
pub struct Lamps<T: Target> {
    /// The length of the scene's unit.
    meters: f64,
    /// Those with a place or a direction.
    lamps: HashMap<String, Lamp<T>>,
    /// Those that shine from everywhere.
    domes: HashMap<String, Dome>,
    /// All domes together, as the target has them.
    sky: Option<[Vec3; 2]>,
}

struct Lamp<T: Target> {
    light: Light,
    /// By the numbers of the copies.
    sent: BTreeMap<usize, T::Light>,
    /// The first copy that does not look the way it should, and what is shown instead.
    instead: Option<(usize, &'static str)>,
}

#[derive(Default)]
struct Dome {
    light: Light,
    copies: Vec<(usize, DomeLight)>,
}

/// A light as Hydra describes it, with linear colors.
#[derive(Default)]
struct Light {
    /// `None` when it was not read, or cannot be.
    read: Option<bridge::Light>,
    missing: Vec<String>,
}

impl Light {
    /// Reads the light again if it is out of date, and makes something for each copy.
    fn refresh<Made>(
        &mut self,
        visit: &Visit,
        missing: &mut Vec<String>,
        make: impl Fn(String, &bridge::Light, DAffine3) -> Result<Made, &'static str>,
    ) -> Vec<(usize, Made)> {
        if self.read.is_none() || visit.about.light {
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
        }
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
            sent: BTreeMap::new(),
            instead: None,
        });
        let copies = lamp.light.refresh(visit, missing, |_, light, to_world| {
            lights::placed(kind, light, to_world, self.meters)
        });
        // Copies can be stretched each in its own way, so one is named that really is.
        let mut instead = copies.iter();
        lamp.instead = instead.find_map(|(copy, (_, instead))| Some((*copy, (*instead)?)));
        let copies = copies.into_iter().map(|(copy, (light, _))| (copy, light));
        let sent = lamp.send(copies.collect(), missing, target);
        // Also when it failed: this is how we know what is in the target.
        self.lamps.insert(visit.prim.path.clone(), lamp);
        sent
    }

    /// Follows a change of a light that shines from everywhere.
    pub fn refresh_dome(&mut self, visit: &Visit, missing: &mut Vec<String>) {
        let dome = self.domes.entry(visit.prim.path.clone()).or_default();
        dome.copies = dome.light.refresh(visit, missing, lights::dome);
        if dome.light.read.as_ref().is_some_and(lights::has_beam) {
            missing.push("It is narrowed to a cone or focused, which is not shown.".to_owned());
        }
    }

    pub fn remove(&mut self, path: &str, target: &mut T) -> Result<(), Error> {
        if let Some(lamp) = self.lamps.get_mut(path) {
            lamp.send(Vec::new(), &mut Vec::new(), target)?;
            self.lamps.remove(path);
        }
        Ok(())
    }

    pub fn remove_dome(&mut self, path: &str) {
        self.domes.remove(path);
    }

    /// Adds up all domes. By name, because the order makes a difference in the last digit.
    pub fn send_sky(&mut self, target: &mut T) -> Result<(), Error> {
        let mut domes: Vec<_> = self.domes().collect();
        domes.sort_by(|a, b| a.path.cmp(&b.path));
        let seen = |dome: &&DomeLight| dome.seen_by_camera;
        let sum =
            |domes: &mut dyn Iterator<Item = &&DomeLight>| domes.map(|dome| dome.radiance).sum();
        let sky = [
            sum(&mut domes.iter()),
            sum(&mut domes.iter().filter(|dome| seen(dome))),
        ];
        if self.sky != Some(sky) {
            target.set_sky(sky[0], sky[1])?;
            self.sky = Some(sky);
        }
        Ok(())
    }

    pub fn domes(&self) -> impl Iterator<Item = &DomeLight> {
        let domes = self.domes.values();
        domes.flat_map(|dome| dome.copies.iter().map(|(_, dome)| dome))
    }

    /// A copy of a light that does not look the way it should, and what is shown instead.
    pub fn instead(&self, path: &str) -> Option<(usize, &'static str)> {
        self.lamps.get(path)?.instead
    }

    /// Every light with a place or a direction: where Hydra keeps it, the number of the
    /// copy and its name in the target.
    pub fn sent(&self) -> impl Iterator<Item = (&str, usize, T::Light)> {
        self.lamps.iter().flat_map(|(path, lamp)| {
            let sent = lamp.sent.iter();
            sent.map(|(&copy, &light)| (path.as_str(), copy, light))
        })
    }

    /// Takes everything away, as far as it is there.
    pub fn clear(&self, target: &mut T) -> Result<(), Error> {
        for (.., light) in self.sent() {
            if_there(target.remove_light(light))?;
        }
        Ok(())
    }
}

impl<T: Target> Lamp<T> {
    /// Changes the copies in the target to these.
    fn send(
        &mut self,
        copies: Vec<(usize, render::Light)>,
        missing: &mut Vec<String>,
        target: &mut T,
    ) -> Result<(), Error> {
        let mut why_not = None;
        let stay: Vec<usize> = copies.iter().map(|(copy, _)| *copy).collect();
        for (copy, light) in copies {
            let answer = match self.sent.get(&copy) {
                Some(&id) => target.set_light(id, light).map(|()| id),
                None => target.add_light(light),
            };
            match refused(answer)? {
                Ok(id) => {
                    self.sent.insert(copy, id);
                }
                Err(why) => {
                    self.remove(copy, target)?;
                    why_not = Some(why);
                }
            }
        }
        missing.extend(why_not);
        let gone = self.sent.keys().copied();
        let gone: Vec<_> = gone
            .filter(|copy| stay.binary_search(copy).is_err())
            .collect();
        for copy in gone {
            self.remove(copy, target)?;
        }
        Ok(())
    }

    fn remove(&mut self, copy: usize, target: &mut T) -> Result<(), Error> {
        if let Some(&id) = self.sent.get(&copy) {
            target.remove_light(id)?;
            self.sent.remove(&copy);
        }
        Ok(())
    }
}
