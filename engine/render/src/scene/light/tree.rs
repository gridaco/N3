//! A tree over all lights. Surfaces go down in it to choose a light by how much of it probably
//! arrives there. `light_tree.wgsl` says how they judge that.
//!
//! After "Importance Sampling of Many Lights with Adaptive Tree Splitting" by Conty Estevez and
//! Kulla (2018).

use std::f32::consts::{FRAC_PI_2, PI};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3, Vec3A};

use super::{Light, LightForm};
use crate::scene::tables::pack_direction;
use crate::trace::{Below, Cuboid, Tree};

/// So many branches start at one fork. The more there are, the better are the choices, and the
/// longer it takes to look at all of them. Matches `BRANCHES` in `light_tree.wgsl`.
const BRANCHES: usize = 4;

/// If a leaf lies deeper in the tree of boxes, one is taken that is less good, but flat.
const LEVELS: u32 = 32;

/// Matches `LightNode` in `scene.wgsl`.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(in crate::scene) struct LightNode {
    low: [f32; 3],
    light: f32,
    high: [f32; 3],
    axis: u32,
    turn_and_reach: u32,
    row: u32,
    after: u32,
    padding: u32,
}

/// Where light comes from, how much there is of it, and where it goes.
#[derive(Debug, Clone, Copy)]
pub(in crate::scene) struct Source {
    /// Of something infinitely far away: its direction, as a point.
    around: Cuboid,
    cone: Cone,
    /// What a surface gets that faces it. If it is somewhere, that is one from a meter away, as
    /// if all the light came from one point.
    light: f64,
    is_far: bool,
}

/// The directions that light takes. Of something infinitely far away: those where it is. Angles
/// are given by their cosines.
#[derive(Debug, Clone, Copy)]
struct Cone {
    axis: Vec3A,
    /// Nothing faces a direction farther away from the axis.
    turn: f32,
    /// No light leaves farther away from the axis.
    reach: f32,
}

impl Cone {
    const EVERYWHERE: Self = Self {
        axis: Vec3A::Z,
        turn: -1.0,
        reach: -1.0,
    };

    /// Light that goes no farther than so many radians away from an axis. Up to a quarter turn
    /// it may come from something flat, which gives less to the side.
    fn beam(axis: Vec3, cone: f32) -> Self {
        // What is flat gives nothing at all to those behind it, but the cosine of a quarter turn
        // is not quite zero in single precision.
        let reach = if cone == FRAC_PI_2 { 0.0 } else { cone.cos() };
        Self {
            axis: axis.normalize().into(),
            turn: (cone - FRAC_PI_2).max(0.0).cos(),
            reach,
        }
    }

    /// One around those of several sources. Its axis is closer to the brighter ones.
    fn around(sources: &[Source]) -> Self {
        let bright = sources.iter().filter(|source| source.light > 0.0);
        // What shines all around has no say.
        let weigh = |source: &Source| source.light as f32 * (1.0 + source.cone.turn);
        let sum: Vec3A = (bright.clone())
            .map(|source| weigh(source) * source.cone.axis)
            .sum();
        let Some(axis) = sum.try_normalize() else {
            return Self::EVERYWHERE;
        };
        let mut all = Self {
            axis,
            turn: 1.0,
            reach: 1.0,
        };
        for Source { cone, .. } in bright {
            let apart = axis.dot(cone.axis);
            // A ceiling full of lamps is flat, and rounding should not change that.
            let apart = if apart > 1.0 - 1e-6 { 1.0 } else { apart };
            all.turn = all.turn.min(cosine_of_sum(apart, cone.turn));
            all.reach = all.reach.min(cosine_of_sum(apart, cone.reach));
        }
        all
    }
}

/// Of two angles up to half a turn. If they are more than that together, it is -1.
fn cosine_of_sum(a: f32, b: f32) -> f32 {
    if a <= -b {
        return -1.0;
    }
    a * b - ((1.0 - a * a) * (1.0 - b * b)).max(0.0).sqrt()
}

/// Squares of much larger coordinates are not numbers any more.
const FARTHEST: Vec3A = Vec3A::splat(1e18);

impl Source {
    /// `origin` is the zero of the coordinates on the card.
    pub fn of(light: &Light, origin: DVec3) -> Self {
        const PI_64: f64 = std::f64::consts::PI;
        let brightness = light.radiance.as_dvec3().abs().element_sum() / 3.0;
        let area = |a: f32, b: f32| f64::from(a) * f64::from(b);
        let facing = |right: Vec3, up: Vec3| up.normalize().cross(right.normalize());
        // How large it looks, and the direction it faces if there is one.
        let (center, half, size, facing) = match light.form {
            LightForm::Rectangle { center, right, up } => {
                let half = 0.5 * (right.abs() + up.abs());
                let size = area(right.length(), up.length());
                (center, half, size, Some(facing(right, up)))
            }
            LightForm::Disk { center, right, up } => {
                let half = 0.5 * Vec3::from_array([0, 1, 2].map(|i| right[i].hypot(up[i])));
                let size = PI_64 / 4.0 * area(right.length(), up.length());
                (center, half, size, Some(facing(right, up)))
            }
            LightForm::Ball { center, radius } => (
                center,
                Vec3::splat(radius),
                PI_64 * area(radius, radius),
                None,
            ),
            LightForm::Tube {
                center,
                along,
                radius,
            } => {
                let axis = along.normalize();
                let round = (Vec3::ONE - axis * axis).max(Vec3::ZERO).map(f32::sqrt);
                let half = 0.5 * along.abs() + radius * round;
                (center, half, 2.0 * area(along.length(), radius), None)
            }
            LightForm::Sun { direction, angle } => {
                let sine = f64::from(0.5 * angle.min(PI)).sin();
                let light = brightness * PI_64 * sine * sine;
                return Self::far(-direction, 0.5 * angle, light);
            }
            LightForm::Dome { .. } => return Self::far(Vec3::Z, PI, brightness * PI_64),
        };
        let widest = if facing.is_some() { FRAC_PI_2 } else { PI };
        let cone = match (light.beam, facing) {
            (Some(beam), _) if beam.cone < widest => Cone::beam(beam.axis, beam.cone),
            (_, Some(facing)) => Cone::beam(facing, FRAC_PI_2),
            _ => Cone::EVERYWHERE,
        };
        let center = Vec3A::from((center - origin).as_vec3());
        // A ray may cross the light right at its edge.
        let half = Vec3A::from(half) + f32::EPSILON * center.abs().max_element();
        let corners = [center - half, center + half];
        Self {
            around: Cuboid::around(corners.map(|corner| corner.clamp(-FARTHEST, FARTHEST))),
            cone,
            light: brightness * size,
            is_far: false,
        }
    }

    /// Something infinitely far away, up to `turn` radians around a direction.
    fn far(direction: Vec3, turn: f32, light: f64) -> Self {
        let axis = direction.normalize().into();
        Self {
            around: Cuboid::around([axis]),
            cone: Cone {
                axis,
                turn: turn.cos(),
                reach: turn.cos(),
            },
            light,
            is_far: true,
        }
    }

    fn all_of(sources: &[Self]) -> Self {
        let around = sources.iter().map(|source| source.around);
        Self {
            around: around.fold(Cuboid::NOTHING, Cuboid::with),
            cone: Cone::around(sources),
            light: sources.iter().map(|source| source.light).sum(),
            is_far: sources.iter().any(|source| source.is_far),
        }
    }
}

/// The nodes are in the order in which somebody comes by who looks through every branch before
/// going on to the next one.
///
/// If something is infinitely far away, the first fork has one branch for all other lights.
#[derive(Debug, Default)]
pub(in crate::scene) struct LightTree {
    pub nodes: Vec<LightNode>,
    /// Which node is the leaf of each source.
    pub leaves: Vec<u32>,
    /// The first node of what is infinitely far away.
    pub first_far: u32,
}

impl LightTree {
    pub fn over(mut sources: Vec<Source>) -> Self {
        // Only the shares count. This way they fit into single precision.
        let brightest = (sources.iter()).fold(0.0, |most: f64, source| most.max(source.light));
        for source in &mut sources {
            if source.light > 0.0 {
                source.light = (source.light / brightest).max(1e-20);
            }
        }
        let mut tree = Self {
            nodes: Vec::with_capacity(2 * sources.len()),
            leaves: vec![0; sources.len()],
            first_far: 0,
        };
        let [near, far] = [false, true].map(|far| Branches::over(&sources, far));
        if let Some(near) = near {
            let most = if far.is_some() { 1 } else { BRANCHES };
            tree.grow_all(&near, most);
        }
        tree.first_far = tree.nodes.len() as u32;
        if let Some(far) = far {
            tree.grow_all(&far, BRANCHES - 1);
        }
        tree
    }

    /// Adds everything, as at most so many branches of the first fork.
    fn grow_all(&mut self, branches: &Branches, most: usize) {
        for &branch in &branches.fork(0, most) {
            self.grow(branches, branch);
        }
    }

    /// Adds a branch, and says what is on it altogether.
    fn grow(&mut self, branches: &Branches, branch: usize) -> Source {
        let at = self.nodes.len();
        self.nodes.push(LightNode::zeroed());
        let (all, row) = match branches.tree.below(branch) {
            Below::Item(item) => {
                let row = branches.rows[item as usize];
                self.leaves[row as usize] = at as u32;
                (branches.sources[row as usize], row)
            }
            Below::Nodes(_) => {
                let fork = branches.fork(branch, BRANCHES);
                let parts: Vec<Source> = (fork.iter())
                    .map(|&branch| self.grow(branches, branch))
                    .collect();
                (Source::all_of(&parts), 0)
            }
        };
        self.nodes[at] = LightNode {
            low: all.around.low.into(),
            light: all.light as f32,
            high: all.around.high.into(),
            axis: pack_direction(all.cone.axis.into()),
            turn_and_reach: rounded_down(all.cone.turn) | rounded_down(all.cone.reach) << 16,
            row,
            after: self.nodes.len() as u32,
            padding: 0,
        };
        all
    }
}

/// For WGSL's `unpack2x16snorm`. So no angle gets smaller.
fn rounded_down(cosine: f32) -> u32 {
    let steps = (cosine.clamp(-1.0, 1.0) * 32767.0).floor();
    u32::from(steps as i16 as u16)
}

/// Some of the sources in a tree of boxes, with two branches at every fork.
struct Branches<'a> {
    sources: &'a [Source],
    /// Which of them are in the tree.
    rows: Vec<u32>,
    tree: Tree,
    /// How much light there is below each node.
    light: Vec<f64>,
}

impl<'a> Branches<'a> {
    fn over(sources: &'a [Source], far: bool) -> Option<Self> {
        let rows = (0..sources.len()).filter(|&row| sources[row].is_far == far);
        let rows: Vec<u32> = rows.map(|row| row as u32).collect();
        if rows.is_empty() {
            return None;
        }
        let source = |item: u32| &sources[rows[item as usize] as usize];
        let boxes: Vec<_> = (0..rows.len() as u32)
            .map(|item| source(item).around)
            .collect();
        let tree = Tree::over_objects(&boxes, LEVELS);
        let mut light = vec![0.0; tree.nodes.len()];
        for node in (0..light.len()).rev() {
            light[node] = match tree.below(node) {
                Below::Item(item) => source(item).light,
                Below::Nodes([one, two]) => light[one] + light[two],
            };
        }
        Some(Self {
            sources,
            rows,
            tree,
            light,
        })
    }

    /// The nodes that take the place of one of them, at most so many. The large bright ones
    /// are divided first.
    fn fork(&self, node: usize, most: usize) -> Vec<usize> {
        let mut fork = vec![node];
        while fork.len() < most {
            let weigh =
                |node: usize| self.light[node] * f64::from(self.tree.nodes[node].cuboid().size());
            let divided = (0..fork.len())
                .filter_map(|place| match self.tree.below(fork[place]) {
                    Below::Nodes(nodes) => Some((place, nodes)),
                    Below::Item(_) => None,
                })
                .max_by(|a, b| weigh(fork[a.0]).total_cmp(&weigh(fork[b.0])));
            let Some((place, [one, two])) = divided else {
                break;
            };
            fork[place] = one;
            fork.insert(place + 1, two);
        }
        fork
    }
}

#[cfg(test)]
mod tests {
    use glam::{dvec3, vec3};

    use super::*;

    fn ball(center: DVec3, radius: f32, radiance: f32) -> Light {
        Light {
            form: LightForm::Ball { center, radius },
            radiance: Vec3::splat(radiance),
            beam: None,
            seen_by_camera: true,
        }
    }

    fn sun(direction: Vec3, angle: f32) -> Light {
        Light {
            form: LightForm::Sun { direction, angle },
            ..ball(DVec3::ZERO, 1.0, 1.0)
        }
    }

    fn over(lights: &[Light]) -> LightTree {
        let sources = lights.iter().map(|light| Source::of(light, DVec3::ZERO));
        LightTree::over(sources.collect())
    }

    /// Every light has one leaf, and every node knows what is on its branch. Returns how many
    /// forks there are at most on the way to a light.
    fn check(tree: &LightTree) -> usize {
        let mut times = vec![0; tree.leaves.len()];
        let mut most = 0;
        let mut todo = vec![(0, tree.nodes.len(), 1)];
        while let Some((first, end, forks)) = todo.pop() {
            most = most.max(forks);
            let (mut at, mut branches) = (first, 0);
            while at < end {
                let node = &tree.nodes[at];
                let after = node.after as usize;
                assert!(at < after && after <= end, "a branch without an end");
                if after == at + 1 {
                    times[node.row as usize] += 1;
                    assert_eq!(tree.leaves[node.row as usize] as usize, at);
                } else {
                    todo.push((at + 1, after, forks + 1));
                }
                let leaves =
                    (at..after).filter(|&leaf| tree.nodes[leaf].after as usize == leaf + 1);
                let mut light = 0.0;
                for leaf in leaves.map(|leaf| &tree.nodes[leaf]) {
                    light += leaf.light;
                    let [low, high] = [leaf.low, leaf.high].map(Vec3::from);
                    let is_inside = low.cmpge(node.low.into()) & high.cmple(node.high.into());
                    assert!(is_inside.all(), "a light outside of its box");
                }
                assert!((light - node.light).abs() <= 1e-3 * light, "lost light");
                branches += 1;
                at = after;
            }
            assert!(branches <= BRANCHES, "{branches} branches at one fork");
        }
        assert!(times.iter().all(|&times| times == 1), "lost lights");
        most
    }

    #[test]
    fn every_light_has_one_leaf() {
        let lamp = |i: u32| {
            let at = f64::from(i);
            let center = 10.0 * dvec3((at * 1.3).sin(), (at * 2.1).sin(), (at * 0.7).sin());
            ball(center, 0.1, (i % 5) as f32)
        };
        for count in [0, 1, 2, 4, 5, 100, 3000] {
            for suns in [0, 1, 3, 4, 50] {
                let suns = (0..suns).map(|i| sun(vec3(1.0, -1.0, i as f32), 0.1));
                let lights: Vec<Light> = (0..count).map(lamp).chain(suns).collect();
                let tree = over(&lights);
                check(&tree);
                let is_far = |light: &Light| matches!(light.form, LightForm::Sun { .. });
                for (light, &leaf) in lights.iter().zip(&tree.leaves) {
                    assert_eq!(leaf >= tree.first_far, is_far(light));
                }
            }
        }
    }

    /// No thread on the card may be busy for too long.
    #[test]
    fn no_lights_make_a_tall_tree() {
        const COUNT: usize = 10_000;
        let numbers = || (0..COUNT).map(|i| i as f64);
        let heap = numbers().map(|_| ball(DVec3::ONE, 0.1, 1.0));
        let row = numbers().map(|i| ball(dvec3(i, 0.0, 0.0), 0.1, 1.0));
        // Each is inside the next.
        let shells = numbers().map(|i| ball(DVec3::ZERO, 1.0 + i as f32, 1.0));
        let growing = numbers().map(|i| ball(dvec3(1e-3 * i * i, 0.0, 0.0), 0.1, 1.0));
        let dust = numbers().map(|i| {
            let is_huge = i == 0.0;
            ball(
                1e-3 * dvec3(i, i % 7.0, i % 11.0),
                if is_huge { 1e6 } else { 1e-4 },
                1.0,
            )
        });
        let suns = numbers().map(|_| sun(Vec3::NEG_Y, 0.01));
        let cases: [(&str, Vec<Light>); 6] = [
            ("heap", heap.collect()),
            ("row", row.collect()),
            ("shells", shells.collect()),
            ("growing", growing.collect()),
            ("dust", dust.collect()),
            ("suns", suns.collect()),
        ];
        for (name, lights) in cases {
            let forks = check(&over(&lights));
            // Seven would be enough, with four branches each.
            assert!(forks <= 16, "{name}: {forks} forks");
        }
    }

    #[test]
    fn a_cone_around_cones_holds_all_of_their_directions() {
        let turned = |i: u32| vec3((i as f32 * 1.7).sin(), 1.0, (i as f32 * 2.9).cos());
        let beam = |i: u32| Source {
            cone: Cone::beam(turned(i), 0.1 + 0.4 * (i % 4) as f32),
            ..Source::of(&ball(DVec3::ZERO, 1.0, 1.0 + i as f32), DVec3::ZERO)
        };
        for first in 0..50 {
            let sources: Vec<Source> = (first..first + 4).map(beam).collect();
            let all = Cone::around(&sources);
            for Source { cone, .. } in &sources {
                let apart = all.axis.dot(cone.axis).clamp(-1.0, 1.0).acos();
                assert!(all.turn.acos() > apart + cone.turn.acos() - 1e-3);
                assert!(all.reach.acos() > apart + cone.reach.acos() - 1e-3);
            }
            assert!(all.reach > -1.0, "holds everything, whatever it is");
        }
        // Lamps in one ceiling stay as flat as each of them.
        let flat = |i: u32| Source {
            cone: Cone::beam(vec3(0.3, -0.8, 0.1), FRAC_PI_2),
            ..beam(i)
        };
        let ceiling = Cone::around(&[0, 1, 2, 3].map(flat));
        assert_eq!((ceiling.turn, ceiling.reach >= 0.0), (1.0, true));
    }
}
