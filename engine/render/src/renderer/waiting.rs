use crate::gpu::{Gpu, storage_entries, uniform_entry};
use crate::picture::ROW_BYTES;
use crate::scene::Kind;

/// What the steps of a slice leave for each other. All pictures take turns with it.
#[derive(Debug)]
pub(super) struct Waiting {
    pub paths: wgpu::Buffer,
    pub hits: wgpu::Buffer,
    pub shadow_rays: wgpu::Buffer,
    /// What the paths find out for the guides, layers and masks of the picture.
    pub notes: wgpu::Buffer,
    /// What each path is in, and what the camera is in.
    pub insides: wgpu::Buffer,
    /// Where paths go below the skin of something.
    pub ways_below: wgpu::Buffer,
    /// Which paths take part in this round and in the next.
    pub round: wgpu::Buffer,
    /// How many workgroups that takes: `Workgroups` in `count.wgsl`.
    pub workgroups: wgpu::Buffer,
    /// Lets the steps that count write `workgroups`. The other steps must not hold a buffer
    /// that says how often they run.
    pub count: wgpu::BindGroup,
    pub room: Room,
}

/// What there is room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Room {
    pub paths: u32,
    /// How many rows of notes each path can have.
    pub rows: u32,
    /// Whether paths can remember what they are in.
    pub insides: bool,
    /// Whether they can go below the skin of things.
    pub skin: bool,
    /// Whether they can remember on what they start.
    pub starts: bool,
}

impl Room {
    /// Enough for either.
    pub fn or(self, other: Self) -> Self {
        Self {
            paths: self.paths.max(other.paths),
            rows: self.rows.max(other.rows),
            insides: self.insides || other.insides,
            skin: self.skin || other.skin,
            starts: self.starts || other.starts,
        }
    }
}

/// The sizes of `Path`, `Hit`, `ShadowRay`, `Insides`, `WayBelow`, `Start` and the beginning of
/// `Waiting` in the shaders.
const PATH: u64 = 64;
const HIT: u64 = 24;
const SHADOW_RAY: u64 = 48;
const INSIDES: u64 = 176;
const WAY_BELOW: u64 = 64;
const START: u64 = 8;
const ROUND: u64 = 36 + 4 * (6 + KINDS);

const KINDS: u64 = Kind::ALL.len() as u64;

/// Three numbers of workgroups, as the card wants them.
const THREE: u64 = 12;

impl Waiting {
    pub fn new(gpu: &Gpu, count_layout: &wgpu::BindGroupLayout, room: Room) -> Self {
        let buffer = |label, size, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | usage,
                mapped_at_creation: false,
            })
        };
        let paths = u64::from(room.paths);
        let none = wgpu::BufferUsages::empty();
        // They name paths: for this round, for the next, and for each kind. The last kind is for skin,
        // and the one before it is a cloud, which is nowhere if paths do not know what they are in.
        // What paths start on stands behind all of them.
        let kinds = match (room.skin || room.starts, room.insides) {
            (true, _) => KINDS,
            (false, true) => KINDS - 1,
            (false, false) => KINDS - 2,
        };
        let lists = (2 + kinds) * 4 + if room.starts { START } else { 0 };
        let size = (4 + KINDS) * THREE;
        let workgroups = buffer("workgroups", size, wgpu::BufferUsages::INDIRECT);
        Self {
            paths: buffer("waiting paths", PATH * paths, none),
            hits: buffer("waiting hits", HIT * paths, none),
            shadow_rays: buffer("waiting shadow rays", SHADOW_RAY * paths, none),
            notes: buffer(
                "waiting notes",
                ROW_BYTES * (u64::from(room.rows) * paths).max(1),
                none,
            ),
            insides: buffer(
                "waiting insides",
                INSIDES * if room.insides { paths + 1 } else { 1 },
                none,
            ),
            ways_below: buffer(
                "waiting ways below",
                WAY_BELOW * if room.skin { paths } else { 1 },
                none,
            ),
            round: buffer("round", ROUND + lists * paths, none),
            count: gpu.bind_group("count", count_layout, &[&workgroups]),
            workgroups,
            room,
        }
    }
}

/// What a step works on.
#[derive(Debug, Clone, Copy)]
pub(super) enum Visits {
    Once,
    /// Every path of the slice.
    Slice,
    /// The rays that the paths of this round follow. Threads take one after the other.
    Rays,
    /// Those from there to the lamps, in the same way.
    ShadowRays,
    /// The paths below the skin of something, once more in the same way.
    Below,
    /// Every one of the shadow rays, with a thread of its own.
    EachShadowRay,
    /// The paths of this round that have met a kind of material.
    Kind(Kind),
}

impl Visits {
    /// Starts the step that `pass` has been told about.
    pub fn dispatch(self, pass: &mut wgpu::ComputePass, waiting: &Waiting, slice: u32) {
        let place = match self {
            Self::Once => return pass.dispatch_workgroups(1, 1, 1),
            Self::Slice => return pass.dispatch_workgroups(slice.div_ceil(64), 1, 1),
            Self::Rays => 0,
            Self::ShadowRays => 1,
            Self::Below => 2,
            Self::EachShadowRay => 3,
            Self::Kind(kind) => 4 + kind as u64,
        };
        pass.dispatch_workgroups_indirect(&waiting.workgroups, place * THREE);
    }
}

/// Matches bind group 2 in `count.wgsl`.
pub(super) fn count_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("count"),
            entries: &storage_entries(0..1, false),
        })
}

/// Matches bind group 2 in `notes.wgsl` and `guides.wgsl`.
pub(super) fn guide_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let mut entries = vec![uniform_entry(0)];
    entries.extend(storage_entries(1..3, false));
    entries.extend(storage_entries(3..4, true));
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guides"),
            entries: &entries,
        })
}

/// Matches bind group 2 in `notes.wgsl` and `sort.wgsl`.
pub(super) fn sort_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let mut entries = vec![uniform_entry(0)];
    entries.extend(storage_entries(1..4, false));
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sort"),
            entries: &entries,
        })
}

/// Matches bind group 0 in `paths.wgsl`.
pub(super) fn path_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let mut entries = vec![uniform_entry(0), uniform_entry(1)];
    entries.extend(storage_entries(2..3, true));
    entries.extend(storage_entries(3..10, false));
    entries.extend(storage_entries(10..11, true));
    entries.extend(storage_entries(11..13, false));
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("paths"),
            entries: &entries,
        })
}
