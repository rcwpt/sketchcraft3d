//! Secondary native windows: Developer & Reverse Engineering Workbench, Ruby
//! console, script editor, Extension Manager and the compatibility report.

use crate::cmd;
use crate::scene::format_bytes;
use crate::ui::{self, draw_button, Button, Glyph, Rect, Theme};
use crate::win32::{self, Canvas, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK};
use crate::{App, TabHit};
use ca_document::ObjKind;
use ca_ghidra_bridge::*;

#[derive(Clone, Debug)]
pub struct HeadlessDone {
    pub binary_id: String,
    pub action: String,
    pub result: Result<HeadlessResult, String>,
}

pub struct WorkbenchState {
    pub nav: usize,
    pub selected_bin: Option<String>,
    pub scroll: i32,
    pub scripts: Vec<(String, String)>,
    pub busy: bool,
    pub log: String,
    pub message: String,
    pub selected_script: Option<usize>,
    pub pending: Option<std::sync::mpsc::Receiver<HeadlessDone>>,
    pub pending_binary: String,
    pub pending_action: String,
}

impl Default for WorkbenchState {
    fn default() -> Self {
        Self {
            nav: 0,
            selected_bin: None,
            scroll: 0,
            scripts: Vec::new(),
            busy: false,
            log: String::new(),
            message: String::new(),
            selected_script: None,
            pending: None,
            pending_binary: String::new(),
            pending_action: String::new(),
        }
    }
}

pub const WB_NAV: [&str; 7] = [
    "Ghidra Manager",
    "Project Manager",
    "Analysis Queue",
    "Analysis History",
    "Exported Reports",
    "Script Manager",
    "Dependency Inspector",
];

pub struct WbLayout {
    pub content: Rect,
    pub nav: Vec<(Rect, &'static str)>,
    pub buttons: Vec<Button>,
    pub list_top: i32,
}

fn flow_buttons(s: f32, content: Rect, y: i32, items: &[(u16, &str, bool, bool, bool)]) -> (Vec<Button>, i32) {
    let mut out = Vec::new();
    let h = (30.0 * s).round() as i32;
    let gap = (8.0 * s).round() as i32;
    let mut x = content.x;
    let mut yy = y;
    let mut max_w = content.w;
    for (id, label, enabled, primary, danger) in items {
        let w = ((label.chars().count() as f32 * 7.0 + 34.0) * s).round() as i32;
        if x + w > content.x + max_w && x > content.x {
            x = content.x;
            yy += h + gap;
        }
        out.push(Button {
            rect: Rect::new(x, yy, w.min(max_w), h),
            id: *id,
            glyph: None,
            label: label.to_string(),
            active: *primary,
            enabled: *enabled,
            tip: String::new(),
        });
        x += w + gap;
    }
    (out, yy + h + (10.0 * s).round() as i32)
}

pub fn wb_layout(app: &App, w: i32, h: i32) -> WbLayout {
    let s = app.dpi_scale;
    let px = |v: f32| (v * s).round() as i32;
    let nav_w = px(206.0);
    let header_h = px(56.0);
    let footer_h = px(30.0);
    let mut nav = Vec::new();
    let mut y = header_h + px(10.0);
    for name in WB_NAV {
        nav.push((Rect::new(0, y, nav_w, px(38.0)), name));
        y += px(40.0);
    }
    let content = Rect::new(
        nav_w + px(22.0),
        header_h + px(14.0),
        (w - nav_w - px(44.0)).max(100),
        (h - header_h - footer_h - px(28.0)).max(100),
    );
    let g = &app.ghidra_install;
    let has_sel = app.wb.selected_bin.is_some();
    let sel_pe = app
        .wb
        .selected_bin
        .as_ref()
        .and_then(|id| app.ghidra.records.iter().find(|r| &r.id == id))
        .map(|r| r.pe.is_some())
        .unwrap_or(false);
    let (buttons, list_top) = match app.wb.nav {
        0 => {
            let (b, y) = flow_buttons(
                s,
                content,
                content.y + px(296.0),
                &[
                    (cmd::WB_DETECT, "Detect Again", true, true, false),
                    (cmd::WB_CONFIG_GHIDRA, "Configure Ghidra folder...", true, false, false),
                    (cmd::WB_CONFIG_JAVA, "Configure Java...", true, false, false),
                    (cmd::WB_LAUNCH_GUI, "Launch Ghidra GUI", g.found, false, false),
                ],
            );
            (b, y)
        }
        1 => {
            let (b, y) = flow_buttons(
                s,
                content,
                content.y + px(150.0),
                &[
                    (cmd::WB_CREATE_PROJECT, "Create project (headless)", g.found, true, false),
                    (cmd::WB_OPEN_PROJECT, "Open project in Ghidra GUI", g.found, false, false),
                    (cmd::WB_CONFIG_PROJECTS, "Choose projects folder...", true, false, false),
                ],
            );
            (b, y)
        }
        2 => {
            let (b, y) = flow_buttons(
                s,
                content,
                content.y + px(4.0),
                &[
                    (cmd::WB_ADD_BINARY, "Add binary...", true, true, false),
                    (cmd::WB_RUN_HEADLESS, "Run headless analysis", has_sel && sel_pe && g.found && !app.wb.busy, false, false),
                    (cmd::WB_OPEN_GUI_BINARY, "Open in Ghidra GUI", has_sel && g.found, false, false),
                    (cmd::WB_EXPORT_REPORT, "Export report", has_sel, false, false),
                    (cmd::WB_REMOVE_BINARY, "Remove", has_sel, false, true),
                ],
            );
            (b, y)
        }
        3 => {
            let (b, y) = flow_buttons(s, content, content.y, &[(cmd::WB_CLEAR_HISTORY, "Clear history", !app.ghidra.history.is_empty(), false, true)]);
            (b, y)
        }
        4 => {
            let (b, y) = flow_buttons(s, content, content.y, &[(cmd::WB_OPEN_REPORTS, "Open reports folder", true, false, false)]);
            (b, y)
        }
        5 => {
            let (b, y) = flow_buttons(
                s,
                content,
                content.y,
                &[
                    (cmd::WB_REFRESH_SCRIPTS, "Refresh scripts", true, true, false),
                    (cmd::WB_OPEN_SCRIPTS, "Open scripts folder", true, false, false),
                    (cmd::WB_USE_SCRIPT, "Use selected as post-script", app.wb.selected_script.is_some(), false, false),
                ],
            );
            (b, y)
        }
        _ => {
            let (b, y) = flow_buttons(s, content, content.y, &[(cmd::WB_OPEN_ANALYSIS, "Open analysis folder", true, false, false)]);
            (b, y)
        }
    };
    WbLayout {
        content,
        nav,
        buttons,
        list_top,
    }
}

fn card(c: &Canvas, app: &App, r: Rect, title: &str, lines: &[String], accent: u32) {
    let t = &app.theme;
    let s = c.scale;
    c.round_rect(r.x, r.y, r.w, r.h, (7.0 * s) as i32, t.panel, Some(t.border));
    c.fill(r.x + (1.0 * s) as i32, r.y + (14.0 * s) as i32, (3.0 * s) as i32, (18.0 * s) as i32, accent);
    c.text(title, r.x + (14.0 * s) as i32, r.y + (8.0 * s) as i32, r.w - (28.0 * s) as i32, (26.0 * s) as i32, app.fonts.bold, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    let mut y = r.y + (38.0 * s) as i32;
    for line in lines {
        let wrapped = ui::wrapped_lines(c, line, app.fonts.small, r.w - (28.0 * s) as i32);
        for wl in wrapped {
            if y + (18.0 * s) as i32 > r.bottom() - (4.0 * s) as i32 {
                return;
            }
            let color = if wl.starts_with("Status:") || wl.starts_with("Compatibility:") {
                t.text_dim
            } else {
                t.text_dim
            };
            c.text(&wl, r.x + (14.0 * s) as i32, y, r.w - (28.0 * s) as i32, (18.0 * s) as i32, app.fonts.small, color, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
            y += (19.0 * s) as i32;
        }
    }
}

pub fn paint_workbench(app: &App, c: &Canvas, w: i32, h: i32) {
    let t = &app.theme;
    let s = c.scale;
    let px = |v: f32| (v * s).round() as i32;
    ui::paint_secondary_shell(
        c,
        t,
        "Developer & Reverse Engineering Workbench",
        "Ghidra companion · native PE inspection · headless analysis on demand",
        &app.fonts,
    );
    let l = wb_layout(app, w, h);
    let nav_w = px(206.0);
    c.fill(0, px(54.0), nav_w, h - px(54.0), t.panel);
    c.fill(nav_w - 1, px(54.0), 1, h - px(54.0), t.border);
    for (i, (r, label)) in l.nav.iter().enumerate() {
        let active = app.wb.nav == i;
        let hover = app.wb_hover == Some(r.y);
        if active {
            c.fill(r.x, r.y, r.w, r.h, t.accent_soft);
            c.fill(r.x, r.y + px(8.0), px(3.0), r.h - px(16.0), t.accent);
        } else if hover {
            c.fill(r.x, r.y, r.w, r.h, t.hover);
        }
        let glyphs = [
            Glyph::Workbench,
            Glyph::Save,
            Glyph::Play,
            Glyph::Function,
            Glyph::Face,
            Glyph::Function,
            Glyph::Component,
        ];
        ui::draw_glyph(c, glyphs[i], r.x + px(22.0), r.y + r.h / 2, px(15.0), if active { t.accent } else { t.text_dim });
        c.text(label, r.x + px(40.0), r.y, r.w - px(48.0), r.h, if active { app.fonts.bold } else { app.fonts.body }, if active { t.text } else { t.text_dim }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    // Footer.
    c.fill(0, h - px(30.0), w, px(30.0), t.panel);
    c.fill(0, h - px(30.0), w, 1, t.border);
    let busy = app.wb.busy;
    let msg = if busy {
        format!("Working: {} - {}", app.wb.pending_action, app.wb.message)
    } else if app.wb.message.is_empty() {
        "Ready. Unknown binaries are never executed; analysis always uses a hashed copy.".to_string()
    } else {
        app.wb.message.clone()
    };
    c.text(&msg, px(14.0), h - px(30.0), w - px(28.0), px(30.0), app.fonts.small, if busy { t.accent } else { t.text_dim }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

    // Content.
    let saved = c.save_dc();
    c.clip(nav_w, px(54.0), w - nav_w, h - px(84.0));
    let content = l.content;
    let g = &app.ghidra_install;
    match app.wb.nav {
        0 => {
            c.text("Ghidra Manager", content.x, content.y, content.w, px(24.0), app.fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            let g_lines = vec![
                format!("Installation: {}", if g.found { "found" } else { "not found" }),
                format!("Version: {}", g.version.clone().unwrap_or_else(|| "unknown".into())),
                format!("Folder: {}", g.root.clone().unwrap_or_else(|| "not configured".into())),
                format!("Detected via: {}", g.source),
                format!("Headless analyzer: {}", if g.headless.is_some() { "available" } else { "missing" }),
                format!("Compatibility: {}", if g.compatible == Some(true) { "compatible Java detected" } else if g.compatible == Some(false) { "Java version mismatch" } else { "not verified" }),
                format!("Status: {}", g.message),
            ];
            card(c, app, Rect::new(content.x, content.y + px(30.0), content.w, px(138.0)), "Ghidra installation", &g_lines, if g.found { t.ok } else { t.text_faint });
            let j = &g.java;
            let j_lines = vec![
                format!("Status: {}", if j.found { "Java runtime found" } else { "no Java runtime detected" }),
                format!("Version: {}", j.version.clone().unwrap_or_else(|| "unknown".into())),
                format!("Executable: {}", j.path.clone().unwrap_or_else(|| "not found".into())),
                format!("Detected via: {}", j.source),
            ];
            card(c, app, Rect::new(content.x, content.y + px(176.0), content.w, px(108.0)), "Java runtime", &j_lines, if j.found { t.ok } else { t.warning });
            for b in &l.buttons {
                let danger = b.id == cmd::WB_REMOVE_BINARY;
                draw_button(c, app, b.rect, &b.label, b.enabled, b.id == cmd::WB_DETECT, danger);
            }
            let note = "Two supported modes: use an existing Ghidra installation (configure its folder) or place an authorised Ghidra distribution in tools/ghidra next to the app. SketchCraft never downloads or silently installs Ghidra or Java. Ghidra is launched on demand only.";
            let lines = ui::wrapped_lines(c, note, app.fonts.small, content.w);
            let mut y = l.list_top + px(4.0);
            for line in lines {
                c.text(&line, content.x, y, content.w, px(18.0), app.fonts.small, t.text_faint, DT_LEFT | DT_SINGLELINE);
                y += px(19.0);
            }
        }
        1 => {
            c.text("Project Manager", content.x, content.y, content.w, px(24.0), app.fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            let proj_dir = if app.ghidra.project_dir.is_empty() {
                app.appdata.join("ghidra_projects").display().to_string()
            } else {
                app.ghidra.project_dir.clone()
            };
            let gpr = std::path::Path::new(&proj_dir).join("SketchCraftProject.gpr");
            let lines = vec![
                format!("Project name: SketchCraftProject"),
                format!("Projects folder: {}", proj_dir),
                format!("Project file: {} ({})", gpr.display(), if gpr.is_file() { "exists" } else { "not created yet" }),
                "Creating a project drives Ghidra's analyzeHeadless with a tiny marker import and -noanalysis.".to_string(),
                "Use \"Open project in Ghidra GUI\" to inspect imported binaries in Ghidra itself.".to_string(),
            ];
            card(c, app, Rect::new(content.x, content.y + px(30.0), content.w, px(106.0)), "SketchCraft Ghidra project", &lines, if gpr.is_file() { t.ok } else { t.text_faint });
            for b in &l.buttons {
                draw_button(c, app, b.rect, &b.label, b.enabled, b.id == cmd::WB_CREATE_PROJECT, false);
            }
            let mut y = l.list_top;
            if let Some(rec) = app.ghidra.records.iter().find(|r| r.ghidra_project.is_some()) {
                c.text("Binaries associated with this project:", content.x, y, content.w, px(20.0), app.fonts.bold, t.text_dim, DT_LEFT | DT_SINGLELINE);
                y += px(24.0);
                for r in &app.ghidra.records {
                    if let Some(p) = &r.ghidra_project {
                        c.text(&format!("{}  →  {}", r.name, p), content.x, y, content.w, px(20.0), app.fonts.small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                        y += px(20.0);
                    }
                }
            }
        }
        2 => {
            c.text("Binary Analysis Queue", content.x, content.y, content.w, px(24.0), app.fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            for b in &l.buttons {
                draw_button(c, app, b.rect, &b.label, b.enabled, b.id == cmd::WB_ADD_BINARY, b.id == cmd::WB_REMOVE_BINARY);
            }
            let list = Rect::new(content.x, l.list_top, content.w, px(170.0));
            c.fill(list.x, list.y, list.w, list.h, t.input);
            c.frame(list.x, list.y, list.w, list.h, t.border);
            let row_h = px(30.0);
            let saved2 = c.save_dc();
            c.clip(list.x + 1, list.y + 1, list.w - 2, list.h - 2);
            let mut y = list.y + px(6.0) - app.wb.scroll;
            if app.ghidra.records.is_empty() {
                c.text("No binaries yet. Add an EXE or DLL to inspect it: a hashed copy is made, PE headers, imports, exports and dependencies are read natively.", list.x + px(12.0), list.y + px(16.0), list.w - px(24.0), px(60.0), app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
            for rec in &app.ghidra.records {
                let r = Rect::new(list.x + px(4.0), y, list.w - px(8.0), row_h - px(2.0));
                if y + row_h > list.y && y < list.bottom() {
                    let selected = app.wb.selected_bin.as_deref() == Some(rec.id.as_str());
                    if selected {
                        c.fill(r.x, r.y, r.w, r.h, t.selection);
                        c.fill(r.x, r.y, px(2.0), r.h, t.accent);
                    }
                    ui::draw_glyph(c, Glyph::Component, r.x + px(18.0), r.y + r.h / 2, px(14.0), if selected { t.accent } else { t.text_dim });
                    c.text(&rec.name, r.x + px(34.0), r.y, r.w - px(220.0), r.h, app.fonts.body, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    let status_color = if rec.status.contains("Analyzed") {
                        t.ok
                    } else if rec.status.contains("Not a PE") || rec.error.is_some() {
                        t.warning
                    } else {
                        t.text_dim
                    };
                    c.text(&format!("{}  ·  {}  ·  {}", rec.status, format_bytes(rec.size), &rec.sha256[..8.min(rec.sha256.len())]), r.x + px(210.0), r.y, r.w - px(214.0), r.h, app.fonts.small, status_color, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
                y += row_h;
            }
            c.restore_dc(saved2);

            // Selected binary details.
            let detail_y = list.bottom() + px(12.0);
            if let Some(rec) = app.wb.selected_bin.as_ref().and_then(|id| app.ghidra.records.iter().find(|r| &r.id == id)) {
                let mut y = detail_y - app.wb.scroll / 2;
                c.text(&format!("{}  -  {}", rec.name, rec.original_path), content.x, y, content.w, px(20.0), app.fonts.bold, t.text, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                y += px(22.0);
                c.text(&format!("SHA-256 {}", rec.sha256), content.x, y, content.w, px(18.0), app.fonts.mono_small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                y += px(20.0);
                if let Some(pe) = &rec.pe {
                    for line in [
                        format!("{}  ·  {}  ·  Entry 0x{:X}  ·  Image base 0x{:X}", pe.machine, pe.subsystem, pe.entry_point, pe.image_base),
                        format!("{} sections  ·  {} imported DLLs  ·  {} named exports  ·  resources: {}", pe.sections.len(), pe.imports.len(), pe.exports.len(), if pe.has_resources { "yes" } else { "no" }),
                        format!("Analysis copy: {}", rec.copy_path),
                    ] {
                        c.text(&line, content.x, y, content.w, px(18.0), app.fonts.small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                        y += px(19.0);
                    }
                } else if let Some(err) = &rec.error {
                    c.text(err, content.x, y, content.w, px(18.0), app.fonts.small, t.warning, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                    y += px(20.0);
                }
                for note in &rec.notes {
                    let wrapped = ui::wrapped_lines(c, note, app.fonts.small, content.w);
                    for wl in wrapped {
                        if y > content.bottom() {
                            break;
                        }
                        c.text(&wl, content.x, y, content.w, px(18.0), app.fonts.small, t.text_faint, DT_LEFT | DT_SINGLELINE);
                        y += px(18.0);
                    }
                }
            }
            if app.wb.busy || !app.wb.log.is_empty() {
                let log_rect = Rect::new(content.x, content.bottom() - px(74.0), content.w, px(74.0));
                c.fill(log_rect.x, log_rect.y, log_rect.w, log_rect.h, t.input);
                c.frame(log_rect.x, log_rect.y, log_rect.w, log_rect.h, t.border);
                let tail: Vec<&str> = app.wb.log.lines().rev().take(3).collect();
                let mut y = log_rect.y + px(6.0);
                for line in tail.into_iter().rev() {
                    let clipped: String = line.chars().take(150).collect();
                    c.text(&clipped, log_rect.x + px(8.0), y, log_rect.w - px(16.0), px(18.0), app.fonts.mono_small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                    y += px(19.0);
                }
            }
        }
        3 => {
            c.text("Analysis History", content.x, content.y, content.w, px(24.0), app.fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            for b in &l.buttons {
                draw_button(c, app, b.rect, &b.label, b.enabled, false, b.id == cmd::WB_CLEAR_HISTORY);
            }
            let mut y = l.list_top - app.wb.scroll;
            if app.ghidra.history.is_empty() {
                c.text("No history yet. Detected installations, GUI launches, project creation, headless analyses and report exports are recorded here.", content.x, y, content.w, px(50.0), app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
            for h_ent in app.ghidra.history.iter().rev() {
                if y > content.bottom() {
                    break;
                }
                if y + px(44.0) > content.y {
                    c.fill(content.x, y + 1, content.w, 1, t.border_soft);
                    c.text(&format!("{}  ·  {}", h_ent.time, h_ent.action), content.x, y + px(4.0), content.w - px(90.0), px(18.0), app.fonts.small, if h_ent.success { t.ok } else { t.warning }, DT_LEFT | DT_SINGLELINE);
                    c.text(if h_ent.success { "ok" } else { "failed" }, content.x + content.w - px(80.0), y + px(4.0), px(80.0), px(18.0), app.fonts.tiny, t.text_faint, DT_RIGHT | DT_SINGLELINE);
                    c.text(&format!("{}: {}", h_ent.binary, h_ent.detail), content.x, y + px(21.0), content.w, px(18.0), app.fonts.small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
                y += px(44.0);
            }
        }
        4 => {
            c.text("Exported Reports", content.x, content.y, content.w, px(24.0), app.fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            for b in &l.buttons {
                draw_button(c, app, b.rect, &b.label, b.enabled, false, false);
            }
            let mut y = l.list_top - app.wb.scroll;
            if app.ghidra.exported_reports.is_empty() {
                c.text("No reports exported yet. Select a binary in the Analysis Queue and choose \"Export report\" to write a Markdown + JSON report to the reports folder.", content.x, y, content.w, px(50.0), app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
            for path in app.ghidra.exported_reports.iter().rev() {
                c.text(path, content.x, y, content.w, px(22.0), app.fonts.mono_small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                y += px(24.0);
            }
        }
        5 => {
            c.text("Script Manager", content.x, content.y, content.w, px(24.0), app.fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            for b in &l.buttons {
                draw_button(c, app, b.rect, &b.label, b.enabled, b.id == cmd::WB_REFRESH_SCRIPTS, false);
            }
            c.text("Ghidra analysis scripts (.java, .py, .js). Select one to pass as -postScript to the next headless run.", content.x, l.list_top - px(4.0), content.w, px(34.0), app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            let mut y = l.list_top + px(28.0) - app.wb.scroll;
            if app.wb.scripts.is_empty() {
                c.text("No scripts found. Put your scripts in the user scripts folder or point the workbench at a Ghidra installation.", content.x, y, content.w, px(40.0), app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
            let row_h = px(28.0);
            for (i, (name, origin)) in app.wb.scripts.iter().enumerate() {
                if y > content.bottom() {
                    break;
                }
                if y + row_h > content.y {
                    let selected = app.wb.selected_script == Some(i);
                    if selected {
                        c.fill(content.x, y, content.w, row_h, t.selection);
                        c.fill(content.x, y, px(2.0), row_h, t.accent);
                    }
                    ui::draw_glyph(c, Glyph::Function, content.x + px(16.0), y + row_h / 2, px(13.0), if selected { t.accent } else { t.text_dim });
                    c.text(name, content.x + px(32.0), y, px(240.0), row_h, app.fonts.body, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    c.text(origin, content.x + px(280.0), y, content.w - px(286.0), row_h, app.fonts.small, t.text_faint, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
                y += row_h;
            }
        }
        _ => {
            c.text("Binary Dependency Inspector", content.x, content.y, content.w, px(24.0), app.fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            for b in &l.buttons {
                draw_button(c, app, b.rect, &b.label, b.enabled, false, false);
            }
            if let Some(rec) = app.wb.selected_bin.as_ref().and_then(|id| app.ghidra.records.iter().find(|r| &r.id == id)) {
                let mut y = l.list_top - app.wb.scroll;
                c.text(&format!("{}  ·  {}  ·  {}", rec.name, rec.status, format_bytes(rec.size)), content.x, y, content.w, px(20.0), app.fonts.bold, t.text, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                y += px(24.0);
                if let Some(pe) = &rec.pe {
                    c.text(&format!("Headers: {} · {} · entry point 0x{:X} · image base 0x{:X}", pe.machine, pe.subsystem, pe.entry_point, pe.image_base), content.x, y, content.w, px(18.0), app.fonts.small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                    y += px(21.0);
                    c.text("Sections", content.x, y, content.w, px(18.0), app.fonts.bold, t.text_dim, DT_LEFT | DT_SINGLELINE);
                    y += px(20.0);
                    for sct in &pe.sections {
                        c.text(&format!("{:<10} RVA 0x{:08X}  virt {:<8} raw {:<8} {}", sct.name, sct.virtual_address, sct.virtual_size, sct.raw_size, sct.flags()), content.x, y, content.w, px(18.0), app.fonts.mono_small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                        y += px(18.0);
                    }
                    y += px(6.0);
                    c.text(&format!("Dependencies ({})", rec.dependencies.len()), content.x, y, content.w, px(18.0), app.fonts.bold, t.text_dim, DT_LEFT | DT_SINGLELINE);
                    y += px(20.0);
                    for dep in &rec.dependencies {
                        if y > content.bottom() {
                            break;
                        }
                        let color = if dep.found { t.ok } else { t.warning };
                        c.text(&format!("{}  {}{}", if dep.found { "found" } else { "missing" }, dep.dll, if dep.delay { "  (delay-loaded)" } else { "" }), content.x, y, content.w, px(18.0), app.fonts.mono_small, color, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                        y += px(18.0);
                        c.text(&dep.location, content.x + px(16.0), y, content.w - px(16.0), px(16.0), app.fonts.tiny, t.text_faint, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                        y += px(17.0);
                    }
                    if !pe.exports.is_empty() {
                        y += px(6.0);
                        c.text(&format!("Exports ({})", pe.exports.len()), content.x, y, content.w, px(18.0), app.fonts.bold, t.text_dim, DT_LEFT | DT_SINGLELINE);
                        y += px(20.0);
                        for e in pe.exports.iter().take(60) {
                            if y > content.bottom() {
                                break;
                            }
                            c.text(&format!("{:<36} ordinal {:<6} RVA 0x{:X}", e.name, e.ordinal, e.rva), content.x, y, content.w, px(18.0), app.fonts.mono_small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                            y += px(18.0);
                        }
                    }
                } else {
                    c.text("This file is not a PE image, so there are no headers, imports or exports to inspect.", content.x, y, content.w, px(40.0), app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
                }
            } else {
                c.text("Select a binary in the Analysis Queue to inspect its PE headers, sections, imports, exports and resolved DLL dependencies.", content.x, l.list_top, content.w, px(40.0), app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
        }
    }
    c.restore_dc(saved);
}

// ---------------------------------------------------------------------------
// Ruby console
// ---------------------------------------------------------------------------

pub struct RubyLayout {
    pub buttons: Vec<Button>,
    pub output: Rect,
    pub input_label: (i32, i32),
    pub run: Rect,
}

pub fn ruby_layout(app: &App, w: i32, h: i32) -> RubyLayout {
    let s = app.dpi_scale;
    let px = |v: f32| (v * s).round() as i32;
    let content_x = px(16.0);
    let (buttons, _) = flow_buttons(
        s,
        Rect::new(content_x, px(56.0), w - px(32.0), px(30.0)),
        px(58.0),
        &[
            (cmd::RUBY_RUN, "Run", true, true, false),
            (cmd::RUBY_CLEAR, "Clear", true, false, false),
            (cmd::RUBY_OPEN_SCRIPT, "Open script...", true, false, false),
            (cmd::RUBY_EDITOR, "Script Editor", true, false, false),
            (cmd::RUBY_INSTALL_RBZ, "Install RBZ...", true, false, false),
            (cmd::RUBY_COMPAT, "Compatibility report", true, false, false),
            (cmd::RUBY_FILE_PERM, if app.ruby_file_write { "File write: allowed" } else { "File write: blocked" }, true, app.ruby_file_write, false),
        ],
    );
    let top = px(58.0) + px(30.0) + px(12.0);
    let bottom = h - px(56.0);
    RubyLayout {
        buttons,
        output: Rect::new(content_x, top, w - px(32.0), (bottom - top).max(40)),
        input_label: (content_x, h - px(46.0)),
        run: Rect::new(w - px(96.0), h - px(48.0), px(80.0), px(30.0)),
    }
}

pub fn paint_ruby_console(app: &App, c: &Canvas, w: i32, h: i32) {
    let t = &app.theme;
    let s = c.scale;
    let px = |v: f32| (v * s).round() as i32;
    ui::paint_secondary_shell(
        c,
        t,
        "Ruby Console",
        "Embedded Ruby-subset interpreter · SketchUp-style API compatibility layer (not full Ruby)",
        &app.fonts,
    );
    let l = ruby_layout(app, w, h);
    for b in &l.buttons {
        let primary = b.id == cmd::RUBY_RUN;
        draw_button(c, app, b.rect, &b.label, b.enabled, primary, false);
    }
    // Output.
    c.fill(l.output.x, l.output.y, l.output.w, l.output.h, t.input);
    c.frame(l.output.x, l.output.y, l.output.w, l.output.h, t.border);
    let saved = c.save_dc();
    c.clip(l.output.x + px(8.0), l.output.y + px(8.0), l.output.w - px(16.0), l.output.h - px(16.0));
    let line_h = px(18.0);
    let mut wrapped: Vec<(String, u32)> = Vec::new();
    for raw in &app.ruby_output {
        let color = if raw.starts_with("Error") || raw.starts_with("RubyError") {
            t.danger
        } else if raw.starts_with("»") || raw.starts_with("=>") {
            t.text_faint
        } else if raw.starts_with("SketchCraft") {
            t.text_dim
        } else {
            t.text
        };
        for wl in ui::wrapped_lines(c, raw, app.fonts.mono, l.output.w - px(32.0)) {
            wrapped.push((wl, color));
        }
    }
    let max_lines = ((l.output.h - px(16.0)) / line_h).max(1) as usize;
    let skip = (wrapped.len().saturating_sub(max_lines.saturating_add(app.ruby_scroll as usize)));
    let visible: Vec<&(String, u32)> = wrapped.iter().skip(skip).take(max_lines).collect();
    let mut y = l.output.y + px(8.0);
    for (line, color) in visible {
        c.text(line, l.output.x + px(10.0), y, l.output.w - px(20.0), line_h, app.fonts.mono, *color, DT_LEFT | DT_SINGLELINE);
        y += line_h;
    }
    c.restore_dc(saved);
    // Input field, label and Run button.
    let field_x = l.input_label.0 + px(56.0);
    let field_w = (l.run.x - px(8.0) - field_x).max(40);
    c.fill(field_x, h - px(48.0), field_w, px(30.0), t.input);
    c.frame(field_x, h - px(48.0), field_w, px(30.0), t.border);
    c.text("ruby >", l.input_label.0, h - px(48.0), px(60.0), px(30.0), app.fonts.mono_bold, t.accent, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    draw_button(c, app, l.run, "Run", true, true, false);
}

// ---------------------------------------------------------------------------
// Script editor
// ---------------------------------------------------------------------------

pub fn editor_layout(app: &App, w: i32, h: i32) -> (Vec<Button>, Rect) {
    let s = app.dpi_scale;
    let px = |v: f32| (v * s).round() as i32;
    let (buttons, y) = flow_buttons(
        s,
        Rect::new(px(16.0), px(58.0), w - px(32.0), px(30.0)),
        px(58.0),
        &[
            (cmd::EDITOR_RUN, "Run script", true, true, false),
            (cmd::EDITOR_OPEN, "Open...", true, false, false),
            (cmd::EDITOR_SAVE, "Save as...", true, false, false),
            (cmd::EDITOR_SAMPLE, "Insert sample", true, false, false),
            (cmd::EDITOR_CLOSE, "Close", true, false, false),
        ],
    );
    let edit = Rect::new(px(16.0), y + px(4.0), w - px(32.0), (h - y - px(24.0)).max(80));
    (buttons, edit)
}

pub fn paint_script_editor(app: &App, c: &Canvas, w: i32, h: i32) {
    let t = &app.theme;
    let px = |v: f32| (v * c.scale).round() as i32;
    let subtitle = app
        .editor_path
        .clone()
        .unwrap_or_else(|| "Unsaved script · runs in the sandboxed Ruby subset".into());
    ui::paint_secondary_shell(c, t, "Script Editor", &subtitle, &app.fonts);
    let (buttons, edit) = editor_layout(app, w, h);
    for b in &buttons {
        draw_button(c, app, b.rect, &b.label, b.enabled, b.id == cmd::EDITOR_RUN, false);
    }
    c.fill(edit.x - 1, edit.y - 1, edit.w + 2, edit.h + 2, t.border);
    c.text(
        "Click \"Run script\" (or press Ctrl+Enter) to execute. Output and errors go to the Ruby console. The editor supports the documented Ruby subset only.",
        px(16.0),
        h - px(20.0),
        w - px(32.0),
        px(18.0),
        app.fonts.tiny,
        t.text_faint,
        DT_LEFT | DT_SINGLELINE,
    );
}

// ---------------------------------------------------------------------------
// Extension manager
// ---------------------------------------------------------------------------

pub struct ExtLayout {
    pub list: Rect,
    pub detail: Rect,
    pub buttons: Vec<Button>,
    pub rows: Vec<(String, Rect)>,
}

pub fn ext_layout(app: &App, w: i32, h: i32) -> ExtLayout {
    let s = app.dpi_scale;
    let px = |v: f32| (v * s).round() as i32;
    let content_x = px(16.0);
    let content_w = w - px(32.0);
    let list_w = (content_w as f32 * 0.40) as i32;
    let top = px(108.0);
    let list = Rect::new(content_x, top, list_w, (h - top - px(60.0)).max(80));
    let detail = Rect::new(content_x + list_w + px(14.0), top, content_w - list_w - px(14.0), (h - top - px(60.0)).max(80));
    let (buttons, _) = flow_buttons(
        s,
        Rect::new(content_x, px(62.0), w - px(32.0), px(30.0)),
        px(62.0),
        &[
            (cmd::EXT_INSTALL_RBZ, "Install RBZ...", true, true, false),
            (cmd::EXT_INSTALL_RB, "Install .rb...", true, false, false),
            (cmd::EXT_REGISTER_DLL, "Register DLL (inspect only)", true, false, false),
            (cmd::EXT_REFRESH, "Refresh", true, false, false),
            (cmd::EXT_COMPAT, "Compatibility", true, false, false),
            (cmd::EXT_OPEN_FOLDER, "Open folder", true, false, false),
        ],
    );
    let row_h = px(44.0);
    let rows: Vec<(String, Rect)> = app
        .extensions
        .extensions
        .iter()
        .enumerate()
        .map(|(i, e)| {
            (
                e.id.clone(),
                Rect::new(list.x + px(4.0), list.y + px(4.0) + i as i32 * row_h, list.w - px(8.0), row_h - px(4.0)),
            )
        })
        .collect();
    ExtLayout {
        list,
        detail,
        buttons,
        rows,
    }
}

pub fn paint_extensions(app: &App, c: &Canvas, w: i32, h: i32) {
    let t = &app.theme;
    let s = c.scale;
    let px = |v: f32| (v * s).round() as i32;
    ui::paint_secondary_shell(
        c,
        t,
        "Extension Manager",
        "Ruby scripts and RBZ packages · permissions are shown before anything runs · native DLLs are inspected, never loaded",
        &app.fonts,
    );
    let l = ext_layout(app, w, h);
    for b in &l.buttons {
        draw_button(c, app, b.rect, &b.label, b.enabled, b.id == cmd::EXT_INSTALL_RBZ, false);
    }
    // Extension list.
    c.fill(l.list.x, l.list.y, l.list.w, l.list.h, t.input);
    c.frame(l.list.x, l.list.y, l.list.w, l.list.h, t.border);
    let saved = c.save_dc();
    c.clip(l.list.x + 1, l.list.y + 1, l.list.w - 2, l.list.h - 2);
    if app.extensions.extensions.is_empty() {
        let hint = "No extensions installed. Install an RBZ package or a single .rb script, or drop scripts into the extensions folder and press Refresh.";
        let lines = ui::wrapped_lines(c, hint, app.fonts.small, l.list.w - px(28.0));
        let mut y = l.list.y + px(16.0);
        for line in lines {
            c.text(&line, l.list.x + px(14.0), y, l.list.w - px(28.0), px(18.0), app.fonts.small, t.text_faint, DT_LEFT | DT_SINGLELINE);
            y += px(19.0);
        }
    }
    for (id, r) in &l.rows {
        let Some(ext) = app.extensions.extensions.iter().find(|e| &e.id == id) else { continue };
        let selected = app.ext_selected.as_deref() == Some(id.as_str());
        if selected {
            c.fill(r.x, r.y, r.w, r.h, t.selection);
            c.fill(r.x, r.y, px(2.0), r.h, t.accent);
        }
        let kind_glyph = match ext.source.as_str() {
            "native-dll" => Glyph::Component,
            "rbz" => Glyph::Group,
            _ => Glyph::Ruby,
        };
        ui::draw_glyph(c, kind_glyph, r.x + px(20.0), r.y + r.h / 2, px(16.0), if selected { t.accent } else { t.text_dim });
        c.text(&ext.name, r.x + px(40.0), r.y + px(4.0), r.w - px(92.0), px(20.0), app.fonts.bold, t.text, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
        c.text(&format!("{} · {}", ext.version, ext.source.to_uppercase()), r.x + px(40.0), r.y + px(22.0), r.w - px(92.0), px(16.0), app.fonts.small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
        let status = if !ext.enabled { "off" } else if ext.trusted { "on" } else { "on*" };
        let sc = if ext.enabled { t.ok } else { t.text_faint };
        c.text(status, r.x + r.w - px(46.0), r.y, px(40.0), r.h, app.fonts.tiny, sc, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
    }
    c.restore_dc(saved);

    // Detail pane.
    let d = l.detail;
    let selected = app
        .ext_selected
        .as_ref()
        .and_then(|id| app.extensions.extensions.iter().find(|e| &e.id == id))
        .or_else(|| app.extensions.extensions.first());
    if let Some(ext) = selected {
        c.fill(d.x, d.y, d.w, d.h, t.panel);
        c.frame(d.x, d.y, d.w, d.h, t.border);
        let mut y = d.y + px(14.0);
        c.text(&ext.name, d.x + px(16.0), y, d.w - px(32.0), px(26.0), app.fonts.title, t.text, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
        y += px(30.0);
        let mut row = |label: &str, value: &str, color: u32| {
            if y > d.bottom() - px(30.0) {
                return;
            }
            c.text(label, d.x + px(16.0), y, px(96.0), px(20.0), app.fonts.small, t.text_faint, DT_LEFT | DT_SINGLELINE);
            c.text(value, d.x + px(116.0), y, d.w - px(132.0), px(20.0), app.fonts.small, color, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
            y += px(22.0);
        };
        row("Version", &ext.version, t.text_dim);
        row("Author", &ext.author, t.text_dim);
        row("Type", &format!("{} ({})", ext.kind, ext.source), t.text_dim);
        row("Status", if ext.enabled { if ext.trusted { "enabled, authorised by you" } else { "enabled" } } else { "disabled (not authorised)" }, if ext.enabled { t.ok } else { t.warning });
        row("Fingerprint", &ext.signature, t.text_dim);
        row("SHA-256", &ext.sha256, t.text_dim);
        row("Installed", &ext.installed_at, t.text_dim);
        row("Location", &ext.path, t.text_dim);
        row("Main script", ext.main_file.as_deref().unwrap_or("none"), t.text_dim);
        row("Permissions", &if ext.permissions.is_empty() { "none".into() } else { ext.permissions.join(", ") }, if ext.permissions.iter().any(|p| p == "native_code") { t.warning } else { t.text_dim });
        y += px(4.0);
        for line in ui::wrapped_lines(c, &ext.description, app.fonts.small, d.w - px(32.0)) {
            if y > d.bottom() - px(120.0) {
                break;
            }
            c.text(&line, d.x + px(16.0), y, d.w - px(32.0), px(18.0), app.fonts.small, t.text_dim, DT_LEFT | DT_SINGLELINE);
            y += px(19.0);
        }
        y += px(8.0);
        c.text(&format!("Files ({}):", ext.files.len()), d.x + px(16.0), y, d.w - px(32.0), px(18.0), app.fonts.bold, t.text_dim, DT_LEFT | DT_SINGLELINE);
        y += px(20.0);
        let mut shown = 0;
        for f in &ext.files {
            if y > d.bottom() - px(100.0) || shown >= 8 {
                break;
            }
            c.text(f, d.x + px(24.0), y, d.w - px(40.0), px(17.0), app.fonts.mono_small, t.text_dim, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
            y += px(18.0);
            shown += 1;
        }
        // Action buttons at the bottom of the detail pane.
        let by = d.bottom() - px(44.0);
        let danger_native = ext.source == "native-dll";
        let bw = (d.w - px(32.0)) / 3;
        let run_rect = Rect::new(d.x + px(16.0), by, bw, px(30.0));
        let toggle_rect = Rect::new(d.x + px(16.0) + bw + px(8.0), by, bw, px(30.0));
        let remove_rect = Rect::new(d.x + px(16.0) + (bw + px(8.0)) * 2, by, bw - px(8.0), px(30.0));
        draw_button(c, app, run_rect, if danger_native { "Inspect only" } else if ext.enabled { "Run script" } else { "Authorise & run" }, !danger_native && ext.main_file.is_some(), true, false);
        draw_button(c, app, toggle_rect, if ext.enabled { "Disable" } else { "Authorise" }, !danger_native, false, false);
        draw_button(c, app, remove_rect, "Remove", true, false, true);
        // Store hit rects in deterministic order for the click handler.
    } else {
        c.fill(d.x, d.y, d.w, d.h, t.panel);
        c.frame(d.x, d.y, d.w, d.h, t.border);
        let lines = ui::wrapped_lines(
            c,
            "Select an extension to see its fingerprint, permissions and entry script. RBZ packages and .rb scripts are installed disabled; nothing executes until you authorise it.",
            app.fonts.small,
            d.w - px(32.0),
        );
        let mut y = d.y + px(18.0);
        for line in lines {
            c.text(&line, d.x + px(16.0), y, d.w - px(32.0), px(18.0), app.fonts.small, t.text_faint, DT_LEFT | DT_SINGLELINE);
            y += px(19.0);
        }
    }
    // Footer note.
    c.text(
        "Native SketchCraft plugins and WASM extensions are not loaded by this build. Ghidra scripts live in the Developer Workbench, not here.",
        px(16.0),
        h - px(50.0),
        w - px(32.0),
        px(36.0),
        app.fonts.tiny,
        t.text_faint,
        DT_LEFT | DT_WORDBREAK,
    );
}

/// Action rects for the selected extension's bottom buttons, in the order
/// Run, Toggle, Remove.
pub fn ext_action_rects(app: &App, w: i32, h: i32) -> Option<(String, [Rect; 3])> {
    let l = ext_layout(app, w, h);
    let d = l.detail;
    let px = |v: f32| (v * app.dpi_scale).round() as i32;
    let id = app
        .ext_selected
        .clone()
        .or_else(|| app.extensions.extensions.first().map(|e| e.id.clone()))?;
    let by = d.bottom() - px(44.0);
    let bw = (d.w - px(32.0)) / 3;
    let rects = [
        Rect::new(d.x + px(16.0), by, bw, px(30.0)),
        Rect::new(d.x + px(16.0) + bw + px(8.0), by, bw, px(30.0)),
        Rect::new(d.x + px(16.0) + (bw + px(8.0)) * 2, by, bw - px(8.0), px(30.0)),
    ];
    Some((id, rects))
}

// ---------------------------------------------------------------------------
// Compatibility report
// ---------------------------------------------------------------------------

pub fn compatibility_lines(app: &App) -> Vec<(String, u8)> {
    // kind: 0 heading, 1 body, 2 good, 3 warn, 4 faint, 5 section
    let mut out: Vec<(String, u8)> = Vec::new();
    out.push(("SketchCraft 3D · Compatibility & Verification Report".into(), 0));
    out.push((format!("Generated {}", now_string()), 4));
    out.push((String::new(), 1));
    out.push(("SUBSYSTEMS".into(), 5));
    let gpu = app.renderer.as_ref().map(|r| r.gpu_info());
    out.push((
        match gpu {
            Some(g) => format!("Win32 UI: active (native Win32 API, GDI drawing, common dialogs, DPI aware)"),
            None => "Win32 UI: active (native Win32 API, GDI drawing, common dialogs, DPI aware)".into(),
        },
        2,
    ));
    match gpu {
        Some(g) => {
            out.push((format!("GPU viewport: active - {} via {} ({})", g.adapter_name, g.backend, g.color_format), 2));
        }
        None => out.push((format!("GPU viewport: unavailable in this run ({})", app.gpu_error.clone().unwrap_or_default()), 3)),
    }
    out.push(("Mesh geometry kernel: active (topology, validation, primitives, extrude, inset, repair, ray casting, connected components)".into(), 2));
    out.push(("Interchange verified by tests: .sc3d project JSON (read/write), Wavefront OBJ (read/write), ASCII STL (write)".into(), 2));
    out.push((format!("OpenCascade B-Rep: {} - {}", if app.brep_status.active { "linked" } else { "not active" }, app.brep_status.message), if app.brep_status.active { 2 } else { 3 }));
    out.push((format!("SketchUp C SDK: {} - {}", if app.skp_status.found && app.skp_status.linked { "linked" } else { "not active" }, app.skp_status.message), if app.skp_status.found && app.skp_status.linked { 2 } else { 3 }));
    out.push(("SKP round-trip testing: not performed (official SDK not installed in this environment)".into(), 3));
    let gs = &app.ghidra_install;
    out.push((format!("Ghidra: {} - {}", if gs.found { "detected" } else { "not detected" }, gs.message), if gs.found && gs.compatible == Some(true) { 2 } else { 3 }));
    out.push((format!("Java runtime: {} - {}", if gs.java.found { "found" } else { "not found" }, if gs.java.found { gs.java.version.clone().unwrap_or_default() } else { "not found".into() }), if gs.java.found { 2 } else { 3 }));
    out.push(("Ghidra headless analysis verified against a real Ghidra install: no (only the PE inspection, analysis-copy and launch plumbing are tested here)".into(), 3));
    out.push(("Extension ecosystem: Ruby .rb and .rbz packages (ZIP reader + safe extraction + fingerprints + permission gate). Native DLLs are inventoried only; WASM and native plugins are not loaded.".into(), 2));
    out.push((String::new(), 1));
    out.push(("SCRIPTING RUNTIME".into(), 5));
    out.push(("Ruby runtime: embedded subset (not full Ruby; no gems, classes, require or background threads)".into(), 3));
    let rep = ca_ruby_api::compatibility_report();
    out.push((rep.runtime.clone(), 1));
    out.push((rep.note.clone(), 4));
    for e in &rep.language {
        let kind = match e.status.as_str() {
            "implemented" => 2,
            "partial" => 3,
            _ => 4,
        };
        out.push((format!("[{}] {}", e.status, e.name) + if e.note.is_empty() { "" } else { " - " }, kind));
        if !e.note.is_empty() {
            out.push((format!("        {}", e.note), 4));
        }
    }
    out.push(("SketchUp-style API".into(), 5));
    for e in &rep.api {
        let kind = match e.status.as_str() {
            "implemented" => 2,
            "partial" => 3,
            _ => 4,
        };
        out.push((format!("[{}] {}", e.status, e.name) + if e.note.is_empty() { "" } else { " - " }, kind));
        if !e.note.is_empty() {
            out.push((format!("        {}", e.note), 4));
        }
    }
    out.push((String::new(), 1));
    out.push(("HONEST LIMITS".into(), 5));
    for line in [
        "This is an early Phase 1-4 build: native shell, GPU viewport, mesh modeling, document persistence and OBJ/STL interchange work; the full 10-phase directive is not complete.",
        "Not implemented: robust B-Rep booleans/fillets (OpenCascade bridge), official SKP read/write, full Ruby runtime (gems, classes, require), Ghidra-verified analysis on this machine, native/WASM plugins, crash isolation for extensions, installer/uninstaller signing.",
        "Modeling operations such as boolean union/difference and surface intersection are absent rather than faked.",
        "The build in this environment uses the Rust GNU toolchain because MSVC Build Tools are not installed; the workspace targets x86_64-pc-windows-msvc when built on a machine with Visual Studio Build Tools.",
    ] {
        for wl in wrap_plain(line, 118) {
            out.push((wl, 1));
        }
        out.push((String::new(), 1));
    }
    out
}

fn wrap_plain(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if cur.len() + word.len() + 1 > width && !cur.is_empty() {
            lines.push(cur);
            cur = word.to_string();
        } else {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

pub fn paint_report(app: &App, c: &Canvas, w: i32, h: i32) {
    let t = &app.theme;
    let s = c.scale;
    let px = |v: f32| (v * s).round() as i32;
    ui::paint_secondary_shell(
        c,
        t,
        "Compatibility & Verification Report",
        "What is implemented, what is partial, what is missing · scroll with the mouse wheel · Esc closes",
        &app.fonts,
    );
    let area = Rect::new(px(18.0), px(62.0), w - px(36.0), h - px(80.0));
    c.fill(area.x, area.y, area.w, area.h, t.input);
    c.frame(area.x, area.y, area.w, area.h, t.border);
    let saved = c.save_dc();
    c.clip(area.x + 1, area.y + 1, area.w - 2, area.h - 2);
    let line_h = px(19.0);
    let mut visual: Vec<(String, u8)> = Vec::new();
    let content_x = area.x + px(14.0);
    let content_w = area.w - px(28.0);
    for (text, kind) in compatibility_lines(app) {
        let font = if text.is_empty() { app.fonts.body } else if text.starts_with("        ") { app.fonts.mono_small } else if *(&kind) == 5 || kind == 0 { app.fonts.bold } else if text.starts_with("SHA-") || text.contains("SHA-256") { app.fonts.mono_small } else { app.fonts.small };
        let max_w = content_w - if text.starts_with("        ") { px(60.0) } else { 0 };
        for wl in ui::wrapped_lines(c, &text, font, max_w) {
            visual.push((wl, kind));
        }
    }
    let max_lines = ((area.h - px(20.0)) / line_h).max(1) as usize;
    let max_scroll = visual.len().saturating_sub(max_lines) as i32;
    let scroll = app.compat_scroll.clamp(0, max_scroll) as usize;
    let mut y = area.y + px(10.0);
    for (line, kind) in visual.iter().skip(scroll).take(max_lines) {
        let color = match kind {
            0 => t.accent,
            2 => t.ok,
            3 => t.warning,
            4 => t.text_faint,
            5 => t.accent,
            _ => t.text,
        };
        let font = if *kind == 0 || *kind == 5 { app.fonts.bold } else if line.starts_with("        ") { app.fonts.mono_small } else if *kind == 2 || *kind == 3 || *kind == 4 { app.fonts.small } else { app.fonts.body };
        let x = content_x + if line.starts_with("        ") { px(20.0) } else { 0 };
        c.text(line, x, y, content_w, line_h, font, color, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
        y += line_h;
    }
    c.restore_dc(saved);
    // Thumb indicator.
    if max_scroll > 0 {
        let frac = max_lines as f32 / visual.len() as f32;
        let bar_h = ((area.h as f32) * frac).max(24.0) as i32;
        let bar_y = area.y + ((area.h - bar_h) as f32 * (scroll as f32 / max_scroll as f32)) as i32;
        c.fill(area.right() - px(5.0), bar_y, px(4.0), bar_h, t.border);
    }
}

/// Utility used by the main window to decide which tab was clicked.
pub fn main_tab_hit(app: &App, l: &ui::Layout, x: i32, y: i32) -> Option<TabHit> {
    if !l.tabs.contains(x, y) {
        return None;
    }
    let s = l.s;
    let tab_w = ((l.tabs.w as f32 / app.docs.len().max(1) as f32).min(210.0 * s)).max(120.0 * s) as i32;
    let start = (10.0 * s) as i32;
    let plus_x = start + tab_w * app.docs.len() as i32 + (6.0 * s) as i32;
    let plus = Rect::new(plus_x, l.tabs.y + (4.0 * s) as i32, (22.0 * s) as i32, (22.0 * s) as i32);
    if plus.contains(x, y) {
        return Some(TabHit::New);
    }
    for i in 0..app.docs.len() {
        let r = Rect::new(start + i as i32 * tab_w, l.tabs.y, tab_w, l.tabs.h);
        if r.contains(x, y) {
            let close = Rect::new(r.right() - (28.0 * s) as i32, r.y + (4.0 * s) as i32, (24.0 * s) as i32, (22.0 * s) as i32);
            if close.contains(x, y) {
                return Some(TabHit::Close(i));
            }
            return Some(TabHit::Select(i));
        }
    }
    None
}

/// Small helper for secondary window themes (keeps panels independent of
/// window creation).
pub fn theme_of(app: &App) -> Theme {
    app.theme.clone()
}

pub fn simple_button_row(app: &App, x: i32, y: i32, items: &[(u16, &str)]) -> Vec<Button> {
    let s = app.dpi_scale;
    let (b, _) = flow_buttons(
        s,
        Rect::new(x, y, app.client_w - x * 2, 30),
        y,
        &items.iter().map(|(id, l)| (*id, *l, true, false, false)).collect::<Vec<_>>(),
    );
    b
}
