//! Companion integration for Ghidra plus native PE inspection.
//!
//! SketchCraft never re-implements Ghidra and never executes analysed
//! binaries. It detects an existing Ghidra installation and Java runtime,
//! inspects PE files natively in Rust, prepares safe analysis copies and
//! drives Ghidra's own command-line tools (`analyzeHeadless`, `ghidraRun`) on
//! demand.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// PE inspection
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PeSection {
    pub name: String,
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub raw_size: u32,
    pub raw_pointer: u32,
    pub characteristics: u32,
}

impl PeSection {
    pub fn flags(&self) -> String {
        let mut s = String::new();
        if self.characteristics & 0x2000_0000 != 0 {
            s.push_str("R");
        }
        if self.characteristics & 0x8000_0000 != 0 {
            s.push_str("W");
        }
        if self.characteristics & 0x4000_0000 != 0 {
            s.push_str("X");
        }
        if s.is_empty() {
            s.push('-');
        }
        s
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ImportDll {
    pub dll: String,
    pub functions: Vec<String>,
    pub delay: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PeExport {
    pub name: String,
    pub ordinal: u32,
    pub rva: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PeInfo {
    pub is_64: bool,
    pub machine: String,
    pub machine_hex: u16,
    pub timestamp: u32,
    pub subsystem: String,
    pub image_base: u64,
    pub entry_point: u64,
    pub sections: Vec<PeSection>,
    pub imports: Vec<ImportDll>,
    pub exports: Vec<PeExport>,
    pub has_resources: bool,
    pub has_debug_dir: bool,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Dependency {
    pub dll: String,
    pub found: bool,
    pub location: String,
    pub delay: bool,
}

fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    b.get(off..off + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn u64_at(b: &[u8], off: usize) -> Option<u64> {
    b.get(off..off + 8).map(|s| {
        u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
    })
}
fn cstr_at(b: &[u8], off: usize, max: usize) -> Option<String> {
    if off >= b.len() {
        return None;
    }
    let end = (off + max).min(b.len());
    let slice = &b[off..end];
    let nul = slice.iter().position(|&c| c == 0)?;
    Some(String::from_utf8_lossy(&slice[..nul]).to_string())
}

fn machine_name(m: u16) -> String {
    match m {
        0x8664 => "x86-64 (AMD64)".into(),
        0x014c => "x86 (I386)".into(),
        0xaa64 => "ARM64".into(),
        0x01c0 | 0x01c4 => "ARM".into(),
        0x0200 => "Itanium".into(),
        other => format!("unknown (0x{other:04x})"),
    }
}

fn subsystem_name(s: u16) -> String {
    match s {
        1 => "Native".into(),
        2 => "Windows GUI".into(),
        3 => "Windows Console".into(),
        5 => "OS/2 Console".into(),
        7 => "POSIX Console".into(),
        9 => "Windows CE".into(),
        10 => "EFI Application".into(),
        16 => "Windows Boot".into(),
        other => format!("unknown ({other})"),
    }
}

struct SectionSpan {
    va: u32,
    virtual_size: u32,
    raw_ptr: u32,
    raw_size: u32,
}

struct PeContext<'a> {
    data: &'a [u8],
    sections: Vec<SectionSpan>,
    is_64: bool,
    image_base: u64,
}

impl<'a> PeContext<'a> {
    fn rva_to_off(&self, rva: u32) -> Option<usize> {
        for s in &self.sections {
            let span = s.virtual_size.max(s.raw_size);
            if rva >= s.va && rva < s.va.saturating_add(span) {
                let delta = rva - s.va;
                if delta >= s.raw_size {
                    return None;
                }
                let off = (s.raw_ptr + delta) as usize;
                if off < self.data.len() {
                    return Some(off);
                }
            }
        }
        None
    }
}

/// Parse PE headers, sections, imports and exports from raw bytes.
pub fn parse_pe(data: &[u8]) -> Result<PeInfo, String> {
    if data.len() < 64 || &data[0..2] != b"MZ" {
        return Err("not a PE file (missing MZ signature)".into());
    }
    let pe_off = u32_at(data, 0x3c).ok_or("truncated DOS header")? as usize;
    if data.get(pe_off..pe_off + 4) != Some(b"PE\0\0".as_slice()) {
        return Err("not a PE file (missing PE signature)".into());
    }
    let coff = pe_off + 4;
    let machine = u16_at(data, coff).ok_or("truncated COFF header")?;
    let num_sections = u16_at(data, coff + 2).ok_or("truncated COFF header")? as usize;
    let timestamp = u32_at(data, coff + 4).unwrap_or(0);
    let size_opt = u16_at(data, coff + 16).ok_or("truncated COFF header")? as usize;
    let opt = coff + 20;
    let magic = u16_at(data, opt).ok_or("truncated optional header")?;
    let is_64 = match magic {
        0x10b => false,
        0x20b => true,
        other => return Err(format!("unknown PE optional header magic 0x{other:04x}")),
    };
    let entry_rva = u32_at(data, opt + 16).unwrap_or(0);
    let image_base = if is_64 {
        u64_at(data, opt + 24).unwrap_or(0)
    } else {
        u32_at(data, opt + 28).unwrap_or(0) as u64
    };
    let subsystem = u16_at(data, opt + 68).unwrap_or(0);
    let num_dirs = u32_at(data, opt + if is_64 { 108 } else { 92 }).unwrap_or(0) as usize;
    let dirs_off = opt + if is_64 { 112 } else { 96 };

    let mut sections = Vec::new();
    let mut spans = Vec::new();
    let sec_off = opt + size_opt;
    for i in 0..num_sections.min(256) {
        let o = sec_off + i * 40;
        if o + 40 > data.len() {
            break;
        }
        let raw_name = &data[o..o + 8];
        let name = String::from_utf8_lossy(raw_name)
            .trim_end_matches('\0')
            .trim()
            .to_string();
        let virtual_size = u32_at(data, o + 8).unwrap_or(0);
        let va = u32_at(data, o + 12).unwrap_or(0);
        let raw_size = u32_at(data, o + 16).unwrap_or(0);
        let raw_ptr = u32_at(data, o + 20).unwrap_or(0);
        let characteristics = u32_at(data, o + 36).unwrap_or(0);
        sections.push(PeSection {
            name,
            virtual_size,
            virtual_address: va,
            raw_size,
            raw_pointer: raw_ptr,
            characteristics,
        });
        spans.push(SectionSpan {
            va,
            virtual_size,
            raw_ptr,
            raw_size,
        });
    }
    let ctx = PeContext {
        data,
        sections: spans,
        is_64,
        image_base,
    };
    let dir = |idx: usize| -> (u32, u32) {
        if idx < num_dirs {
            let o = dirs_off + idx * 8;
            (
                u32_at(data, o).unwrap_or(0),
                u32_at(data, o + 4).unwrap_or(0),
            )
        } else {
            (0, 0)
        }
    };

    // Imports.
    let mut imports: Vec<ImportDll> = Vec::new();
    let (imp_rva, imp_size) = dir(1);
    if imp_rva != 0 && imp_size != 0 {
        if let Some(mut off) = ctx.rva_to_off(imp_rva) {
            for _ in 0..256 {
                let oft = match u32_at(data, off) {
                    Some(v) => v,
                    None => break,
                };
                let name_rva = match u32_at(data, off + 12) {
                    Some(v) => v,
                    None => break,
                };
                let ft = u32_at(data, off + 16).unwrap_or(0);
                if oft == 0 && name_rva == 0 && ft == 0 {
                    break;
                }
                off += 20;
                let dll = match ctx
                    .rva_to_off(name_rva)
                    .and_then(|o| cstr_at(data, o, 256))
                {
                    Some(n) if !n.is_empty() => n,
                    _ => break,
                };
                let thunk_rva = if oft != 0 { oft } else { ft };
                let mut functions = Vec::new();
                if let Some(mut toff) = ctx.rva_to_off(thunk_rva) {
                    let step = if is_64 { 8 } else { 4 };
                    for _ in 0..2048 {
                        let val = if is_64 {
                            match u64_at(data, toff) {
                                Some(v) => v,
                                None => break,
                            }
                        } else {
                            match u32_at(data, toff) {
                                Some(v) => v as u64,
                                None => break,
                            }
                        };
                        toff += step;
                        if val == 0 {
                            break;
                        }
                        let ord_flag = if is_64 {
                            1u64 << 63
                        } else {
                            1u64 << 31
                        };
                        if val & ord_flag != 0 {
                            functions.push(format!("Ordinal {}", val & 0xffff));
                        } else if let Some(noff) = ctx.rva_to_off(val as u32) {
                            if let Some(fname) = cstr_at(data, noff + 2, 256) {
                                functions.push(fname);
                            }
                        }
                    }
                }
                imports.push(ImportDll {
                    dll,
                    functions,
                    delay: false,
                });
            }
        }
    }

    // Delay imports (data directory 13).
    let (delay_rva, delay_size) = dir(13);
    if delay_rva != 0 && delay_size != 0 {
        if let Some(mut off) = ctx.rva_to_off(delay_rva) {
            for _ in 0..128 {
                let attrs = match u32_at(data, off) {
                    Some(v) => v,
                    None => break,
                };
                let name_field = match u32_at(data, off + 4) {
                    Some(v) => v,
                    None => break,
                };
                let int_field = u32_at(data, off + 16).unwrap_or(0);
                if name_field == 0 && int_field == 0 {
                    break;
                }
                off += 32;
                let name_rva = if attrs & 1 == 0 {
                    (name_field as u64).saturating_sub(image_base) as u32
                } else {
                    name_field
                };
                if let Some(dll) = ctx
                    .rva_to_off(name_rva)
                    .and_then(|o| cstr_at(data, o, 256))
                {
                    if !dll.is_empty() {
                        imports.push(ImportDll {
                            dll,
                            functions: Vec::new(),
                            delay: true,
                        });
                    }
                }
            }
        }
    }

    // Exports.
    let mut exports: Vec<PeExport> = Vec::new();
    let (exp_rva, exp_size) = dir(0);
    if exp_rva != 0 && exp_size != 0 {
        if let Some(off) = ctx.rva_to_off(exp_rva) {
            let base_ord = u32_at(data, off + 16).unwrap_or(1);
            let n_funcs = u32_at(data, off + 20).unwrap_or(0) as usize;
            let n_names = u32_at(data, off + 24).unwrap_or(0) as usize;
            let funcs_rva = u32_at(data, off + 28).unwrap_or(0);
            let names_rva = u32_at(data, off + 32).unwrap_or(0);
            let ords_rva = u32_at(data, off + 36).unwrap_or(0);
            if let (Some(foff), Some(noff), Some(ooff)) = (
                ctx.rva_to_off(funcs_rva),
                ctx.rva_to_off(names_rva),
                ctx.rva_to_off(ords_rva),
            ) {
                for i in 0..n_names.min(4096) {
                    let name_rva = match u32_at(data, noff + i * 4) {
                        Some(v) => v,
                        None => break,
                    };
                    let ord_idx = u16_at(data, ooff + i * 2).unwrap_or(0xffff) as usize;
                    if ord_idx >= n_funcs {
                        continue;
                    }
                    let func_rva = u32_at(data, foff + ord_idx * 4).unwrap_or(0);
                    if let Some(n) = ctx.rva_to_off(name_rva).and_then(|o| cstr_at(data, o, 512)) {
                        exports.push(PeExport {
                            name: n,
                            ordinal: base_ord + ord_idx as u32,
                            rva: func_rva,
                        });
                    }
                }
            }
        }
    }

    let (res_rva, res_size) = dir(2);
    let (dbg_rva, dbg_size) = dir(6);
    Ok(PeInfo {
        is_64,
        machine: machine_name(machine),
        machine_hex: machine,
        timestamp,
        subsystem: subsystem_name(subsystem),
        image_base,
        entry_point: image_base + entry_rva as u64,
        sections,
        imports,
        exports,
        has_resources: res_rva != 0 && res_size != 0,
        has_debug_dir: dbg_rva != 0 && dbg_size != 0,
        size: data.len() as u64,
    })
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("could not open {}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

pub fn inspect_pe(path: &str) -> Result<PeInfo, String> {
    let data = std::fs::read(path).map_err(|e| format!("could not read {path}: {e}"))?;
    parse_pe(&data)
}

// ---------------------------------------------------------------------------
// Workspace records
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BinaryRecord {
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub copy_path: String,
    pub sha256: String,
    pub size: u64,
    pub added_at: String,
    pub pe: Option<PeInfo>,
    pub dependencies: Vec<Dependency>,
    pub status: String,
    pub notes: Vec<String>,
    pub reports: Vec<String>,
    pub ghidra_project: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub time: String,
    pub action: String,
    pub binary: String,
    pub detail: String,
    pub success: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GhidraWorkspace {
    pub configured_ghidra: Option<String>,
    pub configured_java: Option<String>,
    pub project_name: String,
    pub project_dir: String,
    pub records: Vec<BinaryRecord>,
    pub history: Vec<HistoryEntry>,
    pub exported_reports: Vec<String>,
}

impl GhidraWorkspace {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("could not save workspace: {e}"))
    }
    pub fn log(&mut self, action: &str, binary: &str, detail: &str, success: bool) {
        self.history.push(HistoryEntry {
            time: now_string(),
            action: action.to_string(),
            binary: binary.to_string(),
            detail: detail.to_string(),
            success,
        });
        if self.history.len() > 300 {
            let excess = self.history.len() - 300;
            self.history.drain(0..excess);
        }
    }
}

pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

// ---------------------------------------------------------------------------
// Java and Ghidra detection
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JavaInfo {
    pub found: bool,
    pub path: Option<String>,
    pub home: Option<String>,
    pub version: Option<String>,
    pub major: Option<u32>,
    pub source: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GhidraInstall {
    pub found: bool,
    pub root: Option<String>,
    pub version: Option<String>,
    pub headless: Option<String>,
    pub gui_launcher: Option<String>,
    pub source: String,
    pub java: JavaInfo,
    pub compatible: Option<bool>,
    pub message: String,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn env_any(keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Ok(v) = std::env::var(k) {
            let v = v.trim().trim_matches('"').to_string();
            if !v.is_empty() && Path::new(&v).exists() {
                return Some(v);
            }
        }
    }
    None
}

fn probe_java(exe: &Path, source: &str) -> JavaInfo {
    let output = Command::new(exe)
        .arg("-version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags_no_window()
        .output();
    let mut info = JavaInfo {
        found: true,
        path: Some(exe.display().to_string()),
        home: exe.parent().and_then(|p| p.parent()).map(|p| p.display().to_string()),
        version: None,
        major: None,
        source: source.to_string(),
    };
    if let Ok(out) = output {
        let mut text = String::from_utf8_lossy(&out.stderr).to_string();
        text.push_str(&String::from_utf8_lossy(&out.stdout));
        if let Some(start) = text.find("version \"") {
            let rest = &text[start + 9..];
            if let Some(end) = rest.find('"') {
                let ver = rest[..end].to_string();
                let major = parse_java_major(&ver);
                info.major = major;
                info.version = Some(ver);
            }
        }
    }
    info
}

fn parse_java_major(v: &str) -> Option<u32> {
    let mut parts = v.split(['.', '_', '-', '+']);
    let first = parts.next()?;
    let n: u32 = first.parse().ok()?;
    if n == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(n)
    }
}

fn path_java() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let cand = dir.join("java.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn scan_java_dirs() -> Option<PathBuf> {
    let roots = [
        "C:\\Program Files\\Microsoft",
        "C:\\Program Files\\Eclipse Adoptium",
        "C:\\Program Files\\Java",
        "C:\\Program Files\\Zulu",
        "C:\\Program Files\\Amazon Corretto",
        "C:\\Program Files\\BellSoft",
    ];
    for root in roots {
        if let Ok(rd) = std::fs::read_dir(root) {
            let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
            dirs.sort();
            dirs.reverse();
            for d in dirs {
                let cand = d.join("bin").join("java.exe");
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

/// Detect a Java runtime: configured path, JAVA_HOME, PATH, then standard dirs.
pub fn detect_java(configured: Option<&str>) -> JavaInfo {
    if let Some(p) = configured {
        let pp = Path::new(p);
        let exe = if pp.is_dir() { pp.join("bin").join("java.exe") } else { pp.to_path_buf() };
        if exe.is_file() {
            return probe_java(&exe, "configured");
        }
    }
    if let Some(home) = std::env::var("JAVA_HOME").ok() {
        let exe = Path::new(home.trim_matches('"')).join("bin").join("java.exe");
        if exe.is_file() {
            return probe_java(&exe, "JAVA_HOME");
        }
    }
    if let Some(exe) = path_java() {
        return probe_java(&exe, "PATH");
    }
    if let Some(exe) = scan_java_dirs() {
        return probe_java(&exe, "standard install folder");
    }
    JavaInfo {
        found: false,
        source: "not found".into(),
        ..Default::default()
    }
}

fn find_ghidra_in(candidate: &Path, depth: usize) -> Option<PathBuf> {
    if candidate.join("support").join("analyzeHeadless.bat").is_file() {
        return Some(candidate.to_path_buf());
    }
    if depth > 0 {
        if let Ok(rd) = std::fs::read_dir(candidate) {
            let mut children: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            children.sort();
            for c in children {
                if let Some(name) = c.file_name().and_then(|n| n.to_str()) {
                    if name.to_lowercase().contains("ghidra") {
                        if let Some(found) = find_ghidra_in(&c, depth - 1) {
                            return Some(found);
                        }
                    }
                }
            }
        }
    }
    None
}

fn read_ghidra_version(root: &Path) -> Option<String> {
    let props = root.join("Ghidra").join("application.properties");
    let text = std::fs::read_to_string(props).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("application.version=") {
            return Some(v.trim().to_string());
        }
    }
    None
}

fn java_major_of(version: &str) -> Option<u32> {
    parse_java_major(version)
}

/// Detect a Ghidra installation. Never downloads or installs anything.
pub fn detect_ghidra(configured: Option<&str>, configured_java: Option<&str>) -> GhidraInstall {
    let java = detect_java(configured_java);
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(c) = configured {
        candidates.push((PathBuf::from(c), "configured".into()));
    }
    for key in ["GHIDRA_HOME", "GHIDRA_INSTALL_DIR"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim().trim_matches('"').to_string();
            if !v.is_empty() {
                candidates.push((PathBuf::from(v), key.to_string()));
            }
        }
    }
    let exe = exe_dir();
    candidates.push((exe.join("tools").join("ghidra"), "application tools folder".into()));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push((cwd.join("tools").join("ghidra"), "workspace tools folder".into()));
        if let Some(p) = cwd.parent() {
            candidates.push((p.join("tools").join("ghidra"), "workspace tools folder".into()));
        }
    }
    candidates.push((PathBuf::from("C:\\ghidra"), "C:\\ghidra".into()));
    for root in ["C:\\", "D:\\", "C:\\Program Files", "C:\\Program Files (x86)", "C:\\tools"] {
        if let Ok(rd) = std::fs::read_dir(root) {
            let mut dirs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| n.to_lowercase().starts_with("ghidra"))
                            .unwrap_or(false)
                })
                .collect();
            dirs.sort();
            for d in dirs {
                candidates.push((d, "system scan".into()));
            }
        }
    }
    let mut found: Option<(PathBuf, String)> = None;
    for (cand, source) in candidates {
        if let Some(root) = find_ghidra_in(&cand, 2) {
            found = Some((root, source));
            break;
        }
    }
    let Some((root, source)) = found else {
        return GhidraInstall {
            found: false,
            root: None,
            version: None,
            headless: None,
            gui_launcher: None,
            source: "not found".into(),
            java: java.clone(),
            compatible: None,
            message: "Ghidra was not found. Install it yourself (or point to an existing installation) in the workbench; nothing is downloaded automatically.".into(),
        };
    };
    let version = read_ghidra_version(&root);
    let headless = root.join("support").join("analyzeHeadless.bat");
    let gui = root.join("ghidraRun.bat");
    let mut message = String::new();
    let mut compatible = None;
    match (&version, &java.version) {
        (Some(gv), Some(jv)) => {
            let gm = java_major_of(gv).unwrap_or(0);
            let jm = java_major_of(jv).unwrap_or(0);
            let required = if gm >= 11 { 21 } else if gm >= 10 { 17 } else { 11 };
            compatible = Some(jm >= required);
            if jm >= required {
                message = format!("Ghidra {gv} with Java {jv} looks compatible.");
            } else {
                message = format!(
                    "Ghidra {gv} normally needs JDK {required} or newer, but Java {jv} was found. Analysis may fail."
                );
            }
        }
        (Some(gv), None) => {
            message = format!("Ghidra {gv} found, but no Java runtime was detected. Install JDK 21 (or the version your Ghidra requires) yourself.");
        }
        _ => {
            message = "Ghidra found, but its version could not be read. Check the installation folder.".into();
        }
    }
    GhidraInstall {
        found: true,
        root: Some(root.display().to_string()),
        version,
        headless: headless.is_file().then(|| headless.display().to_string()),
        gui_launcher: gui.is_file().then(|| gui.display().to_string()),
        source,
        java,
        compatible,
        message,
    }
}

trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}
impl NoWindow for Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x0800_0000);
        }
        self
    }
}

// ---------------------------------------------------------------------------
// Analysis copy, dependency resolution, reports
// ---------------------------------------------------------------------------

/// Copy a binary into the analysis folder without touching the original, and
/// hash both. Returns (copy path, sha256, size).
pub fn create_analysis_copy(source: &Path, analysis_dir: &Path) -> Result<(PathBuf, String, u64), String> {
    let bytes = std::fs::read(source).map_err(|e| format!("could not read {}: {e}", source.display()))?;
    let sha = sha256_bytes(&bytes);
    std::fs::create_dir_all(analysis_dir).map_err(|e| format!("could not create analysis folder: {e}"))?;
    let stem = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("binary.bin")
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_' && c != '-', "_");
    let copy = analysis_dir.join(format!("{}_{}", &sha[..12], stem));
    if !copy.exists() {
        std::fs::write(&copy, &bytes).map_err(|e| format!("could not write analysis copy: {e}"))?;
    }
    Ok((copy, sha, bytes.len() as u64))
}

pub fn resolve_dependencies(pe: &PeInfo) -> Vec<Dependency> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for imp in &pe.imports {
        let key = imp.dll.to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let lower = imp.dll.to_lowercase();
        let mut found = PathBuf::new();
        if lower.ends_with(".dll") {
            for dir in ["C:\\Windows\\System32", "C:\\Windows\\SysWOW64", "C:\\Windows"] {
                let p = Path::new(dir).join(&imp.dll);
                if p.is_file() {
                    found = p;
                    break;
                }
            }
        }
        out.push(Dependency {
            dll: imp.dll.clone(),
            found: !found.as_os_str().is_empty(),
            location: if found.as_os_str().is_empty() {
                "not found in Windows system folders".into()
            } else {
                found.display().to_string()
            },
            delay: imp.delay,
        });
    }
    out.sort_by(|a, b| b.found.cmp(&a.found).then_with(|| a.dll.cmp(&b.dll)));
    out
}

/// Build a structured binary record from an arbitrary file.
pub fn analyse_binary_file(source: &Path, analysis_dir: &Path) -> Result<BinaryRecord, String> {
    let (copy, sha, size) = create_analysis_copy(source, analysis_dir)?;
    let name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("binary")
        .to_string();
    let mut rec = BinaryRecord {
        id: format!("bin-{}", &sha[..12]),
        name,
        original_path: source.display().to_string(),
        copy_path: copy.display().to_string(),
        sha256: sha,
        size,
        added_at: now_string(),
        pe: None,
        dependencies: Vec::new(),
        status: "Inspected".into(),
        notes: vec!["Original file was not modified; analysis uses a byte-identical copy.".into()],
        reports: Vec::new(),
        ghidra_project: None,
        error: None,
    };
    match std::fs::read(&copy).map_err(|e| e.to_string()).and_then(|d| parse_pe(&d)) {
        Ok(pe) => {
            rec.dependencies = resolve_dependencies(&pe);
            rec.pe = Some(pe);
        }
        Err(e) => {
            rec.status = "Not a PE file".into();
            rec.error = Some(e.clone());
            rec.notes.push(format!("PE inspection: {e}"));
        }
    }
    Ok(rec)
}

/// Export a Markdown + JSON report for a binary record.
pub fn export_report(record: &BinaryRecord, reports_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(reports_dir).map_err(|e| format!("could not create reports folder: {e}"))?;
    let base = record
        .name
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_' && c != '-', "_");
    let md_path = reports_dir.join(format!("{}_{}.md", &record.sha256[..8.min(record.sha256.len())], base));
    let json_path = reports_dir.join(format!("{}_{}.json", &record.sha256[..8.min(record.sha256.len())], base));
    let mut md = String::new();
    md.push_str(&format!("# Binary analysis report: {}\n\n", record.name));
    md.push_str(&format!("Generated: {}\n\n", now_string()));
    md.push_str(&format!("- Original path: `{}`\n", record.original_path));
    md.push_str(&format!("- Analysis copy: `{}`\n", record.copy_path));
    md.push_str(&format!("- SHA-256: `{}`\n", record.sha256));
    md.push_str(&format!("- Size: {} bytes\n", record.size));
    md.push_str(&format!("- Status: {}\n\n", record.status));
    if let Some(pe) = &record.pe {
        md.push_str("## PE headers\n\n");
        md.push_str(&format!("- Architecture: {}\n", pe.machine));
        md.push_str(&format!("- 64-bit: {}\n", pe.is_64));
        md.push_str(&format!("- Subsystem: {}\n", pe.subsystem));
        md.push_str(&format!("- Image base: 0x{:X}\n", pe.image_base));
        md.push_str(&format!("- Entry point: 0x{:X}\n", pe.entry_point));
        md.push_str(&format!("- Timestamp: {}\n", pe.timestamp));
        md.push_str(&format!("- Resources: {}\n", pe.has_resources));
        md.push_str(&format!("- Debug directory: {}\n\n", pe.has_debug_dir));
        md.push_str("## Sections\n\n| Name | RVA | Virtual size | Raw size | Flags |\n|---|---|---|---|---|\n");
        for s in &pe.sections {
            md.push_str(&format!(
                "| {} | 0x{:X} | {} | {} | {} |\n",
                s.name, s.virtual_address, s.virtual_size, s.raw_size, s.flags()
            ));
        }
        md.push_str("\n## Imports\n\n");
        for imp in &pe.imports {
            md.push_str(&format!(
                "- **{}**{} ({} functions)\n",
                imp.dll,
                if imp.delay { " [delay-loaded]" } else { "" },
                imp.functions.len()
            ));
            for f in imp.functions.iter().take(40) {
                md.push_str(&format!("  - {}\n", f));
            }
            if imp.functions.len() > 40 {
                md.push_str(&format!("  - ... {} more\n", imp.functions.len() - 40));
            }
        }
        md.push_str("\n## Exports\n\n");
        if pe.exports.is_empty() {
            md.push_str("No named exports.\n");
        }
        for e in &pe.exports {
            md.push_str(&format!("- {} (ordinal {}, RVA 0x{:X})\n", e.name, e.ordinal, e.rva));
        }
        md.push_str("\n## Dependencies\n\n| DLL | Found | Location |\n|---|---|---|\n");
        for d in &record.dependencies {
            md.push_str(&format!("| {} | {} | {} |\n", d.dll, if d.found { "yes" } else { "no" }, d.location));
        }
    } else {
        md.push_str("## PE inspection\n\n");
        md.push_str(&format!("{}: {}\n", record.name, record.error.clone().unwrap_or_else(|| "not a PE file".into())));
    }
    if let Some(proj) = &record.ghidra_project {
        md.push_str(&format!("\n## Ghidra project\n\n- {}\n", proj));
    }
    if !record.notes.is_empty() {
        md.push_str("\n## Notes\n\n");
        for n in &record.notes {
            md.push_str(&format!("- {}\n", n));
        }
    }
    std::fs::write(&md_path, md).map_err(|e| format!("could not write report: {e}"))?;
    let json = serde_json::to_string_pretty(record).map_err(|e| e.to_string())?;
    std::fs::write(&json_path, json).map_err(|e| format!("could not write JSON report: {e}"))?;
    Ok(md_path)
}

// ---------------------------------------------------------------------------
// Launching Ghidra
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct HeadlessResult {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub log: String,
    pub project_gpr: Option<String>,
    pub timed_out: bool,
    pub report_path: Option<String>,
}

fn ghidra_env(cmd: &mut Command, ghidra: &GhidraInstall) {
    if let Some(java) = &ghidra.java.home {
        cmd.env("JAVA_HOME", java);
    }
    if let Some(root) = &ghidra.root {
        cmd.env("GHIDRA_HOME", root);
    }
}

fn sanitized_project_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "SketchCraftProject".into()
    } else {
        cleaned
    }
}

/// Launch the Ghidra GUI on demand. Returns the spawned PID.
pub fn launch_gui(ghidra: &GhidraInstall, project_gpr: Option<&Path>) -> Result<u32, String> {
    let launcher = ghidra
        .gui_launcher
        .as_ref()
        .ok_or("Ghidra GUI launcher (ghidraRun.bat) was not found")?;
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", launcher]);
    if let Some(p) = project_gpr {
        cmd.arg(p);
    }
    ghidra_env(&mut cmd, ghidra);
    let child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start Ghidra: {e}"))?;
    Ok(child.id())
}

/// Run Ghidra's Headless Analyzer on an analysis copy. Blocks until finished or
/// the timeout elapses; call from a worker thread.
pub fn run_headless(
    ghidra: &GhidraInstall,
    project_dir: &Path,
    project_name: &str,
    binary: &Path,
    post_script: Option<&Path>,
    timeout_secs: u64,
) -> Result<HeadlessResult, String> {
    let headless = ghidra
        .headless
        .as_ref()
        .ok_or("Ghidra Headless Analyzer (analyzeHeadless.bat) was not found")?;
    let project_name = sanitized_project_name(project_name);
    std::fs::create_dir_all(project_dir).map_err(|e| format!("could not create project folder: {e}"))?;
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", headless]);
    cmd.arg(project_dir);
    cmd.arg(&project_name);
    cmd.arg("-import");
    cmd.arg(binary);
    cmd.arg("-overwrite");
    cmd.arg("-analysisTimeoutPerFile").arg("180");
    if let Some(script) = post_script {
        if let (Some(dir), Some(file)) = (script.parent(), script.file_name()) {
            cmd.arg("-scriptPath").arg(dir);
            // Post-scripts are passed by file stem (Ghidra resolves .java/.py).
            let stem = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if !stem.is_empty() {
                cmd.arg("-postScript").arg(stem);
            }
        }
    }
    ghidra_env(&mut cmd, ghidra);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags_no_window();
    let mut child = cmd.spawn().map_err(|e| format!("could not start Ghidra Headless: {e}"))?;
    let started = Instant::now();
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if started.elapsed() >= Duration::from_secs(timeout_secs.max(5)) {
                    let _ = child.kill();
                    timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(format!("headless process error: {e}")),
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("could not collect Ghidra output: {e}"))?;
    let mut log = String::from_utf8_lossy(&output.stdout).to_string();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    if log.len() > 200_000 {
        let cut = log.len() - 200_000;
        log = log[cut..].to_string();
    }
    let gpr = project_dir.join(format!("{project_name}.gpr"));
    Ok(HeadlessResult {
        success: !timed_out && output.status.success() && gpr.is_file(),
        exit_code: output.status.code(),
        log,
        project_gpr: gpr.is_file().then(|| gpr.display().to_string()),
        timed_out,
        report_path: None,
    })
}

/// Best-effort project creation with no import (uses an empty dummy import to
/// let Ghidra create the project files).
pub fn create_project(ghidra: &GhidraInstall, project_dir: &Path, project_name: &str, timeout_secs: u64) -> Result<HeadlessResult, String> {
    let headless = ghidra
        .headless
        .as_ref()
        .ok_or("Ghidra Headless Analyzer (analyzeHeadless.bat) was not found")?;
    let project_name = sanitized_project_name(project_name);
    std::fs::create_dir_all(project_dir).map_err(|e| format!("could not create project folder: {e}"))?;
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", headless]);
    cmd.arg(project_dir);
    cmd.arg(&project_name);
    cmd.arg("-readOnly").arg("false");
    // Ghidra creates the project when importing; import a README marker.
    let marker = project_dir.join("_project_marker.txt");
    std::fs::write(&marker, "SketchCraft 3D Ghidra project marker\n").map_err(|e| e.to_string())?;
    cmd.arg("-import").arg(&marker);
    cmd.arg("-noanalysis");
    ghidra_env(&mut cmd, ghidra);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags_no_window();
    let mut child = cmd.spawn().map_err(|e| format!("could not start Ghidra Headless: {e}"))?;
    let started = Instant::now();
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if started.elapsed() >= Duration::from_secs(timeout_secs.max(5)) {
                    let _ = child.kill();
                    timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(format!("headless process error: {e}")),
        }
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let mut log = String::from_utf8_lossy(&output.stdout).to_string();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    let gpr = project_dir.join(format!("{project_name}.gpr"));
    Ok(HeadlessResult {
        success: !timed_out && gpr.is_file(),
        exit_code: output.status.code(),
        log,
        project_gpr: gpr.is_file().then(|| gpr.display().to_string()),
        timed_out,
        report_path: None,
    })
}

/// List Ghidra script files (.java/.py/.js) from the user script folder and,
/// when present, the installation's Base scripts folder.
pub fn list_scripts(ghidra: Option<&GhidraInstall>, user_script_dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut scan = |dir: &Path, origin: &str, limit: usize| {
        if let Ok(rd) = std::fs::read_dir(dir) {
            let mut entries: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| ["java", "py", "js"].contains(&e.to_ascii_lowercase().as_str()))
                            .unwrap_or(false)
                })
                .collect();
            entries.sort();
            for p in entries.into_iter().take(limit) {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                out.push((name, format!("{origin}: {}", p.display())));
            }
        }
    };
    scan(user_script_dir, "User", 200);
    if let Some(g) = ghidra {
        if let Some(root) = &g.root {
            let base = Path::new(root).join("Ghidra").join("Features").join("Base").join("ghidra_scripts");
            scan(&base, "Ghidra Base", 400);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pe_parser_rejects_non_pe() {
        assert!(parse_pe(b"not a pe file at all, just some text").is_err());
        let mut tiny = vec![0u8; 64];
        tiny[0] = b'M';
        tiny[1] = b'Z';
        tiny[0x3c] = 0x40;
        tiny.extend_from_slice(b"PE\0\0");
        assert!(parse_pe(&tiny).is_err());
    }

    #[test]
    fn reports_itself_as_a_pe_x64() {
        let exe = std::env::current_exe().unwrap();
        let info = inspect_pe(&exe.display().to_string()).unwrap();
        assert!(info.is_64, "test exe should be 64-bit");
        assert!(info.machine.contains("x86-64"));
        assert!(!info.sections.is_empty());
        assert!(info.imports.iter().any(|i| i.dll.to_lowercase().contains(".dll")));
        assert!(info.size > 1000);
    }

    #[test]
    fn analysis_copy_does_not_touch_original_and_matches_hash() {
        let exe = std::env::current_exe().unwrap();
        let dir = std::env::temp_dir().join(format!("ca_ghidra_test_{}", std::process::id()));
        let (copy, sha, size) = create_analysis_copy(&exe, &dir).unwrap();
        assert_eq!(sha256_file(&exe).unwrap(), sha);
        assert_eq!(std::fs::metadata(&copy).unwrap().len(), size);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn java_major_parsing_handles_legacy_versions() {
        assert_eq!(parse_java_major("17.0.20.8"), Some(17));
        assert_eq!(parse_java_major("1.8.0_401"), Some(8));
        assert_eq!(parse_java_major("21.0.3+9-LTS"), Some(21));
    }
}
