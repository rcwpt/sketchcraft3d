//! Controlled extension ecosystem: Ruby scripts and RBZ packages.
//!
//! RBZ files are ZIP archives; the reader below parses the central directory
//! and inflates entries with flate2, so no extra native library is needed.
//! Native DLL plugins and WASM extensions are intentionally not loaded: the
//! Extension Manager only inventories and fingerprints them.

use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_ENTRIES: usize = 1024;
pub const MAX_TOTAL_UNCOMPRESSED: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    /// "ruby" (script or RBZ). Reserved for inspection: "native", "wasm", "ghidra".
    pub kind: String,
    /// "rb" (single script) or "rbz" (package) or "native-dll".
    pub source: String,
    pub path: String,
    pub main_file: Option<String>,
    pub files: Vec<String>,
    pub sha256: String,
    pub signature: String,
    pub permissions: Vec<String>,
    pub enabled: bool,
    pub trusted: bool,
    pub installed_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExtensionStore {
    pub extensions: Vec<Extension>,
}

pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

pub fn fingerprint(sha256: &str) -> String {
    // Human-readable fingerprint (not a cryptographic code signature).
    let short = &sha256[..sha256.len().min(16)];
    let mut out = String::new();
    for (i, chunk) in short.as_bytes().chunks(4).enumerate() {
        if i > 0 {
            out.push('-');
        }
        out.push_str(&String::from_utf8_lossy(chunk));
    }
    out.to_uppercase()
}

pub fn sanitize_id(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "extension".into()
    } else {
        s
    }
}

/// Resolve a ZIP entry name to a safe relative path (no absolute paths, no
/// `..`, no drive prefixes, no backslash escapes).
pub fn safe_relative_path(name: &str) -> Option<PathBuf> {
    let normalized = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        return None;
    }
    // Double-check with std components.
    for c in out.components() {
        match c {
            Component::Normal(_) => {}
            _ => return None,
        }
    }
    Some(out)
}

pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

fn r16(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}
fn r32(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Read all file entries of a ZIP archive (stored or deflated entries).
pub fn read_zip(bytes: &[u8]) -> Result<Vec<ZipEntry>, String> {
    if bytes.len() < 22 {
        return Err("file is too small to be a ZIP/RBZ archive".into());
    }
    let search_start = bytes.len().saturating_sub(65_557);
    let mut eocd = None;
    let mut i = bytes.len() - 22;
    loop {
        if &bytes[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
        if i == search_start {
            break;
        }
        i -= 1;
    }
    let eocd = eocd.ok_or("ZIP end-of-central-directory record not found (is this a real RBZ file?)")?;
    let total = r16(bytes, eocd + 10).ok_or("truncated ZIP directory")? as usize;
    let cd_size = r32(bytes, eocd + 12).ok_or("truncated ZIP directory")? as usize;
    let cd_off = r32(bytes, eocd + 16).ok_or("truncated ZIP directory")? as usize;
    if total > MAX_ENTRIES {
        return Err(format!("archive has too many entries ({total} > {MAX_ENTRIES})"));
    }
    if cd_off + cd_size > bytes.len() {
        return Err("ZIP central directory lies outside the file".into());
    }
    let mut entries = Vec::new();
    let mut pos = cd_off;
    let mut total_out = 0usize;
    for _ in 0..total {
        if pos + 46 > bytes.len() || &bytes[pos..pos + 4] != b"PK\x01\x02" {
            return Err("corrupt ZIP central directory entry".into());
        }
        let method = r16(bytes, pos + 10).unwrap_or(0);
        let comp_size = r32(bytes, pos + 20).unwrap_or(0) as usize;
        let uncomp_size = r32(bytes, pos + 24).unwrap_or(0) as usize;
        let name_len = r16(bytes, pos + 28).unwrap_or(0) as usize;
        let extra_len = r16(bytes, pos + 30).unwrap_or(0) as usize;
        let comment_len = r16(bytes, pos + 32).unwrap_or(0) as usize;
        let local_off = r32(bytes, pos + 42).unwrap_or(0) as usize;
        let name_bytes = bytes
            .get(pos + 46..pos + 46 + name_len)
            .ok_or("corrupt ZIP entry name")?;
        let name = String::from_utf8_lossy(name_bytes).to_string();
        pos += 46 + name_len + extra_len + comment_len;
        if name.ends_with('/') {
            continue;
        }
        if comp_size == u32::MAX as usize || uncomp_size == u32::MAX as usize || local_off == u32::MAX as usize {
            return Err("ZIP64 archives are not supported; repackage the extension as a standard RBZ".into());
        }
        if uncomp_size > MAX_TOTAL_UNCOMPRESSED || total_out + uncomp_size > MAX_TOTAL_UNCOMPRESSED {
            return Err("archive expands to more than 64 MB; refusing to extract".into());
        }
        if local_off + 30 > bytes.len() || &bytes[local_off..local_off + 4] != b"PK\x03\x04" {
            return Err(format!("corrupt local header for '{name}'"));
        }
        let l_name = r16(bytes, local_off + 26).unwrap_or(0) as usize;
        let l_extra = r16(bytes, local_off + 28).unwrap_or(0) as usize;
        let data_start = local_off + 30 + l_name + l_extra;
        let comp = bytes
            .get(data_start..data_start + comp_size)
            .ok_or_else(|| format!("truncated data for '{name}'"))?;
        let data = match method {
            0 => comp.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(uncomp_size);
                let mut dec = DeflateDecoder::new(comp);
                dec.read_to_end(&mut out)
                    .map_err(|e| format!("could not inflate '{name}': {e}"))?;
                out
            }
            other => {
                return Err(format!(
                    "'{name}' uses unsupported ZIP compression method {other} (only stored/deflate are supported)"
                ))
            }
        };
        if data.len() > MAX_TOTAL_UNCOMPRESSED || total_out + data.len() > MAX_TOTAL_UNCOMPRESSED {
            return Err("archive expands to more than 64 MB; refusing to extract".into());
        }
        total_out += data.len();
        entries.push(ZipEntry { name, data });
    }
    Ok(entries)
}

#[derive(Deserialize, Default)]
struct RawManifest {
    name: Option<String>,
    version: Option<String>,
    author: Option<String>,
    description: Option<String>,
    permissions: Option<Vec<String>>,
    main: Option<String>,
}

impl ExtensionStore {
    pub fn path(root: &Path) -> PathBuf {
        root.join("registry.json")
    }

    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(Self::path(root))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        std::fs::create_dir_all(root).map_err(|e| format!("could not create extensions folder: {e}"))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::path(root), text).map_err(|e| format!("could not save extension registry: {e}"))
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.extensions.iter().position(|e| e.id == id)
    }

    /// Discover single .rb scripts dropped directly into the extensions folder.
    pub fn scan_loose(&mut self, root: &Path) -> usize {
        let mut added = 0;
        if let Ok(rd) = std::fs::read_dir(root) {
            let mut files: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file())
                .collect();
            files.sort();
            for p in files {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                if ext != "rb" {
                    continue;
                }
                let id = sanitize_id(&format!("rb_{}", p.file_stem().and_then(|s| s.to_str()).unwrap_or("script")));
                if self.find(&id).is_some() {
                    continue;
                }
                let Ok(bytes) = std::fs::read(&p) else { continue };
                let sha = sha256_hex(&bytes);
                self.extensions.push(Extension {
                    id,
                    name: p.file_stem().and_then(|s| s.to_str()).unwrap_or("Script").to_string(),
                    version: "loose script".into(),
                    author: "Unknown".into(),
                    description: "Ruby script found in the extensions folder.".into(),
                    kind: "ruby".into(),
                    source: "rb".into(),
                    path: p.display().to_string(),
                    main_file: Some(name.clone()),
                    files: vec![name],
                    signature: fingerprint(&sha),
                    sha256: sha,
                    permissions: vec!["model_write".into()],
                    enabled: false,
                    trusted: false,
                    installed_at: now_string(),
                });
                added += 1;
            }
        }
        added
    }

    /// Install a single .rb file into the extensions folder (copied, disabled
    /// until the user authorizes it).
    pub fn install_rb(&mut self, rb_path: &Path, root: &Path) -> Result<Extension, String> {
        let bytes = std::fs::read(rb_path).map_err(|e| format!("could not read script: {e}"))?;
        let file_name = rb_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("invalid script file name")?
            .to_string();
        let stem = rb_path.file_stem().and_then(|s| s.to_str()).unwrap_or("script");
        let sha = sha256_hex(&bytes);
        let id = sanitize_id(&format!("rb_{}_{}", stem, &sha[..6]));
        let dir = root.join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("could not create extension folder: {e}"))?;
        std::fs::write(dir.join(&file_name), &bytes).map_err(|e| format!("could not copy script: {e}"))?;
        let ext = Extension {
            id,
            name: stem.to_string(),
            version: "script".into(),
            author: "Unknown".into(),
            description: "Single Ruby script installed from disk.".into(),
            kind: "ruby".into(),
            source: "rb".into(),
            path: dir.display().to_string(),
            main_file: Some(file_name.clone()),
            files: vec![file_name],
            signature: fingerprint(&sha),
            sha256: sha,
            permissions: vec!["model_write".into()],
            enabled: false,
            trusted: false,
            installed_at: now_string(),
        };
        self.extensions.push(ext.clone());
        Ok(ext)
    }

    /// Install an RBZ package into `root/<id>/`. Requires user authorization to
    /// run (enabled stays false).
    pub fn install_rbz(&mut self, rbz_path: &Path, root: &Path) -> Result<Extension, String> {
        let bytes = std::fs::read(rbz_path).map_err(|e| format!("could not read RBZ: {e}"))?;
        let entries = read_zip(&bytes)?;
        if entries.is_empty() {
            return Err("RBZ archive contains no files".into());
        }
        let stem = rbz_path.file_stem().and_then(|s| s.to_str()).unwrap_or("extension");
        let sha = sha256_hex(&bytes);
        let id = sanitize_id(&format!("rbz_{}_{}", stem, &sha[..6]));
        let dir = root.join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("could not create extension folder: {e}"))?;
        let mut files = Vec::new();
        let mut manifest: Option<RawManifest> = None;
        let mut extracted: Vec<(String, Vec<u8>)> = Vec::new();
        for e in &entries {
            let rel = safe_relative_path(&e.name)
                .ok_or_else(|| format!("refusing unsafe path in archive: '{}'", e.name))?;
            let dest = dir.join(&rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("could not create folder: {e}"))?;
            }
            std::fs::write(&dest, &e.data).map_err(|e| format!("could not write '{}': {e}", rel.display()))?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.eq_ignore_ascii_case("extension.json") || rel_str.eq_ignore_ascii_case("manifest.json") {
                manifest = serde_json::from_slice::<RawManifest>(&e.data).ok();
            }
            files.push(rel_str);
            extracted.push((rel.to_string_lossy().to_lowercase(), e.data.clone()));
        }
        files.sort();
        // Choose a main script: manifest override, then root-level .rb files.
        let main = manifest
            .as_ref()
            .and_then(|m| m.main.clone())
            .filter(|m| files.iter().any(|f| f.eq_ignore_ascii_case(m)))
            .or_else(|| files.iter().find(|f| !f.contains('/') && f.to_ascii_lowercase().ends_with(".rb")).cloned())
            .or_else(|| files.iter().find(|f| f.to_ascii_lowercase().ends_with(".rb")).cloned());
        let m = manifest.unwrap_or_default();
        let ext = Extension {
            id,
            name: m.name.unwrap_or_else(|| stem.to_string()),
            version: m.version.unwrap_or_else(|| "1.0.0 (unverified)".into()),
            author: m.author.unwrap_or_else(|| "Unknown".into()),
            description: m
                .description
                .unwrap_or_else(|| "RBZ package installed from disk. Inspect its scripts before running.".into()),
            kind: "ruby".into(),
            source: "rbz".into(),
            path: dir.display().to_string(),
            main_file: main,
            files,
            signature: fingerprint(&sha),
            sha256: sha,
            permissions: m.permissions.unwrap_or_else(|| vec!["model_write".into()]),
            enabled: false,
            trusted: false,
            installed_at: now_string(),
        };
        self.extensions.push(ext.clone());
        Ok(ext)
    }

    /// Register a native DLL for inspection only. It is never loaded.
    pub fn register_native_inspect(&mut self, dll_path: &Path, root: &Path) -> Result<Extension, String> {
        let bytes = std::fs::read(dll_path).map_err(|e| format!("could not read DLL: {e}"))?;
        let name = dll_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("plugin.dll")
            .to_string();
        let stem = dll_path.file_stem().and_then(|s| s.to_str()).unwrap_or("plugin");
        let sha = sha256_hex(&bytes);
        let id = sanitize_id(&format!("native_{}_{}", stem, &sha[..6]));
        let dir = root.join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("could not create extension folder: {e}"))?;
        std::fs::write(dir.join(&name), &bytes).map_err(|e| format!("could not copy DLL: {e}"))?;
        let ext = Extension {
            id,
            name: stem.to_string(),
            version: "native DLL (inspection only)".into(),
            author: "Unknown".into(),
            description: "Native DLL inventoried for inspection. SketchCraft never loads untrusted DLLs.".into(),
            kind: "native".into(),
            source: "native-dll".into(),
            path: dir.display().to_string(),
            main_file: None,
            files: vec![name],
            signature: fingerprint(&sha),
            sha256: sha,
            permissions: vec!["native_code".into()],
            enabled: false,
            trusted: false,
            installed_at: now_string(),
        };
        self.extensions.push(ext.clone());
        Ok(ext)
    }

    pub fn remove(&mut self, id: &str, root: &Path) -> Result<bool, String> {
        let Some(idx) = self.find(id) else { return Ok(false) };
        let ext = self.extensions[idx].clone();
        let dir = Path::new(&ext.path);
        // Only delete folders inside the managed extensions root.
        let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        if let Ok(dir_canon) = dir.canonicalize() {
            if dir_canon.starts_with(&root_canon) && dir_canon != root_canon {
                if dir_canon.is_file() {
                    std::fs::remove_file(&dir_canon).map_err(|e| format!("could not remove file: {e}"))?;
                } else {
                    std::fs::remove_dir_all(&dir_canon).map_err(|e| format!("could not remove files: {e}"))?;
                }
            }
        }
        self.extensions.remove(idx);
        Ok(true)
    }

    pub fn read_main(&self, ext: &Extension) -> Result<String, String> {
        let main = ext.main_file.as_ref().ok_or("extension has no Ruby entry script")?;
        let base = Path::new(&ext.path);
        // Loose scripts registered in place point directly at the .rb file;
        // installed extensions point at their package folder.
        let path = if ext.source == "rb" && base.is_file() {
            base.to_path_buf()
        } else {
            base.join(main)
        };
        std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut central: Vec<u8> = Vec::new();
        for (name, data) in files {
            let local_off = out.len() as u32;
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).unwrap();
            let comp = enc.finish().unwrap();
            out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&8u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&comp);
            central.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&8u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&local_off.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn rbz_zip_reader_reads_deflated_entries() {
        let zip = make_zip(&[
            ("hello.rb", b"puts \"hi\"\n"),
            ("manifest.json", b"{\"name\":\"Hello\",\"version\":\"1.2.3\"}"),
        ]);
        let entries = read_zip(&zip).unwrap();
        assert_eq!(entries.len(), 2);
        let rb = entries.iter().find(|e| e.name == "hello.rb").unwrap();
        assert_eq!(rb.data, b"puts \"hi\"\n");
    }

    #[test]
    fn safe_paths_reject_traversal() {
        assert!(safe_relative_path("../evil.rb").is_none());
        assert!(safe_relative_path("a/../../evil.rb").is_none());
        assert!(safe_relative_path("C:/evil.rb").is_none());
        assert!(safe_relative_path("folder/ok.rb").is_some());
    }

    #[test]
    fn installs_rbz_disabled_until_approved() {
        let root = std::env::temp_dir().join(format!("ca_ext_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let zip = make_zip(&[
            ("loader.rb", b"puts \"loaded\"\n"),
            (
                "manifest.json",
                b"{\"name\":\"Sample Extension\",\"version\":\"0.9\",\"permissions\":[\"model_write\"]}",
            ),
        ]);
        let rbz = root.join("sample.rbz");
        std::fs::write(&rbz, zip).unwrap();
        let mut store = ExtensionStore::default();
        let ext = store.install_rbz(&rbz, &root).unwrap();
        assert_eq!(ext.name, "Sample Extension");
        assert_eq!(ext.main_file.as_deref(), Some("loader.rb"));
        assert!(!ext.enabled && !ext.trusted);
        assert!(store.read_main(&ext).unwrap().contains("loaded"));
        store.save(&root).unwrap();
        let mut loaded = ExtensionStore::load(&root);
        assert_eq!(loaded.extensions.len(), 1);
        loaded.remove(&ext.id, &root).unwrap();
        assert!(loaded.extensions.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
