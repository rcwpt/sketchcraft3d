//! Modeling operations: face extrusion (push/pull), inset, ray casting.

use crate::math::{Mat4, Vec3};
use crate::mesh::{Face, Mesh};

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub face: usize,
    pub t: f32,
    pub point: Vec3,
}

/// Möller–Trumbore ray/triangle intersection (double sided).
pub fn ray_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = origin - a;
    let u = tv.dot(p) * inv;
    if !(-1e-6..=1.0 + 1e-6).contains(&u) {
        return None;
    }
    let q = tv.cross(e1);
    let v = dir.dot(q) * inv;
    if v < -1e-6 || u + v > 1.0 + 1e-6 {
        return None;
    }
    let t = e2.dot(q) * inv;
    if t > 1e-5 {
        Some(t)
    } else {
        None
    }
}

impl Mesh {
    pub fn raycast(&self, origin: Vec3, dir: Vec3) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        for (fi, [a, b, c]) in self.triangles_with_faces() {
            if let Some(t) = ray_triangle(origin, dir, a, b, c) {
                if best.map_or(true, |h| t < h.t) {
                    best = Some(Hit {
                        face: fi,
                        t,
                        point: origin + dir * t,
                    });
                }
            }
        }
        best
    }

    /// Push/pull: move a face along its normal by `distance`, creating side walls.
    /// Returns the index of the new cap face.
    pub fn extrude_face(&mut self, face_idx: usize, distance: f32) -> Option<usize> {
        let face = self.faces.get(face_idx)?.clone();
        if face.v.len() < 3 {
            return None;
        }
        let normal = self.face_normal(face_idx);
        let offset = normal * distance;
        // A face whose edges all have two adjacent faces belongs to a closed
        // shell: the picked face moves up and is replaced by the new cap.
        // A free/boundary face keeps a reversed copy as the bottom cap so the
        // result is a closed solid.
        let topo = self.topology();
        let closed_face = face.v.len() >= 3
            && face.v.iter().enumerate().all(|(i, &a)| {
                let b = face.v[(i + 1) % face.v.len()];
                let key = if a < b { (a, b) } else { (b, a) };
                topo.edges
                    .iter()
                    .find(|e| (e.a, e.b) == key)
                    .map(|e| e.faces.len() >= 2)
                    .unwrap_or(false)
            });
        let mut top: Vec<u32> = Vec::with_capacity(face.v.len());
        for &vi in &face.v {
            let p = self.vertices[vi as usize] + offset;
            top.push(self.add_vertex(p));
        }
        let n = face.v.len();
        // Side walls: [a, b, b', a'] follows the cap winding, so the wall faces outward.
        for i in 0..n {
            let a = face.v[i];
            let b = face.v[(i + 1) % n];
            let a2 = top[i];
            let b2 = top[(i + 1) % n];
            let quad = if distance >= 0.0 {
                vec![a, b, b2, a2]
            } else {
                vec![b, a, a2, b2]
            };
            self.faces.push(Face::new(quad));
        }
        if closed_face {
            self.faces[face_idx] = Face::new(top);
            Some(face_idx)
        } else {
            // Keep the original boundary as a bottom cap with flipped winding.
            self.faces[face_idx] = Face::new(face.v.iter().rev().copied().collect());
            self.faces.push(Face::new(top));
            Some(self.faces.len() - 1)
        }
    }

    /// Inset a face by moving its boundary toward the centroid, adding a ring
    /// of side faces and keeping the shrunken cap at the same face index.
    pub fn inset_face(&mut self, face_idx: usize, distance: f32) -> Option<usize> {
        let face = self.faces.get(face_idx)?.clone();
        let n = face.v.len();
        if n < 3 {
            return None;
        }
        let centroid = self.face_centroid(face_idx);
        let mut inner: Vec<u32> = Vec::with_capacity(n);
        for &vi in &face.v {
            let p = self.vertices[vi as usize];
            let d = centroid - p;
            let len = d.length();
            let step = distance.min(len * 0.9);
            let np = if len > 1e-6 { p + d.normalized() * step } else { p };
            inner.push(self.add_vertex(np));
        }
        for i in 0..n {
            let a = face.v[i];
            let b = face.v[(i + 1) % n];
            let a2 = inner[i];
            let b2 = inner[(i + 1) % n];
            self.faces.push(Face::new(vec![a, b, b2, a2]));
        }
        self.faces[face_idx] = Face::new(inner);
        Some(face_idx)
    }

    pub fn transform_in_place(&mut self, m: &Mat4) {
        for v in &mut self.vertices {
            *v = m.transform_point(*v);
        }
    }

    /// Transform the mesh and flip the winding when the transform mirrors.
    pub fn transform_checked(&mut self, m: &Mat4) {
        self.transform_in_place(m);
        if m.determinant() < 0.0 {
            self.reverse_faces();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives;

    #[test]
    fn extrude_top_of_box_adds_volume() {
        let mut m = primitives::box_mesh(1.0, 1.0, 1.0);
        // Top face has vertices with y == 1.0.
        let top = (0..m.faces.len())
            .find(|&fi| m.face_normal(fi).y > 0.9)
            .unwrap();
        m.extrude_face(top, 2.0).unwrap();
        let rep = m.report();
        assert!(rep.watertight, "{:?}", rep);
        assert!((rep.volume - 3.0).abs() < 1e-3, "volume {}", rep.volume);
    }

    #[test]
    fn extrude_free_face_is_watertight() {
        let mut m = primitives::rectangle_mesh(-1.0, 1.0, -1.0, 1.0);
        m.extrude_face(0, 2.0).unwrap();
        let rep = m.report();
        assert!(rep.watertight, "{:?}", rep);
        assert!((rep.volume - 8.0).abs() < 1e-3, "volume {}", rep.volume);
    }

    #[test]
    fn inset_keeps_face_count_and_planarity() {
        let mut m = primitives::rectangle_mesh(-1.0, 1.0, -1.0, 1.0);
        let before = m.report().area;
        m.inset_face(0, 0.25);
        let rep = m.report();
        assert_eq!(rep.faces, 5);
        assert!((rep.area - before).abs() < 1e-3, "area {} vs {}", rep.area, before);
    }

    #[test]
    fn raycast_hits_front_of_box() {
        let m = primitives::box_mesh(2.0, 2.0, 2.0);
        let hit = m
            .raycast(Vec3::new(0.0, 1.0, 10.0), Vec3::new(0.0, 0.0, -1.0))
            .expect("hit");
        assert!((hit.point.z - 1.0).abs() < 1e-3);
    }
}
