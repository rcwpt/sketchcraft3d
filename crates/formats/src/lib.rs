//! Interchange formats implemented natively in Rust: Wavefront OBJ (read and
//! write) and ASCII STL (write). SKP is handled separately by ca-sketchup-sdk.

use ca_document::{Document, ObjKind};
use ca_geometry::{primitives, Mesh, Vec3};
use std::collections::HashMap;

/// Export visible objects to Wavefront OBJ, in world coordinates.
pub fn export_obj(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str("# Exported by SketchCraft 3D\n");
    out.push_str("mtllib materials.mtl\n");
    let mut base = 1usize;
    for obj in &doc.objects {
        if !obj.visible || !doc.tag_visible(obj.tag_id) {
            continue;
        }
        let mesh = match doc.def_mesh(obj) {
            Some(m) if !m.is_empty() => m,
            _ => continue,
        };
        let mat = doc.material(doc.effective_material_id(obj));
        out.push_str(&format!("o {}\n", obj.name.replace(' ', "_")));
        out.push_str(&format!("usemtl {}\n", mat.name.replace(' ', "_")));
        for v in &mesh.vertices {
            let p = obj.transform.transform_point(*v);
            out.push_str(&format!("v {:.6} {:.6} {:.6}\n", p.x, p.y, p.z));
        }
        for fi in 0..mesh.faces.len() {
            let n = mesh.face_normal(fi);
            out.push_str(&format!("vn {:.6} {:.6} {:.6}\n", n.x, n.y, n.z));
        }
        for (fi, f) in mesh.faces.iter().enumerate() {
            out.push('f');
            for &i in &f.v {
                let idx = base + i as usize;
                out.push_str(&format!(" {}//{}", idx, base + fi));
            }
            out.push('\n');
        }
        base += mesh.vertices.len();
    }
    out
}

/// Export all visible objects as ASCII STL (triangulated, world coordinates).
pub fn export_stl(doc: &Document) -> String {
    let mut out = String::from("solid sketchcraft3d\n");
    for obj in &doc.objects {
        if !obj.visible || !doc.tag_visible(obj.tag_id) {
            continue;
        }
        let mesh = match doc.def_mesh(obj) {
            Some(m) => m,
            None => continue,
        };
        for (fi, [a, b, c]) in mesh.triangles_with_faces() {
            let n = mesh.face_normal(fi);
            let wa = obj.transform.transform_point(a);
            let wb = obj.transform.transform_point(b);
            let wc = obj.transform.transform_point(c);
            out.push_str(&format!("facet normal {:.6} {:.6} {:.6}\n", n.x, n.y, n.z));
            out.push_str("  outer loop\n");
            for p in [wa, wb, wc] {
                out.push_str(&format!("    vertex {:.6} {:.6} {:.6}\n", p.x, p.y, p.z));
            }
            out.push_str("  endloop\nendfacet\n");
        }
    }
    out.push_str("endsolid sketchcraft3d\n");
    out
}

/// Parse a Wavefront OBJ file into named meshes. Supports v, vn, f (v, v/vt,
/// v//vn, v/vt/vn), o and g statements; ignores materials and textures.
pub fn import_obj(text: &str) -> Result<Vec<(String, Mesh)>, String> {
    let mut positions: Vec<Vec3> = Vec::new();
    let mut groups: Vec<(String, Vec<Vec<usize>>)> = vec![("Imported".to_string(), Vec::new())];
    let mut current = 0usize;
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let key = parts.next().unwrap_or("");
        match key {
            "v" => {
                let nums: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                if nums.len() < 3 {
                    return Err(format!("line {}: vertex needs 3 numbers", ln + 1));
                }
                positions.push(Vec3::new(nums[0], nums[1], nums[2]));
            }
            "o" | "g" => {
                let name = parts.collect::<Vec<_>>().join(" ");
                if !name.is_empty() {
                    groups.push((name, Vec::new()));
                    current = groups.len() - 1;
                }
            }
            "f" => {
                let mut idx = Vec::new();
                for tok in parts {
                    let first = tok.split('/').next().unwrap_or("");
                    let n: usize = first
                        .parse()
                        .map_err(|_| format!("line {}: bad face index '{}'", ln + 1, tok))?;
                    if n == 0 {
                        return Err(format!("line {}: OBJ indices are 1-based", ln + 1));
                    }
                    let resolved = if n <= positions.len() {
                        n - 1
                    } else {
                        return Err(format!("line {}: face index {} out of range", ln + 1, n));
                    };
                    idx.push(resolved);
                }
                if idx.len() >= 3 {
                    groups[current].1.push(idx);
                }
            }
            _ => {}
        }
    }
    if positions.is_empty() {
        return Err("no vertices found in OBJ".to_string());
    }
    let mut out = Vec::new();
    for (name, faces) in groups {
        if faces.is_empty() {
            continue;
        }
        let mut used: HashMap<usize, u32> = HashMap::new();
        let mut mesh = Mesh::new();
        for f in faces {
            let mut nf = Vec::with_capacity(f.len());
            for vi in f {
                let mapped = *used.entry(vi).or_insert_with(|| mesh.add_vertex(positions[vi]));
                nf.push(mapped);
            }
            mesh.add_face(nf);
        }
        out.push((name, mesh));
    }
    if out.is_empty() {
        return Err("OBJ contains no faces".to_string());
    }
    Ok(out)
}

/// Convenience: build a small OBJ for tests and roundtrip it.
pub fn box_obj_for_test() -> Mesh {
    primitives::box_mesh(1.0, 1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_roundtrip_preserves_geometry() {
        let doc = Document::demo();
        let text = export_obj(&doc);
        let imported = import_obj(&text).unwrap();
        assert!(imported.len() >= 5);
        let total_faces: usize = imported.iter().map(|(_, m)| m.faces.len()).sum();
        let expected: usize = doc
            .objects
            .iter()
            .filter(|o| o.visible)
            .filter_map(|o| doc.def_mesh(o))
            .map(|m| m.faces.len())
            .sum();
        assert_eq!(total_faces, expected);
    }

    #[test]
    fn obj_parser_rejects_bad_index() {
        assert!(import_obj("v 0 0 0\nf 1 2 3\n").is_err());
    }

    #[test]
    fn stl_contains_facets_for_all_triangles() {
        let doc = Document::demo();
        let stl = export_stl(&doc);
        let facets = stl.matches("facet normal").count();
        let tris: usize = doc
            .objects
            .iter()
            .filter_map(|o| doc.def_mesh(o))
            .map(|m| m.triangles().len())
            .sum();
        assert_eq!(facets, tris);
    }

    #[test]
    fn obj_import_builds_quad_faces() {
        let m = import_obj("v 0 0 0\nv 1 0 0\nv 1 0 1\nv 0 0 1\nf 1 4 3 2\n").unwrap();
        assert_eq!(m[0].1.faces.len(), 1);
        assert_eq!(m[0].1.faces[0].v.len(), 4);
    }
}
