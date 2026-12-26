use std::collections::BTreeMap;

use super::material::WayThrough;

/// Who sees an object, what it is in front of, and in which layer it is shown. An ordinary object
/// has the default: everybody sees it, it is in front of what is farther away, and it belongs to
/// the scene. As long as all objects have it, roles take no time at all. A scene in which some rays
/// do not meet everything takes a few percent longer to draw, and one with different orders about a
/// sixth.
///
/// ```
/// use n3_render::{Layer, Rays, Role};
///
/// // Hides behind the camera's back: it throws shadows and shows in mirrors.
/// let unseen = Role {
///     seen_by: Rays::all() - Rays::CAMERA,
///     ..Default::default()
/// };
/// // A drawing on a wall, without a gap between them. With `Material::unlit` it looks as it was
/// // drawn, and it does not light the room.
/// let drawing = Role {
///     seen_by: Rays::all() - Rays::MATTE,
///     order: 1,
///     layer: Layer::Artwork,
/// };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Role {
    /// The rays that meet the object. For all others it is not there.
    ///
    /// Something that glows lights whoever sees it. Surfaces look for it like for a lamp, as long
    /// as [`Rays::MATTE`], [`Rays::MIRROR`] and [`Rays::GLASS`] all meet it. Otherwise its light
    /// only comes with rays that happen to meet it, and takes many more samples to look smooth.
    pub seen_by: Rays,
    /// Of surfaces that are in the same place, the one with the greatest order is in front, from
    /// both sides. So flat things can lie on top of each other without a gap, and what has holes
    /// or is only partly there shows the next one below. They do not throw shadows on each other,
    /// and neither do they shine on each other: each is lit as if it was alone.
    ///
    /// With the same order, it is up to rounding which one is in front. Everything that rounding
    /// could move into the same place counts as being there: a few micrometers when all numbers
    /// are of the size of a room, and more the larger they are.
    ///
    /// The more there are in one place, the longer a ray takes to go through them, and with [more
    /// than about 60](crate::OpenPbr::geometry_opacity) it does not get to the end.
    ///
    /// What lets light through needs no order, like a glass that touches a table, or a drink that
    /// touches the glass. If all of them have the same one, light leaves one thing before it meets
    /// the next. With another order, light that has gone through glass only meets what is in the same
    /// place if that is in front of the glass.
    pub order: i32,
    /// Only matters for pictures that [keep layers](crate::Picture::keep_layers).
    pub layer: Layer,
}

/// A part of a picture. Both parts together are the whole picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Layer {
    /// Everything that the other one does not have.
    #[default]
    Scene,
    /// The light that artwork gives off by itself, where the camera sees it: right away or
    /// through holes, but not through glass or in a mirror.
    ///
    /// Drawings have their final colors already. In a layer of their own they stay out of what a
    /// host does to the light of a scene to make it fit on a screen. What they mirror, if anything,
    /// is light of the scene.
    Artwork,
}

impl Default for Role {
    fn default() -> Self {
        Self {
            seen_by: Rays::all(),
            order: 0,
            layer: Layer::Scene,
        }
    }
}

bitflags::bitflags! {
    /// Rays that look for objects, by where they come from. A ray that goes through a hole, or
    /// through something that is only partly there, stays what it is.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Rays: u8 {
        // The numbers are those in `roles.wgsl`.
        /// From the camera.
        const CAMERA = 1;
        /// From matte surfaces, which gather light from all sides. When they do not see an object
        /// that throws shadows, it is black for them.
        const MATTE = 2;
        /// From everything that shines, polished or rough: what is seen in mirrors.
        const MIRROR = 4;
        /// What is seen through glass.
        const GLASS = 8;
        /// From surfaces to lamps and the sky. An object that they do not meet throws no shadow.
        const SHADOW = 16;
    }
}

impl Role {
    /// Whether some rays do not meet it.
    fn is_unseen(&self) -> bool {
        !self.seen_by.contains(Rays::all())
    }

    /// Whether every ray that leaves a surface meets it.
    pub(super) fn is_seen_from_surfaces(&self) -> bool {
        self.seen_by
            .contains(Rays::MATTE | Rays::MIRROR | Rays::GLASS)
    }

    /// All but the order, as `roles.wgsl` reads it, together with some number about the object. A
    /// scene has room for fewer than 2²⁶ objects, so there is always room for one that counts them.
    pub(super) fn word_with(&self, number: u32) -> u32 {
        let seen_by: u32 = (self.seen_by & Rays::all()).bits().into();
        let is_artwork = u32::from(self.layer == Layer::Artwork);
        seen_by | is_artwork << 5 | number << 6
    }
}

/// What a scene knows about the roles of all its objects.
#[derive(Debug, Default)]
pub(super) struct Roles {
    /// How many objects have each order.
    orders: BTreeMap<i32, usize>,
    /// How many of them some rays do not meet.
    unseen: usize,
}

impl Roles {
    pub fn add(&mut self, role: &Role) {
        *self.orders.entry(role.order).or_default() += 1;
        self.unseen += usize::from(role.is_unseen());
    }

    pub fn remove(&mut self, role: &Role) {
        let objects = self.orders.get_mut(&role.order);
        let objects = objects.expect("some object had it");
        *objects -= 1;
        if *objects == 0 {
            self.orders.remove(&role.order);
        }
        self.unseen -= usize::from(role.is_unseen());
    }

    /// Whether some rays do not meet everything.
    pub fn hide_something(&self) -> bool {
        self.unseen > 0
    }

    /// Whether something is in front of something else because of its order.
    pub fn have_orders(&self) -> bool {
        self.orders.len() > 1
    }

    pub fn ranks(&self) -> Ranks {
        Ranks(self.orders.keys().rev().copied().collect())
    }
}

/// The orders that the objects of a scene have, the greatest first. The place in this list takes
/// fewer bits than the order itself, and says the same.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Ranks(Vec<i32>);

impl Ranks {
    /// There is no room for more. Nobody needs 16 million orders, and from there on, all are the
    /// same.
    const LAST: usize = (1 << 24) - 1;

    /// What the search has to know about an object with this role.
    pub fn word(&self, role: &Role, way: WayThrough) -> u32 {
        let rank = self.0.partition_point(|greater| *greater > role.order);
        role.word_with(way as u32 | (rank.min(Self::LAST) as u32) << 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_order(order: i32) -> Role {
        Role {
            order,
            ..Default::default()
        }
    }

    fn with_orders(all: impl IntoIterator<Item = i32>) -> Roles {
        let mut roles = Roles::default();
        all.into_iter()
            .for_each(|order| roles.add(&with_order(order)));
        roles
    }

    #[test]
    fn the_greatest_order_has_the_first_rank() {
        let ranks = with_orders([3, i32::MIN, 3, 0, i32::MAX, -7]).ranks();
        let known = [(i32::MAX, 0), (3, 1), (0, 2), (-7, 3), (i32::MIN, 4)];
        for (order, rank) in known {
            let role = Role {
                seen_by: Rays::CAMERA | Rays::SHADOW,
                order,
                layer: Layer::Artwork,
            };
            let word = ranks.word(&role, WayThrough::Sheet);
            assert_eq!(word, 1 | 16 | 32 | 2 << 6 | rank << 8, "{order}");
        }
    }

    #[test]
    fn orders_matter_as_long_as_objects_have_different_ones() {
        let mut roles = with_orders([5, 5]);
        assert!(!roles.have_orders());
        roles.add(&with_order(-2));
        roles.add(&with_order(-2));
        roles.remove(&with_order(-2));
        assert!(roles.have_orders());
        roles.remove(&with_order(-2));
        assert!(!roles.have_orders());
        roles.remove(&with_order(5));
        roles.remove(&with_order(5));
        assert!(!roles.have_orders());
    }

    #[test]
    fn rays_have_to_ask_as_long_as_something_is_unseen() {
        let unseen = |rays: Rays| Role {
            seen_by: rays,
            ..Default::default()
        };
        let mut roles = with_orders([0, 1]);
        assert!(!roles.hide_something());
        for rays in [Rays::empty(), Rays::all() - Rays::GLASS] {
            roles.add(&unseen(rays));
        }
        roles.remove(&unseen(Rays::empty()));
        assert!(roles.hide_something());
        roles.remove(&unseen(Rays::all() - Rays::GLASS));
        assert!(!roles.hide_something());
    }

    /// Bits that mean nothing must not change the layer and the rank.
    #[test]
    fn unknown_rays_do_not_count() {
        let role = Role {
            seen_by: Rays::from_bits_retain(0xff),
            ..Default::default()
        };
        let ranks = with_orders([0]).ranks();
        assert_eq!(ranks.word(&role, WayThrough::Closed), 31);
    }
}
