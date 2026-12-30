//! Procedural primitives. All solids sit on the ground plane (y = 0) and are
//! centred on the X/Z axes, with faces oriented outward.

use crate::math::Vec3;
use crate::mesh::{Face, Mesh};
use std::f32::consts::PI;

/// Axis aligned box: width along X, height along Y, depth along Z.
pub fn box_mesh(w: f32, h: f32, d: f32) -> Mesh {
    let x = w * 0.5;
    let z = d * 0.5;
    let mut m = Mesh::new();
    m.vertices = vec![
        Vec3::new(-x, 0.0, -z),
        Vec3::new(x, 0.0, -z),
        Vec3::new(x, 0.0, z),
        Vec3::new(-x, 0.0, z),
        Vec3::new(-x, h, -z),
        Vec3::new(x, h, -z),
        Vec3::new(x, h, z),
        Vec3::new(-x, h, z),
    ];
    m.faces = vec![
        Face::new(vec![0, 1, 2, 3]), // bottom (-Y)
        Face::new(vec![4, 7, 6, 5]), // top (+Y)
        Face::new(vec![0, 4, 5, 1]), // front (-Z)
        Face::new(vec![1, 5, 6, 2]), // right (+X)
        Face::new(vec![2, 6, 7, 3]), // back (+Z)
        Face::new(vec![3, 7, 4, 0]), // left (-X)
    ];
    m
}

pub fn cylinder_mesh(radius: f32, height: f32, segments: u32) -> Mesh {
    let seg = segments.max(3);
    let mut m = Mesh::new();
    for i in 0..seg {
        let a = 2.0 * PI * (i as f32) / (seg as f32);
        m.vertices.push(Vec3::new(radius * a.cos(), 0.0, radius * a.sin()));
    }
    for i in 0..seg {
        let a = 2.0 * PI * (i as f32) / (seg as f32);
        m.vertices.push(Vec3::new(radius * a.cos(), height, radius * a.sin()));
    }
    for i in 0..seg {
        let j = (i + 1) % seg;
        let (a, b, a2, b2) = (i, j, seg + i, seg + j);
        m.faces.push(Face::new(vec![a, a2, b2, b]));
    }
    // Bottom cap (normal -Y) and top cap (normal +Y).
    m.faces.push(Face::new((0..seg).collect()));
    m.faces.push(Face::new((0..seg).rev().map(|i| seg + i).collect()));
    m.orient_outward();
    m
}

pub fn cone_mesh(radius: f32, height: f32, segments: u32) -> Mesh {
    let seg = segments.max(3);
    let mut m = Mesh::new();
    for i in 0..seg {
        let a = 2.0 * PI * (i as f32) / (seg as f32);
        m.vertices.push(Vec3::new(radius * a.cos(), 0.0, radius * a.sin()));
    }
    let apex = m.add_vertex(Vec3::new(0.0, height, 0.0));
    for i in 0..seg {
        let j = (i + 1) % seg;
        m.faces.push(Face::new(vec![i, apex, j]));
    }
    m.faces.push(Face::new((0..seg).collect()));
    m.orient_outward();
    m
}

pub fn sphere_mesh(radius: f32, lon: u32, lat: u32) -> Mesh {
    let lon = lon.max(3);
    let lat = lat.max(2);
    let mut m = Mesh::new();
    let top = m.add_vertex(Vec3::new(0.0, radius, 0.0));
    // Interior latitude rings (1..lat-1), excluding the two poles.
    let ring_count = lat.saturating_sub(1);
    for i in 1..lat {
        let phi = -PI * 0.5 + PI * (i as f32) / (lat as f32);
        let (sp, cp) = phi.sin_cos();
        for j in 0..lon {
            let theta = 2.0 * PI * (j as f32) / (lon as f32);
            let (st, ct) = theta.sin_cos();
            m.vertices
                .push(Vec3::new(radius * cp * ct, radius * sp, radius * cp * st));
        }
    }
    let bottom = m.add_vertex(Vec3::new(0.0, -radius, 0.0));
    let ring = |i: u32, j: u32| 1 + (i - 1) * lon + (j % lon);
    // Top cap.
    for j in 0..lon {
        m.faces.push(Face::new(vec![top, ring(1, j + 1), ring(1, j)]));
    }
    // Middle bands.
    for i in 1..ring_count {
        for j in 0..lon {
            let a = ring(i, j);
            let b = ring(i, j + 1);
            let c = ring(i + 1, j + 1);
            let d = ring(i + 1, j);
            m.faces.push(Face::new(vec![a, d, c, b]));
        }
    }
    // Bottom cap.
    if ring_count >= 1 {
        for j in 0..lon {
            m.faces.push(Face::new(vec![bottom, ring(ring_count, j), ring(ring_count, j + 1)]));
        }
    }
    m.orient_outward();
    m
}

pub fn torus_mesh(major: f32, minor: f32, major_seg: u32, minor_seg: u32) -> Mesh {
    let ms = major_seg.max(3);
    let ns = minor_seg.max(3);
    let mut m = Mesh::new();
    for i in 0..ms {
        let u = 2.0 * PI * (i as f32) / (ms as f32);
        let (su, cu) = u.sin_cos();
        for j in 0..ns {
            let v = 2.0 * PI * (j as f32) / (ns as f32);
            let (sv, cv) = v.sin_cos();
            let r = major + minor * cv;
            m.vertices.push(Vec3::new(r * cu, minor * sv, r * su));
        }
    }
    let idx = |i: u32, j: u32| (i % ms) * ns + (j % ns);
    for i in 0..ms {
        for j in 0..ns {
            let a = idx(i, j);
            let b = idx(i, j + 1);
            let c = idx(i + 1, j + 1);
            let d = idx(i + 1, j);
            m.faces.push(Face::new(vec![a, b, c, d]));
        }
    }
    m.orient_outward();
    m
}

pub fn pyramid_mesh(base: f32, height: f32) -> Mesh {
    let h = base * 0.5;
    let mut m = Mesh::new();
    m.vertices = vec![
        Vec3::new(-h, 0.0, -h),
        Vec3::new(h, 0.0, -h),
        Vec3::new(h, 0.0, h),
        Vec3::new(-h, 0.0, h),
        Vec3::new(0.0, height, 0.0),
    ];
    m.faces = vec![
        Face::new(vec![0, 1, 2, 3]),
        Face::new(vec![0, 1, 4]),
        Face::new(vec![1, 2, 4]),
        Face::new(vec![2, 3, 4]),
        Face::new(vec![3, 0, 4]),
    ];
    m.orient_outward();
    m
}

/// Flat rectangle on the ground plane (y = 0) facing +Y.
pub fn rectangle_mesh(x0: f32, x1: f32, z0: f32, z1: f32) -> Mesh {
    let (xmin, xmax) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
    let (zmin, zmax) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
    let mut m = Mesh::new();
    m.vertices = vec![
        Vec3::new(xmin, 0.0, zmin),
        Vec3::new(xmax, 0.0, zmin),
        Vec3::new(xmax, 0.0, zmax),
        Vec3::new(xmin, 0.0, zmax),
    ];
    // Winding [0, 3, 2, 1] gives +Y.
    m.faces = vec![Face::new(vec![0, 3, 2, 1])];
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_of_basic_solids() {
        let b = box_mesh(2.0, 3.0, 4.0);
        assert!((b.report().volume - 24.0).abs() < 1e-3);
        let c = cylinder_mesh(1.0, 2.0, 64);
        assert!((c.report().volume - 2.0 * PI).abs() < 0.02, "vol {}", c.report().volume);
        let s = sphere_mesh(1.0, 48, 32);
        assert!((s.report().volume - 4.0 / 3.0 * PI).abs() < 0.03, "vol {}", s.report().volume);
        let p = pyramid_mesh(2.0, 3.0);
        assert!((p.report().volume - 4.0).abs() < 1e-3);
    }

    #[test]
    fn rectangle_normal_points_up() {
        let r = rectangle_mesh(-1.0, 1.0, -2.0, 2.0);
        assert!(r.face_normal(0).y > 0.99);
        assert!((r.report().area - 8.0).abs() < 1e-4);
    }
}
