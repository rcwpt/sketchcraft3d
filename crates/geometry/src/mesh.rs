use crate::math::{Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// A polygonal face referencing vertex indices in counter-clockwise order
/// when seen from outside the solid.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub v: Vec<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<Face>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshReport {
    pub vertices: usize,
    pub faces: usize,
    pub triangles: usize,
    pub edges: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub degenerate_faces: usize,
    pub connected_components: usize,
    pub watertight: bool,
    pub area: f32,
    pub volume: f32,
}

impl Face {
    pub fn new(v: Vec<u32>) -> Self {
        Self { v }
    }
    pub fn is_tri(&self) -> bool {
        self.v.len() == 3
    }
    pub fn is_quad(&self) -> bool {
        self.v.len() == 4
    }
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    pub fn add_vertex(&mut self, p: Vec3) -> u32 {
        self.vertices.push(p);
        (self.vertices.len() - 1) as u32
    }

    pub fn add_face(&mut self, idx: Vec<u32>) {
        if idx.len() >= 3 {
            self.faces.push(Face::new(idx));
        }
    }

    /// Newell's method: robust polygon normal even when not perfectly planar.
    pub fn face_normal(&self, face: usize) -> Vec3 {
        let f = match self.faces.get(face) {
            Some(f) => f,
            None => return Vec3::Y,
        };
        let n = f.v.len();
        if n < 3 {
            return Vec3::Y;
        }
        let mut nx = 0.0f32;
        let mut ny = 0.0f32;
        let mut nz = 0.0f32;
        for i in 0..n {
            let a = self.vertices[f.v[i] as usize];
            let b = self.vertices[f.v[(i + 1) % n] as usize];
            nx += (a.y - b.y) * (a.z + b.z);
            ny += (a.z - b.z) * (a.x + b.x);
            nz += (a.x - b.x) * (a.y + b.y);
        }
        Vec3::new(nx, ny, nz).normalized()
    }

    pub fn face_centroid(&self, face: usize) -> Vec3 {
        let f = &self.faces[face];
        let mut c = Vec3::ZERO;
        for &i in &f.v {
            c += self.vertices[i as usize];
        }
        c / (f.v.len() as f32)
    }

    pub fn face_area(&self, face: usize) -> f32 {
        let f = &self.faces[face];
        if f.v.len() < 3 {
            return 0.0;
        }
        let p0 = self.vertices[f.v[0] as usize];
        let mut acc = 0.0f32;
        for i in 1..(f.v.len() - 1) {
            let a = self.vertices[f.v[i] as usize] - p0;
            let b = self.vertices[f.v[i + 1] as usize] - p0;
            acc += a.cross(b).length() * 0.5;
        }
        acc
    }

    /// Triangulate one face using ear clipping on the dominant projection plane.
    /// Returns triangles as triples of vertex indices with the face's winding.
    pub fn triangulate_face(&self, face: usize) -> Vec<[u32; 3]> {
        let f = &self.faces[face];
        let n = f.v.len();
        if n < 3 {
            return Vec::new();
        }
        if n == 3 {
            return vec![[f.v[0], f.v[1], f.v[2]]];
        }
        if n == 4 {
            // Split along the shorter diagonal to keep quads well shaped.
            let p0 = self.vertices[f.v[0] as usize];
            let p1 = self.vertices[f.v[1] as usize];
            let p2 = self.vertices[f.v[2] as usize];
            let p3 = self.vertices[f.v[3] as usize];
            if p0.distance(p2) <= p1.distance(p3) {
                return vec![[f.v[0], f.v[1], f.v[2]], [f.v[0], f.v[2], f.v[3]]];
            } else {
                return vec![[f.v[1], f.v[2], f.v[3]], [f.v[1], f.v[3], f.v[0]]];
            }
        }
        let normal = self.face_normal(face);
        let ax = normal.x.abs();
        let ay = normal.y.abs();
        let az = normal.z.abs();
        let pts: Vec<Vec2> = f
            .v
            .iter()
            .map(|&i| {
                let p = self.vertices[i as usize];
                if ay >= ax && ay >= az {
                    Vec2::new(p.x, p.z)
                } else if az >= ax {
                    Vec2::new(p.x, p.y)
                } else {
                    Vec2::new(p.z, p.y)
                }
            })
            .collect();
        let mut order: Vec<usize> = (0..n).collect();
        let mut area2 = 0.0f32;
        for i in 0..n {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            area2 += a.cross(b);
        }
        // Ear clipping works in a counter-clockwise 2D polygon. When the
        // projected order is reversed, flip each emitted triangle back so its
        // winding still matches the 3D face normal.
        let reversed = area2 < 0.0;
        if reversed {
            order.reverse();
        }
        let mut out: Vec<[u32; 3]> = Vec::new();
        let mut guard = 0usize;
        while order.len() > 3 && guard < 10_000 {
            guard += 1;
            let m = order.len();
            let mut ear_found = false;
            for i in 0..m {
                let ia = order[(i + m - 1) % m];
                let ib = order[i];
                let ic = order[(i + 1) % m];
                let a = pts[ia];
                let b = pts[ib];
                let c = pts[ic];
                let cross = b.sub(a).cross(c.sub(b));
                if cross <= 1e-9 {
                    continue;
                }
                let mut contains = false;
                for &ip in &order {
                    if ip == ia || ip == ib || ip == ic {
                        continue;
                    }
                    if point_in_tri(pts[ip], a, b, c) {
                        contains = true;
                        break;
                    }
                }
                if contains {
                    continue;
                }
                if reversed {
                    out.push([f.v[ia], f.v[ic], f.v[ib]]);
                } else {
                    out.push([f.v[ia], f.v[ib], f.v[ic]]);
                }
                order.remove(i);
                ear_found = true;
                break;
            }
            if !ear_found {
                break;
            }
        }
        if order.len() == 3 {
            let t = [f.v[order[0]], f.v[order[1]], f.v[order[2]]];
            out.push(if reversed { [t[0], t[2], t[1]] } else { t });
        } else if out.is_empty() {
            for i in 1..(n - 1) {
                out.push([f.v[0], f.v[i], f.v[i + 1]]);
            }
        } else {
            // Fan the remaining polygon from its first vertex.
            for i in 1..(order.len() - 1) {
                let t = [f.v[order[0]], f.v[order[i]], f.v[order[i + 1]]];
                out.push(if reversed { [t[0], t[2], t[1]] } else { t });
            }
        }
        out
    }

    /// All triangles with the source face index.
    pub fn triangles_with_faces(&self) -> Vec<(usize, [Vec3; 3])> {
        let mut out = Vec::new();
        for fi in 0..self.faces.len() {
            for t in self.triangulate_face(fi) {
                out.push((
                    fi,
                    [
                        self.vertices[t[0] as usize],
                        self.vertices[t[1] as usize],
                        self.vertices[t[2] as usize],
                    ],
                ));
            }
        }
        out
    }

    pub fn triangles(&self) -> Vec<[Vec3; 3]> {
        self.triangles_with_faces().into_iter().map(|(_, t)| t).collect()
    }

    /// Interleaved position + normal vertex data for GPU rendering (flat shaded).
    pub fn render_vertices(&self) -> (Vec<f32>, Vec<u32>) {
        let mut verts: Vec<f32> = Vec::with_capacity(self.faces.len() * 24);
        let mut idx: Vec<u32> = Vec::with_capacity(self.faces.len() * 6);
        for fi in 0..self.faces.len() {
            let n = self.face_normal(fi);
            for t in self.triangulate_face(fi) {
                let base = (verts.len() / 6) as u32;
                for k in 0..3 {
                    let p = self.vertices[t[k] as usize];
                    verts.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z]);
                }
                idx.extend_from_slice(&[base, base + 1, base + 2]);
            }
        }
        (verts, idx)
    }

    /// Unique undirected edges as pairs of points, for wireframe rendering.
    pub fn edge_segments(&self) -> Vec<(Vec3, Vec3)> {
        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        let mut out = Vec::new();
        for f in &self.faces {
            let n = f.v.len();
            for i in 0..n {
                let a = f.v[i];
                let b = f.v[(i + 1) % n];
                let key = if a < b { (a, b) } else { (b, a) };
                if seen.insert(key) {
                    out.push((self.vertices[key.0 as usize], self.vertices[key.1 as usize]));
                }
            }
        }
        out
    }

    pub fn transformed(&self, m: &Mat4) -> Mesh {
        Mesh {
            vertices: self.vertices.iter().map(|&p| m.transform_point(p)).collect(),
            faces: self.faces.clone(),
        }
    }

    pub fn translate(&mut self, d: Vec3) {
        for v in &mut self.vertices {
            *v += d;
        }
    }

    pub fn append(&mut self, other: &Mesh) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        for f in &other.faces {
            self.faces.push(Face {
                v: f.v.iter().map(|&i| i + base).collect(),
            });
        }
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        if self.vertices.is_empty() {
            return None;
        }
        let mut lo = self.vertices[0];
        let mut hi = self.vertices[0];
        for v in &self.vertices[1..] {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        Some((lo, hi))
    }

    /// Signed volume of a closed mesh, positive when faces point outward.
    pub fn signed_volume(&self) -> f32 {
        let mut vol = 0.0f32;
        for [a, b, c] in self.triangles() {
            vol += a.dot(b.cross(c));
        }
        vol / 6.0
    }

    /// Flip every face winding (used when a closed mesh is inside-out).
    pub fn reverse_faces(&mut self) {
        for f in &mut self.faces {
            f.v.reverse();
        }
    }

    /// Orient a closed mesh so its faces point outward.
    pub fn orient_outward(&mut self) {
        if self.signed_volume() < 0.0 {
            self.reverse_faces();
        }
    }
}

fn point_in_tri(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let d1 = b.sub(a).cross(p.sub(a));
    let d2 = c.sub(b).cross(p.sub(b));
    let d3 = a.sub(c).cross(p.sub(c));
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives;

    #[test]
    fn box_has_six_faces_and_positive_volume() {
        let m = primitives::box_mesh(2.0, 3.0, 4.0);
        assert_eq!(m.faces.len(), 6);
        let vol = m.signed_volume();
        assert!((vol - 24.0).abs() < 1e-3, "volume {}", vol);
        let (v, i) = m.render_vertices();
        assert_eq!(v.len() % 6, 0);
        assert_eq!(i.len() % 3, 0);
    }

    #[test]
    fn cylinder_and_sphere_are_closed() {
        for m in [
            primitives::cylinder_mesh(1.0, 2.0, 24),
            primitives::sphere_mesh(2.0, 24, 16),
            primitives::cone_mesh(1.0, 2.0, 24),
            primitives::torus_mesh(3.0, 1.0, 24, 12),
            primitives::pyramid_mesh(2.0, 2.0),
        ] {
            let rep = m.report();
            assert!(rep.watertight, "expected closed mesh: {:?}", rep);
            assert_eq!(rep.boundary_edges, 0);
            assert!(rep.volume > 0.0, "volume {:?}", rep);
        }
    }

    #[test]
    fn concave_ngon_triangulates_to_area_preserving_triangles() {
        // L-shaped polygon in the XZ plane.
        let mut m = Mesh::new();
        for (x, z) in [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0)] {
            m.add_vertex(Vec3::new(x, 0.0, z));
        }
        m.add_face(vec![0, 5, 4, 3, 2, 1]);
        let tris = m.triangulate_face(0);
        assert_eq!(tris.len(), 4);
        let mut area = 0.0;
        for t in &tris {
            let a = m.vertices[t[0] as usize];
            let b = m.vertices[t[1] as usize];
            let c = m.vertices[t[2] as usize];
            area += (b - a).cross(c - a).length() * 0.5;
        }
        assert!((area - 3.0).abs() < 1e-4, "area {}", area);
    }
}
