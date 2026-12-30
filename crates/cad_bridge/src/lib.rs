//! OpenCascade (OCCT) B-Rep bridge detection and boundary documentation.
//!
//! The mesh kernel in `ca-geometry` is Rust-first and always active. B-Rep
//! operations require a separately built C++ bridge against OpenCascade; this
//! crate detects an authorised OCCT installation and reports honestly whether
//! the bridge is linked.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BRepStatus {
    pub found: bool,
    pub root: Option<String>,
    pub kernel_library: Option<String>,
    pub version: Option<String>,
    pub source: String,
    pub active: bool,
    pub message: String,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn probe_occt(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let candidates = [
        dir.join("win64").join("vc14").join("bin").join("TKernel.dll"),
        dir.join("bin").join("TKernel.dll"),
        dir.join("lib").join("TKernel.dll"),
        dir.join("win64").join("vc14").join("lib").join("TKernel.lib"),
        dir.join("lib").join("TKernel.lib"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some((dir.to_path_buf(), c));
        }
    }
    None
}

fn find_version(root: &Path) -> Option<String> {
    let props = root.join("include").join("opencascade").join("Standard_Version.hxx");
    let text = std::fs::read_to_string(props).ok()?;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("#define OCC_VERSION_COMPLETE") {
            return Some(rest.trim().trim_matches('"').to_string());
        }
    }
    None
}

/// Detect an installed OpenCascade tree. Never downloads or installs anything.
pub fn detect(configured: Option<&str>) -> BRepStatus {
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(c) = configured {
        candidates.push((PathBuf::from(c), "configured".into()));
    }
    for key in ["OCCT_ROOT", "OPENCASCADE_DIR", "OpenCASCADE_DIR", "CASROOT"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim().trim_matches('"').to_string();
            if !v.is_empty() {
                candidates.push((PathBuf::from(v), key.to_string()));
            }
        }
    }
    let exe = exe_dir();
    candidates.push((exe.join("tools").join("opencascade"), "application tools folder".into()));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push((cwd.join("tools").join("opencascade"), "workspace tools folder".into()));
        if let Some(p) = cwd.parent() {
            candidates.push((p.join("tools").join("opencascade"), "workspace tools folder".into()));
        }
    }
    candidates.push((PathBuf::from("C:\\OpenCASCADE"), "C:\\OpenCASCADE".into()));
    candidates.push((PathBuf::from("C:\\OCCT"), "C:\\OCCT".into()));
    for (cand, source) in candidates {
        if let Some((root, lib)) = probe_occt(&cand) {
            let active = cfg!(feature = "occt");
            return BRepStatus {
                found: true,
                version: find_version(&root),
                root: Some(root.display().to_string()),
                kernel_library: Some(lib.display().to_string()),
                source,
                active,
                message: if active {
                    "OpenCascade detected and the C++ bridge feature is enabled in this build.".into()
                } else {
                    "OpenCascade files were found, but the small C++ B-Rep bridge is not built into this binary. Mesh-kernel modeling stays active; B-Rep operations (booleans, fillets, STEP) remain unavailable.".into()
                },
            };
        }
    }
    BRepStatus {
        found: false,
        root: None,
        kernel_library: None,
        version: None,
        source: "not found".into(),
        active: false,
        message: "OpenCascade was not found. The Rust mesh kernel provides topology, validation, extrusion, inset, repair, primitives and ray casting; robust B-Rep booleans/fillets are not available in this build.".into(),
    }
}

/// Documented boundary between Rust and the (optional) C++ B-Rep bridge.
/// The bridge is intentionally small: it would expose only document-level
/// operations over opaque handles, not a shared data structure.
pub const BRIDGE_BOUNDARY: &[&str] = &[
    "Rust -> C++: brep_shape_from_mesh(vertices, faces) -> opaque shape handle",
    "Rust -> C++: brep_boolean(shape_a, shape_b, op) -> opaque shape handle",
    "Rust -> C++: brep_tessellate(shape, deflection) -> triangle mesh",
    "Rust -> C++: brep_release(shape)",
    "Ownership: every handle is owned by the Rust side and released exactly once.",
    "Representations stay separate: polygon Mesh (Rust) and B-Rep shape (OCCT).",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_inactive_without_occt() {
        let st = detect(Some("C:\\definitely-not-a-real-occt-path"));
        assert!(!st.active);
        assert!(!st.message.is_empty());
        assert!(BRIDGE_BOUNDARY.len() >= 4);
    }
}
