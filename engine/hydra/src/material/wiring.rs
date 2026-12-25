//! Puts steps together. What is known beforehand is worked out at once, what would change
//! nothing is left out, and equal steps are made once.

use std::sync::Arc;

use glam::{Vec3, Vec4, vec4};
use n3_render::{Binary, Unary};

use super::steps::{Act, Step, Wire};

/// One to four numbers, known beforehand or made by a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Numbers {
    /// How many there are. A single one is in all four places that a step has. In any other
    /// case the places after the last one hold no meaning.
    count: usize,
    origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Origin {
    Known(Vec4),
    Step(Wire),
}

impl Numbers {
    /// From one to four of them.
    pub fn new(numbers: &[f32]) -> Self {
        let mut four = Vec4::ZERO;
        for (i, &number) in numbers.iter().enumerate() {
            four[i] = number;
        }
        Self::known(four, numbers.len())
    }

    pub fn one(number: f32) -> Self {
        Self::new(&[number])
    }

    pub fn three(numbers: Vec3) -> Self {
        Self::new(&numbers.to_array())
    }

    fn known(numbers: Vec4, count: usize) -> Self {
        let [x, y, z, w] = usable(numbers).to_array();
        // Always the same where they have no meaning, so that equal numbers are equal.
        let numbers = match count {
            1 => Vec4::splat(x),
            2 => vec4(x, y, 0.0, 1.0),
            3 => vec4(x, y, z, 1.0),
            _ => vec4(x, y, z, w),
        };
        Self {
            count,
            origin: Origin::Known(numbers),
        }
    }

    pub fn count(self) -> usize {
        self.count
    }

    pub fn as_known(self) -> Option<Vec4> {
        match self.origin {
            Origin::Known(numbers) => Some(numbers),
            Origin::Step(_) => None,
        }
    }

    /// The first one, if it is known.
    pub fn as_number(self) -> Option<f32> {
        self.as_known().map(|numbers| numbers.x)
    }

    /// Whether all of them are known to be this.
    pub fn is(self, number: f32) -> bool {
        let same = |numbers: Vec4| {
            numbers.to_array()[..self.count]
                .iter()
                .all(|n| *n == number)
        };
        self.as_known().is_some_and(same)
    }
}

/// The renderer refuses larger numbers, and those that are none.
const LARGEST: f32 = 1e12;

fn usable(numbers: Vec4) -> Vec4 {
    let numbers = numbers.to_array();
    Vec4::from_array(numbers.map(|n| {
        if n.is_nan() {
            0.0
        } else {
            n.clamp(-LARGEST, LARGEST)
        }
    }))
}

/// The steps so far.
#[derive(Debug, Default)]
pub struct Wiring {
    steps: Vec<Step>,
}

impl Wiring {
    /// Something that only the shape or a picture can tell.
    pub fn read(&mut self, act: Act, from: &[Numbers], count: usize) -> Numbers {
        let read = self.put(act, from, 4);
        // Whoever has only one number has it everywhere, but a shape can have more under
        // the same name, and a picture leaves the other places empty.
        if count == 1 {
            self.pick(read, &[0])
        } else {
            Numbers { count, ..read }
        }
    }

    /// Works on each of the numbers.
    pub fn unary(&mut self, unary: Unary, a: Numbers) -> Numbers {
        self.put(Act::Unary(unary), &[a], a.count)
    }

    /// Works on each pair of numbers. A single one is paired with all of the others.
    pub fn binary(&mut self, binary: Binary, a: Numbers, b: Numbers) -> Numbers {
        self.put(Act::Binary(binary), &[a, b], a.count.max(b.count))
    }

    pub fn add(&mut self, a: Numbers, b: Numbers) -> Numbers {
        self.binary(Binary::Add, a, b)
    }

    pub fn subtract(&mut self, a: Numbers, b: Numbers) -> Numbers {
        self.binary(Binary::Subtract, a, b)
    }

    pub fn multiply(&mut self, a: Numbers, b: Numbers) -> Numbers {
        self.binary(Binary::Multiply, a, b)
    }

    pub fn divide(&mut self, a: Numbers, b: Numbers) -> Numbers {
        self.binary(Binary::Divide, a, b)
    }

    /// What is missing to one.
    pub fn rest(&mut self, a: Numbers) -> Numbers {
        self.subtract(Numbers::one(1.0), a)
    }

    /// `a * by + plus`, for numbers that are known.
    pub fn scale(&mut self, a: Numbers, by: Vec4, plus: Vec4) -> Numbers {
        let known = |numbers| Numbers::known(numbers, a.count);
        // For up to three numbers this is one row less than two steps with their numbers.
        if a.as_known().is_none()
            && (2..4).contains(&a.count)
            && !known(by).is(1.0)
            && !known(plus).is(0.0)
        {
            let row = |i: usize| {
                let mut row = Vec4::ZERO;
                row[i] = by[i];
                row.w = plus[i];
                row
            };
            return self.put(Act::Transform([row(0), row(1), row(2)]), &[a], a.count);
        }
        let scaled = self.multiply(a, known(by));
        self.add(scaled, known(plus))
    }

    /// `from` where `share` is 0, and `to` where it is 1.
    pub fn mix(&mut self, from: Numbers, to: Numbers, share: Numbers) -> Numbers {
        let count = from.count.max(to.count).max(share.count);
        self.put(Act::Mix, &[from, to, share], count)
    }

    /// `then` where `this` is larger than `that`, and `otherwise` elsewhere.
    pub fn choose(
        &mut self,
        this: Numbers,
        that: Numbers,
        then: Numbers,
        otherwise: Numbers,
    ) -> Numbers {
        let count = then.count.max(otherwise.count);
        self.put(Act::Choose, &[this, that, then, otherwise], count)
    }

    /// `then` where the two are equal, and `otherwise` elsewhere.
    pub fn choose_equal(
        &mut self,
        this: Numbers,
        that: Numbers,
        then: Numbers,
        otherwise: Numbers,
    ) -> Numbers {
        let not_larger = self.choose(this, that, otherwise, then);
        self.choose(that, this, otherwise, not_larger)
    }

    /// The numbers at these places.
    pub fn pick(&mut self, a: Numbers, places: &[usize]) -> Numbers {
        let count = places.len();
        let last = places[count - 1];
        let mut four = [last as u8; 4];
        for (four, place) in four.iter_mut().zip(places) {
            *four = *place as u8;
        }
        self.put(Act::Pick(four), &[a], count)
    }

    /// Two to four single numbers next to each other.
    pub fn combine(&mut self, single: &[Numbers]) -> Numbers {
        let mut four = [single[single.len() - 1]; 4];
        four[..single.len()].copy_from_slice(single);
        self.put(Act::Combine, &four, single.len())
    }

    /// More numbers behind others.
    pub fn append(&mut self, a: Numbers, b: Numbers) -> Numbers {
        let single: Vec<Numbers> = (0..a.count + b.count)
            .map(|i| match i.checked_sub(a.count) {
                None => self.pick(a, &[i]),
                Some(i) => self.pick(b, &[i]),
            })
            .collect();
        self.combine(&single)
    }

    /// Each row, multiplied with three numbers and a 1.
    pub fn transform(&mut self, a: Numbers, rows: [Vec4; 3]) -> Numbers {
        self.put(Act::Transform(rows.map(usable)), &[a], a.count)
    }

    /// The sum of all products.
    pub fn dot(&mut self, a: Numbers, b: Numbers) -> Numbers {
        match a.count.max(b.count) {
            1 => self.multiply(a, b),
            2 => {
                let a = self.flat(a);
                self.put(Act::Binary(Binary::Dot), &[a, b], 1)
            }
            3 => self.put(Act::Binary(Binary::Dot), &[a, b], 1),
            _ => {
                let three = self.put(Act::Binary(Binary::Dot), &[a, b], 1);
                let products = self.multiply(a, b);
                let fourth = self.pick(products, &[3]);
                self.add(three, fourth)
            }
        }
    }

    pub fn length(&mut self, a: Numbers) -> Numbers {
        match a.count {
            1 => self.unary(Unary::Absolute, a),
            2 => {
                let a = self.flat(a);
                self.put(Act::Unary(Unary::Length), &[a], 1)
            }
            3 => self.put(Act::Unary(Unary::Length), &[a], 1),
            _ => {
                let square = self.dot(a, a);
                self.unary(Unary::SquareRoot, square)
            }
        }
    }

    pub fn normalize(&mut self, a: Numbers) -> Numbers {
        match a.count {
            2 => {
                let flat = self.flat(a);
                self.put(Act::Unary(Unary::Normalize), &[flat], 2)
            }
            3 => self.unary(Unary::Normalize, a),
            _ => {
                let length = self.length(a);
                self.divide(a, length)
            }
        }
    }

    pub fn cross(&mut self, a: Numbers, b: Numbers) -> Numbers {
        self.put(Act::Binary(Binary::Cross), &[a, b], 3)
    }

    /// Three numbers and this one behind them.
    pub fn with_fourth(&mut self, three: Numbers, fourth: Numbers) -> Numbers {
        let only_fourth = Numbers::new(&[0.0, 0.0, 0.0, 1.0]);
        self.put(Act::Mix, &[three, fourth, only_fourth], 4)
    }

    /// Two numbers with a zero behind them.
    pub fn flat(&mut self, a: Numbers) -> Numbers {
        debug_assert_eq!(a.count, 2);
        let first_two = Numbers::new(&[1.0, 1.0, 0.0]);
        self.put(Act::Binary(Binary::Multiply), &[a, first_two], 3)
    }

    /// The step that makes these numbers.
    pub fn wire(&mut self, a: Numbers) -> Wire {
        match a.origin {
            Origin::Step(wire) => wire,
            Origin::Known(numbers) => self.step(Step {
                act: Act::Value(numbers),
                inputs: Vec::new(),
            }),
        }
    }

    fn put(&mut self, act: Act, inputs: &[Numbers], count: usize) -> Numbers {
        let known: Option<Vec<Vec4>> = inputs.iter().map(|input| input.as_known()).collect();
        if let Some(result) = known.and_then(|known| act.result(&known)) {
            return Numbers::known(result, count);
        }
        if let Some(simpler) = self.simpler(&act, inputs, count) {
            return simpler;
        }
        let inputs = inputs.iter().map(|&input| self.wire(input)).collect();
        Numbers {
            count,
            origin: Origin::Step(self.step(Step { act, inputs })),
        }
    }

    fn step(&mut self, step: Step) -> Wire {
        let known = self.steps.iter().position(|known| *known == step);
        let place = known.unwrap_or_else(|| {
            self.steps.push(step);
            self.steps.len() - 1
        });
        Wire(place as u32)
    }

    /// The same result with fewer steps. Nodes in files often do nothing, such as a scale
    /// of one, and those in MaterialX' library are written for compilers that see that.
    fn simpler(&mut self, act: &Act, inputs: &[Numbers], count: usize) -> Option<Numbers> {
        let same = |a: Numbers| Some(Numbers { count, ..a });
        let zero = Some(Numbers::known(Vec4::ZERO, count));
        match (act, inputs) {
            (Act::Binary(Binary::Add), &[a, b]) if a.is(0.0) => same(b),
            (Act::Binary(Binary::Add | Binary::Subtract), &[a, b]) if b.is(0.0) => same(a),
            (Act::Binary(Binary::Multiply), &[a, b]) if a.is(0.0) || b.is(0.0) => zero,
            (Act::Binary(Binary::Multiply), &[a, b]) if a.is(1.0) => same(b),
            (Act::Binary(Binary::Multiply), &[a, b]) if b.is(1.0) => same(a),
            (Act::Binary(Binary::Divide | Binary::Power), &[a, b]) if b.is(1.0) => same(a),
            (Act::Mix, &[from, to, share]) if share.is(0.0) || from == to => same(from),
            (Act::Mix, &[_, to, share]) if share.is(1.0) => same(to),
            (Act::Choose, &[_, _, then, otherwise]) if then == otherwise => same(then),
            (Act::Pick(places), &[a]) => self.simpler_pick(*places, a, count),
            (Act::Combine, _) => self.simpler_combine(inputs, count),
            (Act::Transform(rows), &[a]) => self.simpler_transform(rows, a, count),
            _ => None,
        }
    }

    fn step_of(&self, a: Numbers) -> Option<&Step> {
        match a.origin {
            Origin::Step(wire) => Some(&self.steps[wire.0 as usize]),
            Origin::Known(_) => None,
        }
    }

    fn simpler_pick(&mut self, places: [u8; 4], a: Numbers, count: usize) -> Option<Numbers> {
        let made_by = |origin| Some(Numbers { count, origin });
        if a.count == 1 || places[..count] == [0, 1, 2, 3][..count] && count > 1 {
            return made_by(a.origin);
        }
        let step = self.step_of(a)?;
        let is_single = places[..count].iter().all(|&place| place == places[0]);
        match step.act {
            Act::Pick(earlier) => {
                let first = Numbers {
                    count: 4,
                    origin: Origin::Step(step.inputs[0]),
                };
                let places = places.map(|place| earlier[place as usize]);
                Some(self.put(Act::Pick(places), &[first], count))
            }
            // What was combined are single numbers, which are in all places.
            Act::Combine if is_single => {
                let wire = step.inputs[places[0] as usize];
                match self.steps[wire.0 as usize].act {
                    Act::Value(numbers) => Some(Numbers::known(numbers, count)),
                    _ => made_by(Origin::Step(wire)),
                }
            }
            _ => None,
        }
    }

    /// Whatever was taken apart and is put together again.
    fn simpler_combine(&mut self, single: &[Numbers], count: usize) -> Option<Numbers> {
        let origin = single[0].origin;
        if single[..count].iter().all(|one| one.origin == origin) {
            return Some(Numbers { count, origin });
        }
        let mut places = [0; 4];
        let mut from = None;
        for (place, &one) in places.iter_mut().zip(&single[..count]) {
            let step = self.step_of(one)?;
            let Act::Pick(earlier) = step.act else {
                return None;
            };
            if *from.get_or_insert(step.inputs[0]) != step.inputs[0] {
                return None;
            }
            *place = earlier[0];
        }
        let last = places[count - 1];
        places[count..].fill(last);
        let whole = Numbers {
            count: 4,
            origin: Origin::Step(from?),
        };
        Some(self.put(Act::Pick(places), &[whole], count))
    }

    fn simpler_transform(&mut self, rows: &[Vec4; 3], a: Numbers, count: usize) -> Option<Numbers> {
        if *rows == [Vec4::X, Vec4::Y, Vec4::Z] {
            return Some(Numbers { count, ..a });
        }
        // Two numbers have nothing third that a row could count with.
        let step = self.step_of(a)?;
        let Act::Transform(first) = step.act else {
            return None;
        };
        let before = Numbers {
            count: a.count,
            origin: Origin::Step(step.inputs[0]),
        };
        let both = rows.map(|row| {
            let sum = row.x * first[0] + row.y * first[1] + row.z * first[2];
            sum + Vec4::W * row.w
        });
        Some(self.put(Act::Transform(both.map(usable)), &[before], count))
    }

    /// What the shape calls the places at which the first picture behind these numbers is
    /// read.
    pub fn places_behind(&self, a: Numbers) -> Option<Arc<str>> {
        let picture = self.search(self.step_of(a)?, |step| match step.act {
            Act::Picture { .. } => Some(step.inputs[0]),
            _ => None,
        })?;
        self.search(&self.steps[picture.0 as usize], |step| match &step.act {
            Act::Named { name, .. } => Some(name.clone()),
            _ => None,
        })
    }

    /// The first answer from a step or those before it.
    fn search<T>(&self, step: &Step, found: impl Fn(&Step) -> Option<T>) -> Option<T> {
        // Many steps can need the same one, which has nothing new to say the second time.
        let mut is_known = vec![false; self.steps.len()];
        let mut todo = vec![step];
        while let Some(step) = todo.pop() {
            let answer = found(step);
            if answer.is_some() {
                return answer;
            }
            for input in step.inputs.iter().rev() {
                let place = input.0 as usize;
                if !std::mem::replace(&mut is_known[place], true) {
                    todo.push(&self.steps[place]);
                }
            }
        }
        None
    }

    /// Only the steps that `wanted` need, and where these are among them.
    pub fn finish(self, wanted: &[Wire]) -> (Vec<Step>, Vec<Wire>) {
        let mut is_needed = vec![false; self.steps.len()];
        for wire in wanted {
            is_needed[wire.0 as usize] = true;
        }
        for (i, step) in self.steps.iter().enumerate().rev() {
            if is_needed[i] {
                for input in &step.inputs {
                    is_needed[input.0 as usize] = true;
                }
            }
        }
        let mut place = 0;
        let places: Vec<Wire> = is_needed
            .iter()
            .map(|&is_needed| {
                place += u32::from(is_needed);
                Wire(place.saturating_sub(1))
            })
            .collect();
        let moved = |wire: &Wire| places[wire.0 as usize];
        let steps = self.steps.iter().zip(&is_needed);
        let needed = steps.filter(|(_, is_needed)| **is_needed);
        let steps = needed.map(|(step, _)| Step {
            act: step.act.clone(),
            inputs: step.inputs.iter().map(moved).collect(),
        });
        (steps.collect(), wanted.iter().map(moved).collect())
    }
}

#[cfg(test)]
mod tests {
    use n3_render::Space;

    use super::*;
    use crate::material::testing::{World, make};

    /// Something with this many numbers that only the shape knows.
    fn named(wiring: &mut Wiring, name: &str, count: usize) -> Numbers {
        let act = Act::Named {
            name: name.into(),
            count,
            otherwise: Vec4::ZERO,
        };
        wiring.read(act, &[], count)
    }

    /// How many steps are left, and what they make where `a` is (1, 2, 3, 4), `b` is
    /// (5, 6, 7, 8), and `x` is 9.
    #[track_caller]
    fn check(count: usize, expected: &[f32], build: impl Fn(&mut Wiring) -> Numbers) {
        let mut wiring = Wiring::default();
        let result = build(&mut wiring);
        assert_eq!(result.count(), expected.len());
        let wire = wiring.wire(result);
        let (steps, wires) = wiring.finish(&[wire]);
        let world = World {
            named: vec![
                ("a".into(), vec4(1.0, 2.0, 3.0, 4.0)),
                ("b".into(), vec4(5.0, 6.0, 7.0, 8.0)),
                ("x".into(), Vec4::splat(9.0)),
            ],
            ..Default::default()
        };
        let found = make(&steps, &world)[wires[0].0 as usize];
        let found = &found.to_array()[..expected.len()];
        for (found, expected) in found.iter().zip(expected) {
            assert!((found - expected).abs() < 1e-5, "{found} in {steps:?}");
        }
        assert_eq!(steps.len(), count, "{steps:?}");
    }

    #[test]
    fn what_is_known_needs_no_steps() {
        let mut wiring = Wiring::default();
        let a = wiring.add(Numbers::one(1.0), Numbers::three(Vec3::X));
        assert_eq!(a, Numbers::new(&[2.0, 1.0, 1.0]));
        let b = wiring.dot(a, a);
        assert_eq!(b.as_number(), Some(6.0));
        assert!(wiring.steps.is_empty());
    }

    #[test]
    fn known_numbers_are_ones_that_the_renderer_takes() {
        let mut wiring = Wiring::default();
        let huge = wiring.unary(Unary::Exponential, Numbers::one(1000.0));
        assert_eq!(huge.as_number(), Some(1e12));
        assert_eq!(Numbers::one(f32::NAN).as_number(), Some(0.0));
    }

    #[test]
    fn equal_steps_are_made_once() {
        check(3, &[4.0, 8.0, 12.0], |w| {
            let (a, again) = (named(w, "a", 3), named(w, "a", 3));
            let sums = [w.add(a, again), w.add(again, a)];
            w.add(sums[0], sums[1])
        });
    }

    #[test]
    fn what_changes_nothing_is_left_out() {
        let (zero, one) = (Numbers::one(0.0), Numbers::one(1.0));
        check(1, &[1.0, 2.0, 3.0], |w| {
            let a = named(w, "a", 3);
            let a = w.add(zero, a);
            let a = w.subtract(a, zero);
            let a = w.multiply(a, one);
            let a = w.multiply(one, a);
            let a = w.divide(a, one);
            let a = w.scale(a, Vec4::ONE, Vec4::ZERO);
            let b = named(w, "b", 3);
            let a = w.mix(a, b, zero);
            let a = w.mix(b, a, one);
            let a = w.choose(b, one, a, a);
            w.transform(a, [Vec4::X, Vec4::Y, Vec4::Z])
        });
        check(1, &[0.0; 3], |w| {
            let a = named(w, "a", 3);
            w.multiply(a, zero)
        });
    }

    /// Each step needs the one before it twice, so there are more ways through them than anybody
    /// could go.
    #[test]
    fn steps_are_searched_once() {
        let mut wiring = Wiring::default();
        let mut last = named(&mut wiring, "a", 2);
        for _ in 0..100 {
            let bent = wiring.unary(Unary::Sine, last);
            last = wiring.add(bent, last);
        }
        assert_eq!(wiring.places_behind(last), None);
    }

    #[test]
    fn single_numbers_go_with_all_others() {
        check(4, &[9.0, 18.0, 27.0], |w| {
            let (x, a) = (named(w, "x", 1), named(w, "a", 3));
            w.multiply(x, a)
        });
    }

    #[test]
    fn what_was_taken_apart_can_be_put_together() {
        // The same as before.
        check(1, &[1.0, 2.0, 3.0], |w| {
            let a = named(w, "a", 3);
            let single = [0, 1, 2].map(|i| w.pick(a, &[i]));
            w.combine(&single)
        });
        // In another order.
        check(2, &[4.0, 2.0, 1.0], |w| {
            let a = named(w, "a", 4);
            let single = [3, 1, 0].map(|i| w.pick(a, &[i]));
            w.combine(&single)
        });
        // One of what was put together.
        check(2, &[9.0], |w| {
            let (x, a) = (named(w, "x", 1), named(w, "a", 1));
            let both = w.combine(&[a, x, Numbers::one(3.0)]);
            w.pick(both, &[1])
        });
        check(1, &[3.0], |w| {
            let a = named(w, "a", 1);
            let both = w.combine(&[a, a, Numbers::one(3.0)]);
            w.pick(both, &[2])
        });
        check(6, &[1.0, 2.0, 9.0], |w| {
            let (a, x) = (named(w, "a", 2), named(w, "x", 1));
            w.append(a, x)
        });
    }

    #[test]
    fn transforms_after_each_other_are_one() {
        let half = vec4(0.5, 0.5, 0.5, 0.0);
        check(2, &[3.0, 5.0, 7.0], |w| {
            let a = named(w, "a", 3);
            // (1, 2, 3) * 2 + 2, half of that, and twice as much plus one, less two.
            let a = w.scale(a, Vec4::splat(2.0), Vec4::splat(2.0));
            let a = w.transform(a, [Vec4::X, Vec4::Y, Vec4::Z].map(|row| row * half));
            w.scale(a, Vec4::splat(2.0), Vec4::splat(-1.0))
        });
    }

    #[test]
    fn only_as_many_numbers_count_as_there_are() {
        check(5, &[17.0], |w| {
            let (a, b) = (named(w, "a", 2), named(w, "b", 2));
            w.dot(a, b)
        });
        check(4, &[5.0f32.sqrt()], |w| {
            let a = named(w, "a", 2);
            w.length(a)
        });
        check(6, &[70.0], |w| {
            let (a, b) = (named(w, "a", 4), named(w, "b", 4));
            w.dot(a, b)
        });
        let length = 30.0f32.sqrt();
        check(
            7,
            &[1.0 / length, 2.0 / length, 3.0 / length, 4.0 / length],
            |w| {
                let a = named(w, "a", 4);
                w.normalize(a)
            },
        );
    }

    #[test]
    fn the_steps_of_the_shape_stay() {
        let mut wiring = Wiring::default();
        let place = wiring.read(Act::Position(Space::Shape), &[], 3);
        assert_eq!(place.as_known(), None);
        assert_eq!(wiring.steps.len(), 1);
    }
}
