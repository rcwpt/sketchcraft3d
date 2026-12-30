//! Edge/vertex adjacency, validation and connected components.

use crate::mesh::{Face, Mesh, MeshReport};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Debug, Default)]
pub struct EdgeInfo {
    pub a: u32,
    pub b: u32,
    pub faces: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Topology {
    pub edges: Vec<EdgeInfo>,
    pub vertex_faces: Vec<Vec<usize>>,
}

impl Mesh {
    pub fn topology(&self) -> Topology {
        let mut map: HashMap<(u32, u32), usize> = HashMap::new();
        let mut edges: Vec<EdgeInfo> = Vec::new();
        let mut vertex_faces: Vec<Vec<usize>> = vec![Vec::new(); self.vertices.len()];
        for (fi, f) in self.faces.iter().enumerate() {
            let n = f.v.len();
            for i in 0..n {
                let a = f.v[i];
                let b = f.v[(i + 1) % n];
                if (a as usize) >= self.vertices.len() || (b as usize) >= self.vertices.len() {
                    continue;
                }
                if !vertex_faces[a as usize].contains(&fi) {
                    vertex_faces[a as usize].push(fi);
                }
                let key = if a < b { (a, b) } else { (b, a) };
                if let Some(&ei) = map.get(&key) {
                    edges[ei].faces.push(fi);
                } else {
                    let ei = edges.len();
                    map.insert(key, ei);
                    edges.push(EdgeInfo {
                        a: key.0,
                        b: key.1,
                        faces: vec![fi],
                    });
                }
            }
        }
        Topology { edges, vertex_faces }
    }

    pub fn report(&self) -> MeshReport {
        let topo = self.topology();
        let mut triangles = 0usize;
        let mut degenerate = 0usize;
        let mut area = 0.0f32;
        for fi in 0..self.faces.len() {
            let a = self.face_area(fi);
            area += a;
            if self.faces[fi].v.len() < 3 || a < 1e-9 {
                degenerate += 1;
            }
            triangles += self.triangulate_face(fi).len();
        }
        let boundary = topo.edges.iter().filter(|e| e.faces.len() == 1).count();
        let non_manifold = topo.edges.iter().filter(|e| e.faces.len() > 2).count();
        let comps = self.connected_components();
        MeshReport {
            vertices: self.vertices.len(),
            faces: self.faces.len(),
            triangles,
            edges: topo.edges.len(),
            boundary_edges: boundary,
            non_manifold_edges: non_manifold,
            degenerate_faces: degenerate,
            connected_components: comps,
            watertight: !self.faces.is_empty() && boundary == 0 && non_manifold == 0,
            area,
            volume: self.signed_volume(),
        }
    }

    /// Faces connected through shared vertices (edge-connected surface patches).
    pub fn connected_components(&self) -> usize {
        let topo = self.topology();
        let nf = self.faces.len();
        let mut seen = vec![false; nf];
        let mut comps = 0;
        for start in 0..nf {
            if seen[start] {
                continue;
            }
            comps += 1;
            let mut q = VecDeque::new();
            q.push_back(start);
            seen[start] = true;
            while let Some(fi) = q.pop_front() {
                for &vi in &self.faces[fi].v {
                    if let Some(fl) = topo.vertex_faces.get(vi as usize) {
                        for &nf_i in fl {
                            if !seen[nf_i] {
                                seen[nf_i] = true;
                                q.push_back(nf_i);
                            }
                        }
                    }
                }
            }
        }
        comps
    }

    /// Merge vertices closer than `eps`, drop degenerate/duplicate faces.
    pub fn weld(&mut self, eps: f32) {
        let eps2 = eps * eps;
        let mut kept: Vec<u32> = Vec::with_capacity(self.vertices.len());
        let mut new_verts: Vec<crate::math::Vec3> = Vec::new();
        for v in &self.vertices {
            let mut found = None;
            for (i, nv) in new_verts.iter().enumerate() {
                if (*nv - *v).length_sq() <= eps2 {
                    found = Some(i as u32);
                    break;
                }
            }
            match found {
                Some(i) => kept.push(i),
                None => {
                    kept.push(new_verts.len() as u32);
                    new_verts.push(*v);
                }
            }
        }
        self.vertices = new_verts;
        let mut faces: Vec<Face> = Vec::new();
        let mut seen: HashSet<Vec<u32>> = HashSet::new();
        for f in &self.faces {
            let mut nv: Vec<u32> = Vec::new();
            for &i in &f.v {
                let mapped = kept.get(i as usize).copied().unwrap_or(i);
                if nv.last().copied() != Some(mapped) {
                    nv.push(mapped);
                }
            }
            if nv.len() > 1 && nv.first() == nv.last() {
                nv.pop();
            }
            if nv.len() < 3 {
                continue;
            }
            if !seen.insert(nv.clone()) {
                continue;
            }
            faces.push(Face::new(nv));
        }
        self.faces = faces;
    }

    /// Lightweight repair pass: weld, drop degenerate faces, compact vertices.
    /// Returns a short list of what was changed.
    pub fn repair(&mut self) -> Vec<String> {
        let before = self.report();
        let mut notes = Vec::new();
        self.weld(1e-5);
        let mut faces = Vec::new();
        let mut removed = 0usize;
        for f in &self.faces {
            let len = f.v.len();
            let mut d = 0.0f32;
            for i in 0..len {
                let p = self.vertices[f.v[i] as usize];
                d = d.max(p.distance(self.vertices[f.v[(i + 1) % len] as usize]));
            }
            if len >= 3 && d > 1e-6 {
                faces.push(f.clone());
            } else {
                removed += 1;
            }
        }
        self.faces = faces;
        if removed > 0 {
            notes.push(format!("removed {} degenerate face(s)", removed));
        }
        // Compact unused vertices.
        let mut used = vec![false; self.vertices.len()];
        for f in &self.faces {
            for &i in &f.v {
                if let Some(u) = used.get_mut(i as usize) {
                    *u = true;
                }
            }
        }
        if used.iter().any(|u| !u) {
            let mut remap = vec![0u32; self.vertices.len()];
            let mut nv = Vec::new();
            for (i, u) in used.iter().enumerate() {
                if *u {
                    remap[i] = nv.len() as u32;
                    nv.push(self.vertices[i]);
                }
            }
            for f in &mut self.faces {
                for i in &mut f.v {
                    *i = remap[*i as usize];
                }
            }
            self.vertices = nv;
        }
        if self.signed_volume() < 0.0 {
            self.reverse_faces();
            notes.push("flipped inside-out faces".to_string());
        }
        let after = self.report();
        if before.vertices != after.vertices || before.faces != after.faces {
            notes.push(format!(
                "topology {} verts/{} faces -> {} verts/{} faces",
                before.vertices, before.faces, after.vertices, after.faces
            ));
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives;

    #[test]
    fn box_topology_is_watertight_with_euler_characteristic() {
        let m = primitives::box_mesh(1.0, 1.0, 1.0);
        let rep = m.report();
        assert!(rep.watertight);
        assert_eq!(rep.vertices, 8);
        assert_eq!(rep.faces, 6);
        assert_eq!(rep.edges, 12);
        assert_eq!(rep.connected_components, 1);
        let v = rep.vertices as i32 - rep.edges as i32 + rep.faces as i32;
        assert_eq!(v, 2);
    }

    #[test]
    fn weld_merges_duplicate_vertices() {
        let mut m = primitives::box_mesh(1.0, 1.0, 1.0);
        let dup = m.clone();
        m.append(&dup);
        let before = m.vertices.len();
        m.weld(1e-4);
        assert_eq!(m.vertices.len(), before / 2);
    }
}
