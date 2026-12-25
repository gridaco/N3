//! Writes the steps of a network down for the card.
//!
//! The card has room for a few results at a time, and always the same room: with more of it, every
//! material would take longer. So the steps come in an order in which few results have to wait,
//! and when there are too many all the same, those that can be made again do not wait.

use std::cmp::Reverse;

use super::{Network, Setting, Step, Wire};
use crate::SceneError;

/// Matches `PLACES` in `network.wgsl`.
const PLACES: usize = 16;

/// More rows would keep the card busy for too long at once.
const MOST_ROWS: usize = 512;

/// The rows that `network.wgsl` runs.
#[derive(Debug)]
pub(in crate::scene) struct Rows {
    /// For all settings but the opacity.
    pub look: Vec<[u32; 4]>,
    /// For the opacity alone. Whoever asks whether something is in the way needs no more.
    pub holes: Vec<[u32; 4]>,
}

impl Network {
    /// For a network without mistakes. `number_of` knows the numbers of names.
    pub(in crate::scene) fn rows(
        &self,
        mut number_of: impl FnMut(&str) -> u32,
    ) -> Result<Rows, SceneError> {
        let is_opacity = |(setting, _): &&(Setting, Wire)| *setting == Setting::GeometryOpacity;
        let (holes, look): (Vec<_>, Vec<_>) = self.settings.iter().partition(is_opacity);
        Ok(Rows {
            look: self.rows_for(&look, &mut number_of)?,
            holes: self.rows_for(&holes, &mut number_of)?,
        })
    }

    /// The rows for some of the settings, without the steps that these do not need.
    fn rows_for(
        &self,
        settings: &[(Setting, Wire)],
        number_of: &mut impl FnMut(&str) -> u32,
    ) -> Result<Vec<[u32; 4]>, SceneError> {
        let sequence = self.sequence(settings);
        let mut places = Places::new(&self.steps, &sequence);
        let mut rows = Vec::new();
        for (now, &step) in sequence.iter().enumerate() {
            let mut inputs = [0; 4];
            for (input, wire) in inputs.iter_mut().zip(self.steps[step].inputs()) {
                let wire = wire.0 as usize;
                *input = match places.find(wire) {
                    Some(place) => place,
                    None => {
                        let place = places.take(wire, now)?;
                        rows.extend(self.steps[wire].rows([0; 4], place, &mut *number_of));
                        place
                    }
                };
            }
            // The card reads all inputs before it writes the result. So that can go to the place
            // of an input which nobody needs any more.
            let place = places.take(step, now + 1)?;
            rows.extend(self.steps[step].rows(inputs, place, &mut *number_of));
            for (setting, _) in settings.iter().filter(|(_, wire)| wire.0 as usize == step) {
                rows.push([(place as u32) << 16, 0, *setting as u32, 0]);
            }
        }
        if rows.len() > MOST_ROWS {
            return Err(SceneError::NetworkTooLarge);
        }
        Ok(rows)
    }

    /// The steps that these settings need. Each one comes shortly before its result is needed, and
    /// of the inputs of a step the one that takes the most room is first, while little else waits.
    fn sequence(&self, settings: &[(Setting, Wire)]) -> Vec<usize> {
        // How many results wait at a time until each step is done, if nobody else needs them.
        let mut room: Vec<usize> = Vec::with_capacity(self.steps.len());
        for step in &self.steps {
            let mut inputs = step.inputs();
            inputs.sort_by_key(|wire| Reverse((room[wire.0 as usize], wire.0)));
            inputs.dedup();
            let inputs = inputs.iter().enumerate();
            let most = inputs.map(|(waiting, wire)| waiting + room[wire.0 as usize]);
            room.push(most.max().unwrap_or(1));
        }

        let mut sequence = Vec::new();
        let mut is_done = vec![false; self.steps.len()];
        // The last one is next. It is done when it comes up again, after all of its inputs.
        let wanted = settings.iter().rev();
        let mut todo: Vec<_> = wanted.map(|(_, wire)| (wire.0 as usize, false)).collect();
        while let Some((step, has_inputs)) = todo.pop() {
            if is_done[step] {
                continue;
            }
            if has_inputs {
                is_done[step] = true;
                sequence.push(step);
                continue;
            }
            todo.push((step, true));
            let mut inputs = self.steps[step].inputs();
            inputs.sort_by_key(|wire| room[wire.0 as usize]);
            todo.extend(inputs.iter().map(|wire| (wire.0 as usize, false)));
        }
        sequence
    }
}

impl Step {
    /// What the card has to do, where it finds the inputs, and where the result goes.
    fn rows(
        &self,
        inputs: [usize; 4],
        place: usize,
        number_of: impl FnOnce(&str) -> u32,
    ) -> impl Iterator<Item = [u32; 4]> {
        let [order, small, large] = self.order(number_of);
        let [a, b, c, d] = inputs.map(|input| input as u32);
        let first = [
            order | (place as u32) << 8 | a << 16 | b << 24,
            c | d << 8 | small << 16,
            large,
            0,
        ];
        let numbers = self.numbers().iter();
        let numbers = numbers.map(|v| v.to_array().map(f32::to_bits));
        std::iter::once(first).chain(numbers)
    }
}

/// Which step's result is where on the card.
struct Places<'a> {
    steps: &'a [Step],
    /// When the result of each step is needed. A moment is a place in the sequence of the steps.
    needed: Vec<Vec<usize>>,
    kept: [Option<usize>; PLACES],
}

impl<'a> Places<'a> {
    fn new(steps: &'a [Step], sequence: &[usize]) -> Self {
        let mut needed = vec![Vec::new(); steps.len()];
        for (now, &step) in sequence.iter().enumerate() {
            for wire in steps[step].inputs() {
                needed[wire.0 as usize].push(now);
            }
        }
        Self {
            steps,
            needed,
            kept: [None; PLACES],
        }
    }

    fn find(&self, step: usize) -> Option<usize> {
        self.kept.iter().position(|kept| *kept == Some(step))
    }

    /// Finds a place for the result of a step that takes away nothing which is needed `now`.
    /// Best is one that nobody needs from now on. Otherwise a result goes that takes no inputs, so
    /// that it can be made again: the one that is not needed for the longest time.
    fn take(&mut self, step: usize, now: usize) -> Result<usize, SceneError> {
        let next = |place: usize| {
            let kept = self.kept[place]?;
            let needed = &self.needed[kept];
            let next = needed.get(needed.partition_point(|&moment| moment < now))?;
            Some((*next, self.steps[kept].inputs().is_empty()))
        };
        let place = (0..PLACES)
            .filter(|&place| next(place).is_none_or(|(next, takes_none)| takes_none && next > now))
            .min_by_key(|&place| next(place).map(|(next, _)| Reverse(next)))
            .ok_or(SceneError::NetworkTooLarge)?;
        self.kept[place] = Some(step);
        Ok(place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Binary;

    #[test]
    fn the_card_has_as_many_places() {
        let shader = include_str!("../../shaders/network.wgsl");
        assert!(shader.contains(&format!("const PLACES = {PLACES}u;")));
    }

    /// So nothing is made again more often than it has to be.
    #[test]
    fn what_is_needed_last_makes_room() {
        let mut network = Network::default();
        let count = 2 * PLACES;
        let numbers: Vec<Wire> = (0..count).map(|_| network.add(Step::value(1.0))).collect();
        let twice = numbers.iter().chain(&numbers).copied();
        let sum = twice.reduce(|a, b| network.add(Step::Binary(Binary::Add, a, b)));
        network.set(Setting::BaseColor, sum.unwrap());
        let rows = network.rows(|_| 0).unwrap().look.len();
        // One place is for the sum. The others keep numbers until the second time: those that came
        // first, and the very last one.
        let again = count - (PLACES - 1);
        let sums = 2 * count - 1;
        let setting = 1;
        assert_eq!(rows, 2 * (count + again) + sums + setting);
    }
}
