//! SketchUp C SDK interoperability boundary.
//!
//! The official SketchUp SDK is proprietary and must be obtained through
//! Trimble's authorized developer channels. This crate detects an installed
//! SDK, documents the FFI boundary and exposes a Cargo feature (`skp-sdk`)
//! that links the SDK when it is present. Without the SDK the application
//! reports SKP read/write as unavailable instead of faking compatibility.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SkpSdkStatus {
    pub found: bool,
    pub root: Option<String>,
    pub library: Option<String>,
    pub include_dir: Option<String>,
    pub source: String,
    pub message: String,
    /// True only when this binary was built with the `skp-sdk` feature and the
    /// SDK was found at build time.
    pub linked: bool,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn looks_like_sdk(dir: &Path) -> Option<(PathBuf, Option<PathBuf>, Option<PathBuf>)> {
    let lib_candidates = [
        dir.join("SketchUpAPI.lib"),
        dir.join("SketchUpAPI.dll"),
        dir.join("lib").join("SketchUpAPI.lib"),
        dir.join("lib").join("SketchUpAPI.dll"),
        dir.join("bin").join("SketchUpAPI.dll"),
        dir.join("win").join("x64").join("SketchUpAPI.lib"),
    ];
    let lib = lib_candidates.into_iter().find(|p| p.is_file());
    let include = [dir.join("include"), dir.join("include").join("SketchUpAPI"), dir.join("SketchUpAPI")]
        .into_iter()
        .find(|p| p.is_dir());
    if lib.is_some() || include.is_some() {
        Some((dir.to_path_buf(), lib, include))
    } else {
        None
    }
}

/// Detect an installed SketchUp C SDK. Never downloads anything.
pub fn detect(configured: Option<&str>) -> SkpSdkStatus {
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(c) = configured {
        candidates.push((PathBuf::from(c), "configured".into()));
    }
    for key in ["SKP_SDK_DIR", "SKETCHUP_SDK_DIR", "SKETCHUP_SDK"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim().trim_matches('"').to_string();
            if !v.is_empty() {
                candidates.push((PathBuf::from(v), key.to_string()));
            }
        }
    }
    let exe = exe_dir();
    candidates.push((exe.join("tools").join("sketchup_sdk"), "application tools folder".into()));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push((cwd.join("tools").join("sketchup_sdk"), "workspace tools folder".into()));
        if let Some(p) = cwd.parent() {
            candidates.push((p.join("tools").join("sketchup_sdk"), "workspace tools folder".into()));
        }
    }
    candidates.push((PathBuf::from("C:\\SDK\\SketchUp"), "C:\\SDK\\SketchUp".into()));
    candidates.push((PathBuf::from("C:\\SketchUpSDK"), "C:\\SketchUpSDK".into()));
    for (cand, source) in candidates {
        if let Some((root, lib, include)) = looks_like_sdk(&cand) {
            let linked = cfg!(feature = "skp-sdk");
            let message = if linked {
                "SketchUp SDK detected and the skp-sdk bridge feature is enabled in this build.".into()
            } else {
                "SketchUp SDK files were found, but this build was compiled without the `skp-sdk` native bridge feature. SKP read/write stays disabled; rebuild with --features skp-sdk and the SDK on the link path to activate it.".into()
            };
            return SkpSdkStatus {
                found: true,
                root: Some(root.display().to_string()),
                library: lib.map(|p| p.display().to_string()),
                include_dir: include.map(|p| p.display().to_string()),
                source,
                message,
                linked,
            };
        }
    }
    SkpSdkStatus {
        found: false,
        root: None,
        library: None,
        include_dir: None,
        source: "not found".into(),
        linked: false,
        message: "The official SketchUp C SDK was not found. Obtain it from Trimble's authorized developer channel and point SKP_SDK_DIR (or the workbench setting) at it. SKP import/export is unavailable; OBJ and STL interchange plus native project files work. This build does not reverse-engineer or claim SKP compatibility.".into(),
    }
}

/// Result of an SKP conversion attempt, used to build the interoperability
/// report. Kept explicit so the UI never shows "supported" without evidence.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SkpAttempt {
    pub file: String,
    pub direction: String,
    pub success: bool,
    pub message: String,
    pub entities_in: usize,
    pub entities_out: usize,
    pub groups_preserved: usize,
    pub component_instances_preserved: usize,
    pub materials_preserved: usize,
    pub scenes_preserved: usize,
}

/// Native FFI boundary declarations. Compiled only with `--features skp-sdk`.
#[cfg(feature = "skp-sdk")]
pub mod ffi {
    use std::ffi::c_void;
    use std::os::raw::{c_char, c_int};

    pub type SuResult = c_int;
    pub const SU_ERROR_NONE: SuResult = 0;
    #[repr(C)]
    pub struct SuModelRef {
        pub ptr: *mut c_void,
    }
    #[repr(C)]
    pub struct SuStringRef {
        pub ptr: *mut c_void,
    }

    extern "C" {
        pub fn SUInitialize();
        pub fn SUTerminate();
        pub fn SUModelCreateFromFile(model: *mut SuModelRef, file: *const c_char) -> SuResult;
        pub fn SUModelSaveToFile(model: SuModelRef, file: *const c_char) -> SuResult;
        pub fn SUModelRelease(model: *mut SuModelRef) -> SuResult;
        pub fn SUModelGetEntities(model: SuModelRef, entities: *mut *mut c_void) -> SuResult;
        pub fn SUStringCreate(string: *mut SuStringRef) -> SuResult;
        pub fn SUStringRelease(string: *mut SuStringRef) -> SuResult;
        pub fn SUStringGetUTF8Length(string: SuStringRef, length: *mut usize) -> SuResult;
        pub fn SUStringGetUTF8(string: SuStringRef, length: usize, out: *mut c_char, out_len: *mut usize) -> SuResult;
    }
}

/// Human-readable interoperability summary for the compatibility report.
pub fn summary_lines(status: &SkpSdkStatus) -> Vec<String> {
    vec![
        format!("SketchUp C SDK detected: {}", if status.found { "yes" } else { "no" }),
        format!("SKP read/write active: {}", if status.found && status.linked { "yes (not verified against real SKP files in this session)" } else { "no" }),
        format!("Status: {}", status.message),
        "Native interchange verified in tests: .sc3d project JSON, Wavefront OBJ (read/write), ASCII STL (write).".into(),
        "Interoperability report: no SKP conversion has been run because the official SDK is not installed in this environment.".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_unavailable_without_sdk() {
        let st = detect(Some("C:\\definitely-not-a-real-skp-sdk-path"));
        // Unless the machine happens to have an SDK in a scanned folder, the
        // status is not linked, which is the key invariant for this build.
        assert!(!st.linked);
        assert!(!st.message.is_empty());
        let lines = summary_lines(&st);
        assert!(lines.iter().any(|l| l.contains("SKP read/write active: no")));
    }
}
