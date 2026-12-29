//! Control polygons from the composed stage at the displayed time.
//! A triangle cut is useful for filling a polygon. Its edges are never source edges.

use glam::Vec3;

use super::{Error, Stage};
use crate::mesh::Cut;

#[derive(Debug)]
pub struct SourceMesh {
    /// The actual prim, which may be inside the prototype of a point instancer.
    pub prim: String,
    /// The instance path of the surface, including the copy number if any.
    pub path: String,
    /// Authored point-instancer ID, or its index if there are no IDs.
    pub copy_id: Option<i64>,
    /// In the mesh's own space and authored order. Use the evaluated object transform
    /// to get meters with Y up, also for a particular copy of a prototype.
    pub points: Vec<Vec3>,
    /// One loop per authored face. Holes and degenerate loops are empty.
    pub faces: Vec<Vec<u32>>,
    pub smoothing: String,
    /// Only for filling. Each triangle names its source face.
    pub fill: Vec<(u32, [u32; 3])>,
}

impl SourceMesh {
    /// A point number is only meaningful in the same copy with the same topology.
    pub fn corresponds(&self, other: &Self) -> bool {
        self.path == other.path
            && self.prim == other.prim
            && self.copy_id == other.copy_id
            && self.points.len() == other.points.len()
            && self.faces == other.faces
    }
}

impl Stage {
    /// Whether the transient session layer has no opinions.
    pub fn session_empty(&self) -> bool {
        self.stage.session_empty()
    }

    /// Read the source of a surface named by [`crate::Follower::path`]. Nothing
    /// is inferred from render triangles. Unmatched or deformed meshes say why.
    pub fn source_mesh(&self, path: &str) -> Result<SourceMesh, Error> {
        let bad = |what: &str| Error::Read {
            reason: format!("{path}: {what}"),
        };
        let (root, copy, inside) = if let Some((root, tail)) = path.split_once('[') {
            let (entry, inside) = tail
                .split_once(']')
                .ok_or_else(|| bad("missing instance index"))?;
            let copy = entry
                .parse::<u32>()
                .map_err(|_| bad("invalid instance index"))?;
            if inside.contains(['[', ']']) {
                return Err(bad("nested point instancers cannot be matched reliably"));
            }
            let inside = if inside.is_empty() {
                inside
            } else {
                inside
                    .strip_prefix('/')
                    .ok_or_else(|| bad("invalid instance child"))?
            };
            if inside.split('/').any(|name| name == "..") {
                return Err(bad("outside the prototype"));
            }
            (root, i64::from(copy), inside)
        } else {
            (path, -1, "")
        };
        let original = self
            .stage
            .source_mesh(root, copy, inside)
            .map_err(|err| bad(&err.to_string()))?;
        let points: Vec<Vec3> = original
            .points
            .as_chunks::<3>()
            .0
            .iter()
            .copied()
            .map(Vec3::from_array)
            .collect();
        let mesh = original.mesh;
        let cut = Cut::new(&mesh, &points).map_err(|why| bad(&why))?;
        if cut.triangles.is_empty() {
            return Err(bad("there are no usable source polygons"));
        }
        let mut indices = mesh.corners.into_iter().map(|id| id as u32);
        let mut faces: Vec<Vec<u32>> = mesh
            .counts
            .into_iter()
            .map(|count| {
                let mut corners: Vec<_> = indices.by_ref().take(count as usize).collect();
                if corners.len() < 3 {
                    corners.clear();
                }
                corners
            })
            .collect();
        for id in mesh.holes {
            faces[id as usize].clear();
        }
        Ok(SourceMesh {
            prim: original.prim,
            path: path.to_owned(),
            copy_id: (copy >= 0).then_some(original.copy_id),
            points,
            faces,
            smoothing: mesh.smoothing,
            fill: cut.faces.into_iter().zip(cut.triangles).collect(),
        })
    }
}
