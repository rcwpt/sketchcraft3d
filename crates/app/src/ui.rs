//! Main-window native UI: themes, fonts, layout, custom-drawn toolbar,
//! tool palette, dockable panels, document tabs and status bar.

use crate::cmd;
use crate::scene::ViewState;
use crate::win32::{self, Canvas, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK};
use crate::{App, TabHit, Tool};
use ca_document::{ObjKind, *};
use windows_sys::Win32::Graphics::Gdi::HFONT;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - d * 2).max(0), (self.h - d * 2).max(0))
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn sub(&self, x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect::new(self.x + x, self.y + y, w, h)
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: u32,
    pub panel: u32,
    pub panel_alt: u32,
    pub raised: u32,
    pub hover: u32,
    pub border: u32,
    pub border_soft: u32,
    pub text: u32,
    pub text_dim: u32,
    pub text_faint: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_soft: u32,
    pub accent_text: u32,
    pub selection: u32,
    pub danger: u32,
    pub ok: u32,
    pub warning: u32,
    pub input: u32,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            dark: true,
            bg: win32::rgb(20, 21, 24),
            panel: win32::rgb(29, 31, 35),
            panel_alt: win32::rgb(36, 39, 44),
            raised: win32::rgb(44, 48, 54),
            hover: win32::rgb(58, 63, 71),
            border: win32::rgb(50, 54, 61),
            border_soft: win32::rgb(41, 44, 50),
            text: win32::rgb(236, 234, 228),
            text_dim: win32::rgb(172, 171, 165),
            text_faint: win32::rgb(124, 127, 134),
            accent: win32::rgb(232, 150, 58),
            accent_hover: win32::rgb(244, 168, 82),
            accent_soft: win32::rgb(58, 45, 31),
            accent_text: win32::rgb(26, 17, 6),
            selection: win32::rgb(56, 49, 38),
            danger: win32::rgb(226, 108, 92),
            ok: win32::rgb(116, 190, 118),
            warning: win32::rgb(230, 184, 90),
            input: win32::rgb(24, 26, 30),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            bg: win32::rgb(233, 230, 223),
            panel: win32::rgb(245, 243, 237),
            panel_alt: win32::rgb(235, 232, 224),
            raised: win32::rgb(252, 251, 247),
            hover: win32::rgb(226, 222, 212),
            border: win32::rgb(206, 201, 190),
            border_soft: win32::rgb(220, 216, 207),
            text: win32::rgb(34, 37, 42),
            text_dim: win32::rgb(88, 92, 100),
            text_faint: win32::rgb(134, 137, 143),
            accent: win32::rgb(200, 106, 30),
            accent_hover: win32::rgb(220, 122, 40),
            accent_soft: win32::rgb(243, 226, 208),
            accent_text: win32::rgb(255, 255, 255),
            selection: win32::rgb(238, 226, 211),
            danger: win32::rgb(184, 58, 42),
            ok: win32::rgb(47, 125, 58),
            warning: win32::rgb(154, 104, 18),
            input: win32::rgb(255, 254, 250),
        }
    }
}

pub struct Fonts {
    pub small: HFONT,
    pub body: HFONT,
    pub bold: HFONT,
    pub title: HFONT,
    pub heading: HFONT,
    pub tiny: HFONT,
    pub mono: HFONT,
    pub mono_small: HFONT,
    pub mono_bold: HFONT,
}

impl Fonts {
    pub fn new(scale: f32) -> Self {
        let px = |v: f32| ((v * scale).round() as i32).max(8);
        Self {
            small: win32::make_font(px(11.5), false, false, "Segoe UI"),
            body: win32::make_font(px(12.5), false, false, "Segoe UI"),
            bold: win32::make_font(px(12.5), true, false, "Segoe UI"),
            title: win32::make_font(px(14.5), true, false, "Segoe UI"),
            heading: win32::make_font(px(19.0), true, false, "Segoe UI"),
            tiny: win32::make_font(px(10.0), false, false, "Segoe UI"),
            mono: win32::make_font(px(12.0), false, false, "Consolas"),
            mono_small: win32::make_font(px(10.5), false, false, "Consolas"),
            mono_bold: win32::make_font(px(12.0), true, false, "Consolas"),
        }
    }

    pub fn destroy(&self) {
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::DeleteObject;
            for f in [
                self.small, self.body, self.bold, self.title, self.heading, self.tiny, self.mono,
                self.mono_small, self.mono_bold,
            ] {
                DeleteObject(f as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Glyph {
    New,
    Open,
    Save,
    Undo,
    Redo,
    Select,
    Eraser,
    Rectangle,
    PushPull,
    Move,
    Orbit,
    Pan,
    Perspective,
    Wireframe,
    HiddenLine,
    XRay,
    Shadows,
    Section,
    Iso,
    Top,
    Front,
    Right,
    ZoomExtents,
    Ruby,
    Workbench,
    Theme,
    Box,
    Cylinder,
    Sphere,
    Cone,
    Torus,
    Pyramid,
    Plane,
    Eye,
    EyeOff,
    Group,
    Component,
    Face,
    Plus,
    Close,
    Camera,
    Trash,
    Function,
    Play,
}

#[derive(Clone)]
pub struct Button {
    pub rect: Rect,
    pub id: u16,
    pub glyph: Option<Glyph>,
    pub label: String,
    pub active: bool,
    pub enabled: bool,
    pub tip: String,
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub s: f32,
    pub toolbar: Rect,
    pub tabs: Rect,
    pub left: Rect,
    pub right: Rect,
    pub status: Rect,
    pub viewport: Rect,
}

pub fn compute_layout(app: &App, w: i32, h: i32) -> Layout {
    let s = app.dpi_scale;
    let px = |v: f32| (v * s).round() as i32;
    let toolbar_h = px(46.0);
    let tabs_h = px(30.0);
    let status_h = px(26.0);
    let left_w = px(app.settings.left_width).min(w / 3).max(px(96.0));
    let right_w = px(app.settings.right_width).min(w / 2).max(px(220.0));
    let toolbar = Rect::new(0, 0, w, toolbar_h);
    let tabs = Rect::new(0, toolbar_h, w, tabs_h);
    let status = Rect::new(0, h - status_h, w, status_h);
    let mid_y = toolbar_h + tabs_h;
    let mid_h = (h - status_h - mid_y).max(0);
    let left = Rect::new(0, mid_y, left_w, mid_h);
    let right = Rect::new(w - right_w, mid_y, right_w, mid_h);
    let vp_w = (w - left_w - right_w).max(0);
    let viewport = Rect::new(left_w, mid_y, vp_w, mid_h);
    Layout {
        w,
        h,
        s,
        toolbar,
        tabs,
        left,
        right,
        status,
        viewport,
    }
}

fn tb_btn(rect: Rect, id: u16, glyph: Glyph, active: bool, enabled: bool, tip: &str) -> Button {
    Button {
        rect,
        id,
        glyph: Some(glyph),
        label: String::new(),
        active,
        enabled,
        tip: tip.to_string(),
    }
}

pub fn toolbar_buttons(app: &App, l: &Layout) -> Vec<Button> {
    let s = l.s;
    let px = |v: f32| (v * s).round() as i32;
    let size = px(32.0);
    let gap = px(4.0);
    let sep = px(13.0);
    let mut x = px(168.0);
    let y = l.toolbar.y + (l.toolbar.h - size) / 2;
    let mut out = Vec::new();
    let mut push = |id: u16, glyph: Glyph, active: bool, enabled: bool, tip: &str, x: &mut i32| {
        out.push(tb_btn(Rect::new(*x, y, size, size), id, glyph, active, enabled, tip));
        *x += size + gap;
    };
    let ortho = app.tab().camera.state.ortho;
    // File group.
    push(cmd::NEW, Glyph::New, false, true, "New project (Ctrl+N)", &mut x);
    push(cmd::OPEN, Glyph::Open, false, true, "Open project (Ctrl+O)", &mut x);
    push(cmd::SAVE, Glyph::Save, false, true, "Save project (Ctrl+S)", &mut x);
    x += sep;
    let can_undo = !app.tab().undo.is_empty();
    let can_redo = !app.tab().redo.is_empty();
    push(cmd::UNDO, Glyph::Undo, false, can_undo, "Undo (Ctrl+Z)", &mut x);
    push(cmd::REDO, Glyph::Redo, false, can_redo, "Redo (Ctrl+Y)", &mut x);
    x += sep;
    // Standard views.
    push(cmd::VIEW_ISO, Glyph::Iso, false, true, "Isometric view", &mut x);
    push(cmd::VIEW_TOP, Glyph::Top, false, true, "Top view", &mut x);
    push(cmd::VIEW_FRONT, Glyph::Front, false, true, "Front view", &mut x);
    push(cmd::VIEW_RIGHT, Glyph::Right, false, true, "Right view", &mut x);
    push(cmd::ZOOM_EXTENTS, Glyph::ZoomExtents, false, true, "Zoom extents (F)", &mut x);
    x += sep;
    // Display styles.
    push(cmd::TOGGLE_PROJ, Glyph::Perspective, ortho, true, "Toggle perspective / parallel projection", &mut x);
    push(cmd::WIREFRAME, Glyph::Wireframe, app.view.wireframe, !app.view.hidden_line, "Wireframe display (Alt+W)", &mut x);
    push(cmd::HIDDEN_LINE, Glyph::HiddenLine, app.view.hidden_line, true, "Hidden line display (Alt+H)", &mut x);
    push(cmd::XRAY, Glyph::XRay, app.view.xray, !app.view.wireframe, "X-ray transparency (Alt+X)", &mut x);
    push(cmd::SHADOWS, Glyph::Shadows, app.view.shadows, !app.view.wireframe, "Shadows (Alt+S)", &mut x);
    push(cmd::SECTION, Glyph::Section, app.view.section, !app.view.wireframe, "Section plane: cut at X = offset, [ and ] move it", &mut x);
    x += sep;
    push(cmd::RUBY_CONSOLE, Glyph::Ruby, false, true, "Ruby console (Alt+R)", &mut x);
    push(cmd::WORKBENCH, Glyph::Workbench, false, true, "Developer & Reverse Engineering Workbench (Alt+D)", &mut x);
    // Theme toggle pinned to the right edge.
    let tx = l.toolbar.right() - size - px(12.0);
    let tip = if app.theme.dark { "Switch to light theme" } else { "Switch to dark theme" };
    out.push(tb_btn(Rect::new(tx, y, size, size), cmd::TOGGLE_THEME, Glyph::Theme, false, true, tip));
    out
}

pub fn left_buttons(app: &App, l: &Layout) -> Vec<Button> {
    let s = l.s;
    let px = |v: f32| (v.round() * s).round() as i32;
    let mut out = Vec::new();
    let x = l.left.x + px(6.0);
    let w = l.left.w - px(12.0);
    let mut y = l.left.y + px(8.0);
    // Section label handled by the paint routine using this offset.
    y += px(22.0);
    let tools: [(u16, Glyph, &str, Tool, &str); 7] = [
        (cmd::TOOL_SELECT, Glyph::Select, "Select", Tool::Select, "Select tool (Space)"),
        (cmd::TOOL_ERASER, Glyph::Eraser, "Eraser", Tool::Eraser, "Eraser: click an object to delete it (E)"),
        (cmd::TOOL_RECT, Glyph::Rectangle, "Rectangle", Tool::Rectangle, "Rectangle: drag on the ground plane (R)"),
        (cmd::TOOL_PUSH, Glyph::PushPull, "Push/Pull", Tool::PushPull, "Push/Pull: drag a face along its normal (P)"),
        (cmd::TOOL_MOVE, Glyph::Move, "Move", Tool::Move, "Move: drag the selection along the ground (M)"),
        (cmd::TOOL_ORBIT, Glyph::Orbit, "Orbit", Tool::Orbit, "Orbit camera (O or middle mouse)"),
        (cmd::TOOL_PAN, Glyph::Pan, "Pan", Tool::Pan, "Pan camera (H or Shift+middle mouse)"),
    ];
    for (id, glyph, label, tool, tip) in tools {
        out.push(Button {
            rect: Rect::new(x, y, w, px(36.0)),
            id,
            glyph: Some(glyph),
            label: label.to_string(),
            active: app.tool == tool,
            enabled: true,
            tip: tip.to_string(),
        });
        y += px(38.0);
    }
    y += px(10.0);
    // "CREATE" heading offset is accounted by paint using the first create button y.
    let creates: [(u16, Glyph, &str, &str); 7] = [
        (cmd::CREATE_BOX, Glyph::Box, "Box", "Create box (2 x 2 x 2)"),
        (cmd::CREATE_CYLINDER, Glyph::Cylinder, "Cylinder", "Create cylinder"),
        (cmd::CREATE_SPHERE, Glyph::Sphere, "Sphere", "Create sphere"),
        (cmd::CREATE_CONE, Glyph::Cone, "Cone", "Create cone"),
        (cmd::CREATE_TORUS, Glyph::Torus, "Torus", "Create torus"),
        (cmd::CREATE_PYRAMID, Glyph::Pyramid, "Pyramid", "Create pyramid"),
        (cmd::CREATE_PLANE, Glyph::Plane, "Flat face", "Create a flat rectangle on the ground"),
    ];
    y += px(22.0);
    for (id, glyph, label, tip) in creates {
        out.push(Button {
            rect: Rect::new(x, y, w, px(31.0)),
            id,
            glyph: Some(glyph),
            label: label.to_string(),
            active: false,
            enabled: true,
            tip: tip.to_string(),
        });
        y += px(33.0);
    }
    out
}

pub fn right_tab_rects(l: &Layout) -> [Rect; 5] {
    let s = l.s;
    let h = (34.0 * s).round() as i32;
    let tw = l.right.w / 5;
    let mut out = [Rect::default(); 5];
    for (i, r) in out.iter_mut().enumerate() {
        *r = Rect::new(l.right.x + i as i32 * tw, l.right.y, tw, h);
    }
    out
}

pub fn right_content(l: &Layout) -> Rect {
    let h = (34.0 * l.s).round() as i32;
    Rect::new(
        l.right.x + (10.0 * l.s) as i32,
        l.right.y + h + (10.0 * l.s) as i32,
        l.right.w - (20.0 * l.s) as i32,
        (l.right.h - h - (12.0 * l.s) as i32).max(0),
    )
}

pub fn outliner_list_rect(l: &Layout) -> Rect {
    let c = right_content(l);
    let top = c.y + (30.0 * l.s) as i32;
    Rect::new(c.x, top, c.w, (c.bottom() - top - (26.0 * l.s) as i32).max(0))
}

pub fn outliner_rows(app: &App, l: &Layout) -> Vec<(u32, Rect)> {
    let list = outliner_list_rect(l);
    let row_h = (30.0 * l.s).round() as i32;
    let tab = app.tab();
    let mut out = Vec::new();
    for (i, obj) in tab.doc.objects.iter().enumerate() {
        let y = list.y + i as i32 * row_h - app.outliner_scroll;
        if y + row_h < list.y || y > list.bottom() {
            continue;
        }
        out.push((obj.id, Rect::new(list.x, y, list.w, row_h)));
    }
    out
}

pub fn material_cells(app: &App, l: &Layout) -> Vec<(u32, Rect, Rect)> {
    let c = right_content(l);
    let s = l.s;
    let cols = 4;
    let gap = (7.0 * s) as i32;
    let cw = (c.w - gap * (cols - 1)) / cols;
    let ch = (76.0 * s) as i32;
    let mut out = Vec::new();
    let tab = app.tab();
    for (i, m) in tab.doc.materials.iter().enumerate() {
        let col = i % cols as usize;
        let row = i / cols as usize;
        let x = c.x + col as i32 * (cw + gap);
        let y = c.y + row as i32 * ch;
        let sw = Rect::new(x, y, cw, (42.0 * s) as i32);
        out.push((m.id, Rect::new(x, y, cw, ch - gap), sw));
    }
    out
}

pub fn tag_rows(app: &App, l: &Layout) -> Vec<(u32, Rect)> {
    let c = right_content(l);
    let row_h = (34.0 * l.s).round() as i32;
    app.tab()
        .doc
        .tags
        .iter()
        .enumerate()
        .map(|(i, t)| {
            (
                t.id,
                Rect::new(c.x, c.y + i as i32 * row_h, c.w, row_h),
            )
        })
        .collect()
}

pub fn scene_rows(app: &App, l: &Layout) -> Vec<(u32, Rect)> {
    let c = right_content(l);
    let top = c.y + (40.0 * l.s) as i32;
    let row_h = (36.0 * l.s).round() as i32;
    app.tab()
        .doc
        .scenes
        .iter()
        .enumerate()
        .map(|(i, sc)| {
            (
                sc.id,
                Rect::new(c.x, top + i as i32 * row_h, c.w, row_h),
            )
        })
        .collect()
}

pub fn info_buttons(app: &App, l: &Layout) -> Vec<Button> {
    let c = right_content(l);
    let s = l.s;
    let bh = (30.0 * s) as i32;
    let bw = (c.w - (8.0 * s) as i32) / 2;
    let y = c.bottom() - bh * 3 - (8.0 * s) as i32;
    let mut out = Vec::new();
    let sel = app.tab().selection.len();
    let single_group = sel == 1
        && app
            .tab()
            .doc
            .object(app.tab().selection[0])
            .map(|o| matches!(o.kind, ObjKind::Group))
            .unwrap_or(false);
    let mk = |r: Rect, id: u16, label: &str, active: bool, enabled: bool| Button {
        rect: r,
        id,
        glyph: None,
        label: label.to_string(),
        active,
        enabled,
        tip: String::new(),
    };
    out.push(mk(
        Rect::new(c.x, y, bw, bh),
        cmd::DUPLICATE,
        "Duplicate",
        false,
        sel > 0,
    ));
    out.push(mk(
        Rect::new(c.x + bw + (8.0 * s) as i32, y, bw, bh),
        cmd::MAKE_COMPONENT,
        "Make Component",
        false,
        single_group,
    ));
    out.push(mk(
        Rect::new(c.x, y + bh + (6.0 * s) as i32, bw, bh),
        cmd::CENTER_OBJECT,
        "Center view",
        false,
        sel > 0,
    ));
    out.push(mk(
        Rect::new(c.x + bw + (8.0 * s) as i32, y + bh + (6.0 * s) as i32, bw, bh),
        cmd::REPAIR_MESH,
        "Repair mesh",
        false,
        sel > 0,
    ));
    out.push(mk(
        Rect::new(c.x, y + (bh + (6.0 * s) as i32) * 2, c.w, bh),
        cmd::DELETE,
        "Delete selection",
        false,
        sel > 0,
    ));
    out
}

pub fn draw_glyph(c: &Canvas, glyph: Glyph, cx: i32, cy: i32, size: i32, color: u32) {
    let h = size / 2;
    let lw = (size / 12).max(1);
    let x0 = cx - h;
    let y0 = cy - h;
    let x1 = cx + h;
    let y1 = cy + h;
    match glyph {
        Glyph::New => {
            c.polyline(&[(x0 + h / 2, y0), (x1 - h / 3, y0), (x1, y0 + h / 3), (x1, y1), (x0 + h / 2, y1), (x0 + h / 2, y0)], lw, color);
            c.line(x1 - h / 3, y0, x1 - h / 3, y0 + h / 3, lw, color);
            c.line(x1 - h / 3, y0 + h / 3, x1, y0 + h / 3, lw, color);
            c.line(cx, cy - h / 5, cx, cy + h / 3, lw, color);
            c.line(cx - h / 4, cy + h / 12, cx + h / 4, cy + h / 12, lw, color);
        }
        Glyph::Open => {
            c.polygon(
                &[(x0, y0 + h / 3), (cx - h / 4, y0 + h / 3), (cx - h / 8, y0), (x0 + h / 2, y0), (x0 + h / 2, y0 + h / 3), (x0, y0 + h / 3)],
                color,
                None,
            );
            c.polyline(&[(x0, y0 + h / 3), (x0 + h / 3, y1), (x1, y1), (x1, y0 + h / 3), (x0, y0 + h / 3)], lw, color);
        }
        Glyph::Save => {
            c.polyline(&[(x0, y0), (x1 - h / 4, y0), (x1, y0 + h / 4), (x1, y1), (x0, y1), (x0, y0)], lw, color);
            c.frame(cx - h / 3, y0 + lw, size / 3, h / 2, color);
            c.frame(cx - h / 2, cy + h / 4, size * 3 / 4, h / 2, color);
        }
        Glyph::Undo | Glyph::Redo => {
            let dir = if matches!(glyph, Glyph::Undo) { -1 } else { 1 };
            let pts: Vec<(i32, i32)> = (0..=8)
                .map(|i| {
                    let t = i as f32 / 8.0 * std::f32::consts::PI;
                    let px = cx - dir * (t.cos() * h as f32 * 0.75) as i32;
                    let py = cy + h / 4 - (t.sin() * h as f32 * 0.75) as i32;
                    (px, py)
                })
                .collect();
            c.polyline(&pts, lw, color);
            let ax = cx - dir * h * 3 / 4;
            let ay = cy + h / 4;
            c.polyline(&[(ax - dir * h / 3, ay - h / 5), (ax, ay), (ax - dir * h / 3, ay + h / 5)], lw, color);
        }
        Glyph::Select => {
            c.polygon(
                &[(x0 + h / 3, y0), (x0 + h / 3, y1 - h / 2), (cx - h / 6, cy + h / 5), (cx + h / 6, y1), (cx + h / 2, y1 - h / 5), (cx + h / 6, cy + h / 5), (x1 - h / 3, cy + h / 8), (x0 + h / 3, y0)],
                color,
                None,
            );
        }
        Glyph::Eraser => {
            let pts = [(x0 + h, cy - h / 2), (x1, cy + h / 6), (cx - h / 5, y1), (x0, cy + h / 3), (x0 + h, cy - h / 2)];
            c.polygon(&pts, color, None);
            c.line(x0 + h / 2, cy + h / 2, x1 - h / 3, cy - h / 6, lw, win32::rgb(30, 31, 35));
        }
        Glyph::Rectangle => {
            c.frame(x0 + lw, y0 + h / 2, size - lw * 2, h, color);
            c.fill(x0 + lw, y0 + h / 2, (size - lw * 2) / 4, h, color);
        }
        Glyph::PushPull => {
            c.frame(x0, cy + h / 4, size, h / 2 + h / 8, color);
            c.line(cx, cy + h / 4, cx, y0, lw + 1, color);
            c.polyline(&[(cx - h / 3, y0 + h / 3), (cx, y0), (cx + h / 3, y0 + h / 3)], lw + 1, color);
        }
        Glyph::Move => {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let ex = cx + dx * h;
                let ey = cy + dy * h;
                c.line(cx, cy, ex, ey, lw, color);
                let px = -dy;
                let py = dx;
                c.polyline(&[(ex - dx * h / 3 + px * h / 4, ey - dy * h / 3 + py * h / 4), (ex, ey), (ex - dx * h / 3 - px * h / 4, ey - dy * h / 3 - py * h / 4)], lw, color);
            }
        }
        Glyph::Orbit => {
            let pts: Vec<(i32, i32)> = (0..=20)
                .map(|i| {
                    let t = i as f32 / 20.0 * std::f32::consts::TAU;
                    (cx + (t.cos() * h as f32 * 0.9) as i32, cy + (t.sin() * h as f32 * 0.55) as i32)
                })
                .collect();
            c.polyline(&pts, lw + 1, color);
            c.ellipse(cx, cy, (h as f32 * 0.4) as i32, h, color, None);
            c.ellipse(cx, cy, (h as f32 * 0.4) as i32 - lw, h - lw, win32::rgb(30, 31, 35), None);
            let ax = cx + h * 3 / 4;
            let ay = cy - h / 3;
            c.polyline(&[(ax - h / 3, ay - h / 6), (ax, ay), (ax + h / 6, ay + h / 3)], lw + 1, color);
        }
        Glyph::Pan => {
            c.line(x0, cy, x1, cy, lw, color);
            c.line(cx, y0, cx, y1, lw, color);
            c.polyline(&[(x0 + h / 3, cy - h / 3), (x0, cy), (x0 + h / 3, cy + h / 3)], lw, color);
            c.polyline(&[(x1 - h / 3, cy - h / 3), (x1, cy), (x1 - h / 3, cy + h / 3)], lw, color);
            c.polyline(&[(cx - h / 3, y0 + h / 3), (cx, y0), (cx + h / 3, y0 + h / 3)], lw, color);
            c.polyline(&[(cx - h / 3, y1 - h / 3), (cx, y1), (cx + h / 3, y1 - h / 3)], lw, color);
        }
        Glyph::Perspective => {
            c.polyline(&[(x0, y0 + h / 2), (cx, cy + h / 2), (x1, y0 + h / 2)], lw, color);
            c.line(x0, y0 + h / 2, cx, y1, lw, color);
            c.line(x1, y0 + h / 2, cx, y1, lw, color);
            c.line(x0, y0 + h / 2, x1, y0 + h / 2, lw, color);
        }
        Glyph::Wireframe => {
            let top = [(cx, y0), (x1, cy - h / 2), (cx, cy), (x0, cy - h / 2)];
            let silhouette = [(cx, y0), (x1, cy - h / 2), (x1, cy + h / 2), (cx, y1), (x0, cy + h / 2), (x0, cy - h / 2), (cx, y0)];
            c.polyline(&silhouette, lw, color);
            c.line(top[3].0, top[3].1, top[2].0, top[2].1, lw, color);
            c.line(top[1].0, top[1].1, top[2].0, top[2].1, lw, color);
            c.line(top[2].0, top[2].1, cx, y1, lw, color);
        }
        Glyph::HiddenLine => {
            let silhouette = [(cx, y0), (x1, cy - h / 2), (x1, cy + h / 2), (cx, y1), (x0, cy + h / 2), (x0, cy - h / 2)];
            c.polygon(&silhouette, color, Some(color));
            let cut = win32::rgb(30, 31, 35);
            c.line(x0, cy - h / 2, cx, cy, lw, cut);
            c.line(x1, cy - h / 2, cx, cy, lw, cut);
            c.line(cx, cy, cx, y1, lw, cut);
        }
        Glyph::XRay => {
            c.frame(x0, y0 + h / 4, size, size - h / 2, color);
            let mut x = x0 + h / 2;
            while x < x1 {
                c.line(x, y0 + h / 4, x, y1 - h / 4, lw, color);
                x += h / 2;
            }
            c.line(x0, cy + h / 8, x1, cy + h / 8, lw, color);
            c.polyline(&[(x1 - h / 3, y0), (x1, y0), (x1, y0 + h / 3)], lw, color);
        }
        Glyph::Shadows => {
            c.ellipse(cx - h / 4, cy - h / 4, h / 2, h / 2, color, None);
            c.polygon(&[(x0, y1), (cx + h / 3, cy + h / 4), (x1, y1)], win32::rgb(90, 94, 102), None);
        }
        Glyph::Section => {
            c.frame(x0, y0, size, size, color);
            c.polygon(&[(x0, y1), (x1, y0), (x1, y1)], color, None);
            c.line(x0, y1, x1, y0, lw + 1, win32::rgb(30, 31, 35));
        }
        Glyph::Iso => {
            c.polygon(&[(cx, y0), (x1, y0 + h / 2), (cx, y1), (x0, y0 + h / 2)], color, None);
            c.line(cx, y0, cx, cy, lw, win32::rgb(30, 31, 35));
            c.line(cx, cy, x0, y0 + h / 2, lw, win32::rgb(30, 31, 35));
            c.line(cx, cy, x1, y0 + h / 2, lw, win32::rgb(30, 31, 35));
        }
        Glyph::Top => {
            c.fill(x0, y0, size, h, color);
            c.frame(x0, y0, size, size, color);
        }
        Glyph::Front => {
            c.fill(x0, cy, size, h, color);
            c.frame(x0, cy, size, h, color);
        }
        Glyph::Right => {
            c.fill(cx, cy, h, h, color);
            c.frame(x0, y0, size, size, color);
        }
        Glyph::ZoomExtents => {
            let b = lw + 1;
            c.polyline(&[(x0, y0 + h / 2), (x0, y0), (x0 + h / 2, y0)], b, color);
            c.polyline(&[(x1 - h / 2, y0), (x1, y0), (x1, y0 + h / 2)], b, color);
            c.polyline(&[(x0, y1 - h / 2), (x0, y1), (x0 + h / 2, y1)], b, color);
            c.polyline(&[(x1 - h / 2, y1), (x1, y1), (x1, y1 - h / 2)], b, color);
            c.fill(cx - lw, cy - lw, lw * 3, lw * 3, color);
        }
        Glyph::Ruby => {
            c.ellipse(cx, cy, h, h, win32::rgb(150, 42, 38), None);
            c.text("Rb", cx - h, cy - h + 1, size, size, unsafe { FONT_CACHE.with(|f| *f.borrow()) }, win32::rgb(255, 226, 220), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        Glyph::Workbench => {
            c.frame(x0, y0 + h / 4, size, size - h / 2, color);
            c.ellipse(cx + h / 3, cy + h / 4, h / 3, h / 3, color, None);
            c.line(cx + h / 2, cy + h / 2, x1, y1, lw + 1, color);
            c.line(x0 + h / 4, cy + h / 8, x0 + h, cy + h / 8, lw, color);
        }
        Glyph::Theme => {
            c.ellipse(cx, cy, h / 2, h / 2, color, None);
            let hf = h as f32;
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (s, co) = a.sin_cos();
                c.line(cx + (co * hf * 0.75) as i32, cy + (s * hf * 0.75) as i32, cx + (co * hf) as i32, cy + (s * hf) as i32, lw, color);
            }
        }
        Glyph::Box => {
            let s2 = size;
            c.frame(x0 + s2 / 4, cy - s2 / 4, s2 * 3 / 4, s2 * 3 / 4, color);
            c.polyline(&[(x0 + s2 / 4, cy - s2 / 4), (cx - s2 / 8, y0), (x1 - s2 / 8, y0 + s2 / 4), (x1, cy - s2 / 4)], lw, color);
            c.line(cx - s2 / 8, y0, cx - s2 / 8, y0 + s2 / 2, lw, color);
        }
        Glyph::Cylinder => {
            c.ellipse(cx, y0 + h / 3, h * 2 / 3, h / 3, color, None);
            c.fill(cx - (h * 2 / 3), y0 + h / 3, h * 4 / 3, size - h * 2 / 3, color);
            c.ellipse(cx, y1 - h / 3, h * 2 / 3, h / 3, color, None);
            c.ellipse(cx, y0 + h / 3, h * 2 / 3 - lw, h / 3 - lw, win32::rgb(30, 31, 35), None);
            c.ellipse(cx, y1 - h / 3, h * 2 / 3 - lw, h / 3 - lw, win32::rgb(30, 31, 35), None);
        }
        Glyph::Sphere => {
            c.ellipse(cx, cy, h - lw, h - lw, color, None);
            c.ellipse(cx, cy, h - lw * 3, h / 3, win32::rgb(30, 31, 35), None);
        }
        Glyph::Cone => {
            c.polygon(&[(cx, y0), (x1, y1 - h / 4), (x0, y1 - h / 4)], color, None);
            c.ellipse(cx, y1 - h / 4, h, h / 3, color, None);
        }
        Glyph::Torus => {
            c.ellipse(cx, cy, h, h * 2 / 3, color, None);
            c.ellipse(cx, cy, h / 2, h / 4, win32::rgb(30, 31, 35), None);
        }
        Glyph::Pyramid => {
            c.polygon(&[(cx, y0), (x1, y1), (x0, y1)], color, None);
            c.line(cx, y0, cx, y1, lw, win32::rgb(30, 31, 35));
        }
        Glyph::Plane => {
            c.frame(x0, cy - h / 4, size, h / 2, color);
            c.line(x0, cy - h / 4, x1, cy + h / 4, lw, color);
            c.line(x0, cy + h / 4, x1, cy - h / 4, lw, color);
        }
        Glyph::Eye | Glyph::EyeOff => {
            c.ellipse(cx, cy, h, (h as f32 * 0.6) as i32, if matches!(glyph, Glyph::Eye) { color } else { 0 }, Some(color));
            if matches!(glyph, Glyph::Eye) {
                c.ellipse(cx, cy, (h / 3).max(1), (h / 3).max(1), win32::rgb(24, 26, 30), None);
            } else {
                c.line(x0, y1, x1, y0, lw + 1, color);
            }
        }
        Glyph::Group => {
            c.frame(x0, cy - h / 2, h, h, color);
            c.frame(cx - h / 4, cy, h, h, color);
        }
        Glyph::Component => {
            c.polygon(&[(cx, y0), (x1, cy), (cx, y1), (x0, cy)], color, None);
            c.line(cx, y0, cx, y1, lw, win32::rgb(30, 31, 35));
            c.line(x0, cy, x1, cy, lw, win32::rgb(30, 31, 35));
        }
        Glyph::Face => {
            c.polygon(&[(x0, y1), (cx, y0), (x1, y1)], color, None);
        }
        Glyph::Plus => {
            c.line(cx, y0, cx, y1, lw + 1, color);
            c.line(x0, cy, x1, cy, lw + 1, color);
        }
        Glyph::Close => {
            c.line(x0 + h / 3, y0 + h / 3, x1 - h / 3, y1 - h / 3, lw + 1, color);
            c.line(x1 - h / 3, y0 + h / 3, x0 + h / 3, y1 - h / 3, lw + 1, color);
        }
        Glyph::Camera => {
            c.frame(x0 + h / 3, y0 + h / 4, size - h / 3, size - h / 2, color);
            c.polygon(&[(x0 + h / 3, cy), (x0, y0 + h / 2), (x0, y1 - h / 4)], color, None);
            c.ellipse(cx + h / 6, cy, h / 4, h / 4, color, Some(win32::rgb(30, 31, 35)));
        }
        Glyph::Trash => {
            c.frame(x0 + h / 3, y0 + h / 3, size - h * 2 / 3, size - h / 2, color);
            c.line(x0 + h / 6, y0 + h / 4, x1 - h / 6, y0 + h / 4, lw + 1, color);
            c.line(cx, y0, cx, y0 + h / 4, lw, color);
            c.line(cx - h / 4, cy, cx - h / 4, y1 - h / 4, lw, color);
            c.line(cx + h / 4, cy, cx + h / 4, y1 - h / 4, lw, color);
        }
        Glyph::Function => {
            c.polyline(&[(x1 - h / 3, y0 + h / 3), (cx, y0 + h / 3), (cx, y1), (x0 + h / 3, y1), (x0 + h / 3, cy - h / 6), (x0, cy - h / 6)], lw + 1, color);
        }
        Glyph::Play => {
            c.polygon(&[(x0 + h / 3, y0 + h / 5), (x1 - h / 4, cy), (x0 + h / 3, y1 - h / 5)], color, None);
        }
    }
}

thread_local! {
    static FONT_CACHE: std::cell::RefCell<HFONT> = std::cell::RefCell::new(std::ptr::null_mut());
}
pub fn set_glyph_font(f: HFONT) {
    FONT_CACHE.with(|c| *c.borrow_mut() = f);
}

fn draw_logo(c: &Canvas, x: i32, y: i32, s: f32, t: &Theme) {
    let u = (s * 1.0).round().max(1.0) as i32;
    let cx = x + 18 * u;
    let cy = y + 22 * u;
    let r = 11 * u;
    // Isometric cube mark.
    let top = [(cx, cy - r), (cx + r, cy - r / 2), (cx, cy), (cx - r, cy - r / 2)];
    let left = [(cx - r, cy - r / 2), (cx, cy), (cx, cy + r), (cx - r, cy + r / 2)];
    let right = [(cx, cy), (cx + r, cy - r / 2), (cx + r, cy + r / 2), (cx, cy + r)];
    c.polygon(&top, win32::mix_color(t.accent, win32::rgb(255, 255, 255), 0.35), None);
    c.polygon(&left, t.accent, None);
    c.polygon(&right, win32::mix_color(t.accent, win32::rgb(0, 0, 0), 0.35), None);
}

fn draw_toolbar_button(c: &Canvas, app: &App, b: &Button, t: &Theme) {
    let hover = app.hover_cmd == Some(b.id);
    let bg = if b.active {
        t.accent_soft
    } else if hover && b.enabled {
        t.hover
    } else {
        t.panel
    };
    if bg != t.panel {
        c.round_rect(b.rect.x, b.rect.y, b.rect.w, b.rect.h, 6, bg, None);
    }
    if b.active {
        let line = (b.rect.h as f32 * 0.08).round().max(2.0) as i32;
        c.fill(b.rect.x + b.rect.w / 4, b.rect.bottom() - line, b.rect.w / 2, line, t.accent);
    }
    let color = if !b.enabled {
        t.text_faint
    } else if b.active {
        t.accent
    } else {
        t.text_dim
    };
    if let Some(g) = b.glyph {
        let size = (b.rect.h as f32 * 0.46).round() as i32;
        draw_glyph(c, g, b.rect.x + b.rect.w / 2, b.rect.y + b.rect.h / 2, size, color);
    }
}

fn draw_side_button(c: &Canvas, app: &App, b: &Button, t: &Theme) {
    let hover = app.hover_cmd == Some(b.id);
    let bg = if b.active {
        t.accent_soft
    } else if hover {
        t.hover
    } else {
        t.panel
    };
    if bg != t.panel {
        c.round_rect(b.rect.x, b.rect.y, b.rect.w, b.rect.h, 5, bg, None);
    }
    if b.active {
        c.fill(b.rect.x, b.rect.y + b.rect.h / 5, 3, b.rect.h - 2 * (b.rect.h / 5), t.accent);
    }
    let color = if b.active { t.accent } else { t.text_dim };
    let gs = (b.rect.h as f32 * 0.5).round() as i32;
    draw_glyph(c, b.glyph.unwrap_or(Glyph::Box), b.rect.x + 21, b.rect.y + b.rect.h / 2, gs, color);
    c.text(
        &b.label,
        b.rect.x + 38,
        b.rect.y,
        b.rect.w - 42,
        b.rect.h,
        app.fonts.body,
        if b.active { t.text } else { t.text_dim },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
}

fn draw_flat_button(c: &Canvas, app: &App, r: Rect, label: &str, enabled: bool, primary: bool, danger: bool, t: &Theme, font: HFONT) {
    let bg = if !enabled {
        t.panel_alt
    } else if primary {
        t.accent
    } else if danger {
        win32::mix_color(t.panel, t.danger, 0.18)
    } else {
        t.raised
    };
    c.round_rect(r.x, r.y, r.w, r.h, 5, bg, Some(if primary { t.accent } else { t.border }));
    let fg = if !enabled {
        t.text_faint
    } else if primary {
        t.accent_text
    } else if danger {
        t.danger
    } else {
        t.text
    };
    c.text(label, r.x + 4, r.y, r.w - 8, r.h, font, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

pub fn draw_button(c: &Canvas, app: &App, r: Rect, label: &str, enabled: bool, primary: bool, danger: bool) {
    draw_flat_button(c, app, r, label, enabled, primary, danger, &app.theme, app.fonts.small);
}

pub fn button_at(app: &App, x: i32, y: i32) -> Option<Button> {
    let l = compute_layout(app, app.client_w, app.client_h);
    if l.toolbar.contains(x, y) {
        return toolbar_buttons(app, &l).into_iter().find(|b| b.rect.contains(x, y) && b.enabled);
    }
    if l.left.contains(x, y) {
        return left_buttons(app, &l).into_iter().find(|b| b.rect.contains(x, y) && b.enabled);
    }
    None
}

// ---------------------------------------------------------------------------
// Main paint routine
// ---------------------------------------------------------------------------

pub fn paint_main(app: &App, c: &Canvas) {
    let w = c.w;
    let h = c.h;
    let l = compute_layout(app, w, h);
    let t = &app.theme;
    c.fill(0, 0, w, h, t.bg);

    // Viewport placeholder (the GPU child window paints over this on screen).
    c.fill(l.viewport.x, l.viewport.y, l.viewport.w, l.viewport.h, win32::rgb(30, 32, 35));

    // --- Toolbar ---
    c.fill(l.toolbar.x, l.toolbar.y, l.toolbar.w, l.toolbar.h, t.panel);
    c.fill(0, l.toolbar.bottom() - 1, w, 1, t.border);
    draw_logo(c, (10.0 * l.s) as i32, l.toolbar.y, l.s, t);
    let word_x = (40.0 * l.s) as i32;
    let word_y = l.toolbar.y + (9.0 * l.s) as i32;
    c.text("SketchCraft", word_x, word_y, (130.0 * l.s) as i32, (22.0 * l.s) as i32, app.fonts.title, t.text, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    let ww = c.measure("SketchCraft", app.fonts.title).0;
    c.text("3D", word_x + ww + (5.0 * l.s) as i32, word_y, (40.0 * l.s) as i32, (22.0 * l.s) as i32, app.fonts.bold, t.accent, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    if l.s >= 1.1 {
        c.text("NATIVE WIN32 STUDIO", word_x, word_y + (20.0 * l.s) as i32, (140.0 * l.s) as i32, (14.0 * l.s) as i32, app.fonts.tiny, t.text_faint, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    }
    for b in toolbar_buttons(app, &l) {
        draw_toolbar_button(c, app, &b, t);
    }

    // --- Document tabs ---
    c.fill(l.tabs.x, l.tabs.y, l.tabs.w, l.tabs.h, t.panel_alt);
    c.fill(0, l.tabs.bottom() - 1, w, 1, t.border);
    let tab_w = ((l.tabs.w as f32 / app.docs.len().max(1) as f32).min(210.0 * l.s)).max(120.0 * l.s) as i32;
    let mut tx = (10.0 * l.s) as i32;
    for (i, tab) in app.docs.iter().enumerate() {
        let r = Rect::new(tx, l.tabs.y, tab_w, l.tabs.h);
        let active = i == app.active;
        c.fill(r.x, r.y, r.w, r.h, if active { t.panel } else { t.panel_alt });
        if active {
            c.fill(r.x, r.y, r.w, 2, t.accent);
        }
        c.fill(r.right() - 1, r.y + 5, 1, r.h - 10, t.border_soft);
        let title = if tab.doc.modified {
            format!("{} *", tab.doc.title)
        } else {
            tab.doc.title.clone()
        };
        c.text(&title, r.x + (10.0 * l.s) as i32, r.y, r.w - (36.0 * l.s) as i32, r.h, if active { app.fonts.bold } else { app.fonts.body }, if active { t.text } else { t.text_dim }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let xr = Rect::new(r.right() - (26.0 * l.s) as i32, r.y + (5.0 * l.s) as i32, (20.0 * l.s) as i32, (20.0 * l.s) as i32);
        draw_glyph(c, Glyph::Close, xr.x + xr.w / 2, xr.y + xr.h / 2, (11.0 * l.s) as i32, t.text_faint);
        tx += tab_w;
    }
    let plus = Rect::new(tx + (6.0 * l.s) as i32, l.tabs.y + (4.0 * l.s) as i32, (22.0 * l.s) as i32, (22.0 * l.s) as i32);
    draw_glyph(c, Glyph::Plus, plus.x + plus.w / 2, plus.y + plus.h / 2, (12.0 * l.s) as i32, t.text_dim);
    // Right side of tab bar: save state.
    let state_text = if app.tab().doc.modified { "Unsaved changes" } else { "All changes saved" };
    c.text(state_text, (w as f32 - 200.0 * l.s) as i32, l.tabs.y, (190.0 * l.s) as i32, l.tabs.h, app.fonts.small, if app.tab().doc.modified { t.warning } else { t.text_faint }, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);

    // --- Left palette ---
    c.fill(l.left.x, l.left.y, l.left.w, l.left.h, t.panel);
    c.fill(l.left.right() - 1, l.left.y, 1, l.left.h, t.border);
    let sx = l.left.x + (14.0 * l.s) as i32;
    let sy = l.left.y + (8.0 * l.s) as i32;
    c.text("TOOLS", sx, sy, l.left.w - 20, (18.0 * l.s) as i32, app.fonts.tiny, t.text_faint, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    let left_btns = left_buttons(app, &l);
    if let Some(first_create) = left_btns.get(7) {
        let cy = first_create.rect.y - (22.0 * l.s) as i32;
        c.text("CREATE", sx, cy, l.left.w - 20, (18.0 * l.s) as i32, app.fonts.tiny, t.text_faint, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    }
    let saved = c.save_dc();
    c.clip(l.left.x, l.left.y, l.left.w, l.left.h);
    for b in &left_btns {
        draw_side_button(c, app, b, t);
    }
    c.restore_dc(saved);

    // --- Right panel ---
    c.fill(l.right.x, l.right.y, l.right.w, l.right.h, t.panel);
    c.fill(l.right.x, l.right.y, 1, l.right.h, t.border);
    paint_right_tabs(c, app, &l, t);
    let saved = c.save_dc();
    c.clip(l.right.x, l.right.y, l.right.w, l.right.h);
    paint_right_content(c, app, &l, t);
    c.restore_dc(saved);

    // --- Status bar ---
    c.fill(l.status.x, l.status.y, l.status.w, l.status.h, t.panel);
    c.fill(0, l.status.y, w, 1, t.border);
    let hint = if app.status.is_empty() { &app.status_hint } else { &app.status };
    c.text(hint, (12.0 * l.s) as i32, l.status.y, (l.status.w as f32 * 0.62) as i32, l.status.h, app.fonts.small, t.text_dim, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    let tab = app.tab();
    let faces: usize = tab
        .doc
        .objects
        .iter()
        .filter_map(|o| tab.doc.def_mesh(o))
        .map(|m| m.faces.len())
        .sum();
    let backend = app
        .renderer
        .as_ref()
        .map(|r| r.gpu_info().backend.clone())
        .unwrap_or_else(|| "GPU unavailable".into());
    let stats = format!(
        "{} object{} · {} faces · {} selected   |   {} · {:.1} ms",
        tab.doc.objects.len(),
        if tab.doc.objects.len() == 1 { "" } else { "s" },
        faces,
        tab.selection.len(),
        backend,
        app.frame_ms
    );
    c.text(&stats, (l.status.w as f32 * 0.50) as i32, l.status.y, (l.status.w as f32 * 0.49) as i32, l.status.h, app.fonts.small, t.text_faint, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

fn paint_right_tabs(c: &Canvas, app: &App, l: &Layout, t: &Theme) {
    let rects = right_tab_rects(l);
    let labels = ["Outliner", "Material", "Tags", "Scenes", "Info"];
    c.fill(l.right.x, l.right.y, l.right.w, rects[0].h, t.panel_alt);
    for (i, r) in rects.iter().enumerate() {
        let active = app.right_tab == i;
        c.text(labels[i], r.x, r.y, r.w, r.h, if active { app.fonts.bold } else { app.fonts.small }, if active { t.text } else { t.text_dim }, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        if active {
            c.fill(r.x + r.w / 4, r.bottom() - 2, r.w / 2, 2, t.accent);
        }
    }
    c.fill(l.right.x, rects[0].bottom() - 1, l.right.w, 1, t.border);
}

fn wrap_text(c: &Canvas, text: &str, font: HFONT, max_w: i32) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.split('\n') {
        if raw.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        for word in raw.split(' ') {
            let trial = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if c.measure(&trial, font).0 > max_w && !cur.is_empty() {
                lines.push(cur);
                cur = word.to_string();
                // Hard-break very long words.
                while c.measure(&cur, font).0 > max_w && cur.chars().count() > 1 {
                    let mut cut = cur.len();
                    while cut > 1 && c.measure(&cur[..cut], font).0 > max_w {
                        cut -= 1;
                    }
                    lines.push(cur[..cut].to_string());
                    cur = cur[cut..].to_string();
                }
            } else {
                cur = trial;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    lines
}

pub fn wrapped_lines(c: &Canvas, text: &str, font: HFONT, max_w: i32) -> Vec<String> {
    wrap_text(c, text, font, max_w)
}

fn section_heading(c: &Canvas, app: &App, l: &Layout, t: &Theme, text: &str, y: i32, right_text: Option<&str>) {
    let c_rect = right_content(l);
    c.text(text, c_rect.x, y, c_rect.w - 70, (20.0 * l.s) as i32, app.fonts.bold, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    if let Some(rt) = right_text {
        c.text(rt, c_rect.x + c_rect.w - 80, y, 80, (20.0 * l.s) as i32, app.fonts.tiny, t.text_faint, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
    }
}

fn paint_right_content(c: &Canvas, app: &App, l: &Layout, t: &Theme) {
    let tab = app.tab();
    let content = right_content(l);
    let s = l.s;
    match app.right_tab {
        0 => {
            // Outliner
            section_heading(c, app, l, t, "Model", content.y, Some(&format!("{} items", tab.doc.objects.len())));
            let list = outliner_list_rect(l);
            c.fill(list.x, list.y, list.w, list.h, t.input);
            c.frame(list.x, list.y, list.w, list.h, t.border);
            let row_h = (30.0 * s).round() as i32;
            let saved = c.save_dc();
            c.clip(list.x + 1, list.y + 1, list.w - 2, list.h - 2);
            for (id, r) in outliner_rows(app, l) {
                let Some(obj) = tab.doc.object(id) else { continue };
                let selected = tab.selection.contains(&id);
                if selected {
                    c.fill(r.x + 1, r.y, r.w - 2, r.h, t.selection);
                    c.fill(r.x + 1, r.y, 2, r.h, t.accent);
                }
                let eye_cx = r.x + (20.0 * s) as i32;
                let dimmed = !obj.visible || !tab.doc.tag_visible(obj.tag_id);
                let eye_color = if dimmed { t.text_faint } else { t.text_dim };
                draw_glyph(c, if obj.visible { Glyph::Eye } else { Glyph::EyeOff }, eye_cx, r.y + r.h / 2, (13.0 * s) as i32, eye_color);
                let type_glyph = match obj.kind {
                    ObjKind::Group => Glyph::Group,
                    ObjKind::Component { .. } => Glyph::Component,
                };
                draw_glyph(c, type_glyph, r.x + (40.0 * s) as i32, r.y + r.h / 2, (13.0 * s) as i32, if selected { t.accent } else { t.text_dim });
                c.text(&obj.name, r.x + (56.0 * s) as i32, r.y, r.w - (64.0 * s) as i32, r.h, if selected { app.fonts.bold } else { app.fonts.body }, if dimmed { t.text_faint } else { t.text }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
            c.restore_dc(saved);
            let total = tab.doc.objects.len();
            let visible_rows = (list.h / row_h).max(1) as usize;
            if total > visible_rows {
                let frac = visible_rows as f32 / total as f32;
                let bar_h = ((list.h as f32) * frac).max(20.0) as i32;
                let max_scroll = (total as i32 * row_h - list.h).max(1);
                let bar_y = list.y + ((list.h - bar_h) as f32 * (app.outliner_scroll as f32 / max_scroll as f32)) as i32;
                c.fill(list.right() - 4, bar_y, 3, bar_h, t.border);
            }
            let hint = "Click to select · Shift-click to add · click the eye to hide";
            c.text(hint, content.x, list.bottom() + (6.0 * s) as i32, content.w, (24.0 * s) as i32, app.fonts.tiny, t.text_faint, DT_LEFT | DT_WORDBREAK);
        }
        1 => {
            // Materials
            section_heading(c, app, l, t, "Materials", content.y, Some("click to apply"));
            let selected_material = if tab.selection.len() == 1 {
                tab.doc.object(tab.selection[0]).map(|o| tab.doc.effective_material_id(o))
            } else {
                None
            };
            let saved = c.save_dc();
            c.clip(l.right.x, l.right.y, l.right.w, l.right.h);
            for (mid, cell, sw) in material_cells(app, l) {
                if cell.y > content.bottom() {
                    continue;
                }
                let Some(m) = tab.doc.materials.iter().find(|m| m.id == mid) else { continue };
                let is_active = selected_material == Some(Some(mid));
                let col = win32::rgb((m.color[0] * 255.0) as u8, (m.color[1] * 255.0) as u8, (m.color[2] * 255.0) as u8);
                c.round_rect(sw.x, sw.y, sw.w, sw.h, 5, col, Some(if is_active { t.accent } else { t.border }));
                if m.opacity < 0.99 {
                    // Glass marker: small diagonal highlight.
                    c.line(sw.x + sw.w - 10, sw.y + 6, sw.x + sw.w - 6, sw.y + 2, 1, win32::rgb(255, 255, 255));
                }
                if is_active {
                    c.frame(sw.x - 2, sw.y - 2, sw.w + 4, sw.h + 4, t.accent);
                }
                c.text(&m.name, cell.x, sw.bottom() + (2.0 * s) as i32, cell.w, (24.0 * s) as i32, app.fonts.tiny, if is_active { t.text } else { t.text_dim }, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
            c.restore_dc(saved);
            let hint_y = content.y + (((tab.doc.materials.len() + 3) / 4) as i32) * (76.0 * s) as i32 + (8.0 * s) as i32;
            if hint_y < content.bottom() - (20.0 * s) as i32 {
                c.text("Materials are assigned per object. Select an object, then click a swatch.", content.x, hint_y, content.w, (40.0 * s) as i32, app.fonts.tiny, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
        }
        2 => {
            // Tags
            section_heading(c, app, l, t, "Tag visibility", content.y, Some(&format!("{} tags", tab.doc.tags.len())));
            for (tid, r) in tag_rows(app, l) {
                let Some(tag) = tab.doc.tag(tid) else { continue };
                let hover = app.hover_tag == Some(tid);
                if hover {
                    c.fill(r.x - (4.0 * s) as i32, r.y, r.w + (8.0 * s) as i32, r.h, t.hover);
                }
                let gx = r.x + (12.0 * s) as i32;
                draw_glyph(c, if tag.visible { Glyph::Eye } else { Glyph::EyeOff }, gx, r.y + r.h / 2, (14.0 * s) as i32, if tag.visible { t.text_dim } else { t.text_faint });
                let col = win32::rgb((tag.color[0] * 255.0) as u8, (tag.color[1] * 255.0) as u8, (tag.color[2] * 255.0) as u8);
                c.ellipse(r.x + (38.0 * s) as i32, r.y + r.h / 2, (5.0 * s) as i32, (5.0 * s) as i32, col, None);
                c.text(&tag.name, r.x + (54.0 * s) as i32, r.y, r.w - (110.0 * s) as i32, r.h, app.fonts.body, if tag.visible { t.text } else { t.text_faint }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                let count = tab.doc.objects.iter().filter(|o| o.tag_id == tid).count();
                c.text(&format!("{count}"), r.x + r.w - (50.0 * s) as i32, r.y, (46.0 * s) as i32, r.h, app.fonts.small, t.text_faint, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
                c.fill(r.x, r.bottom() - 1, r.w, 1, t.border_soft);
            }
            let y = content.y + tab.doc.tags.len() as i32 * (34.0 * s) as i32 + (8.0 * s) as i32;
            c.text("Tags group objects for visibility. Click a row to toggle its tag; scenes remember hidden tags.", content.x, y, content.w, (50.0 * s) as i32, app.fonts.tiny, t.text_faint, DT_LEFT | DT_WORDBREAK);
        }
        3 => {
            // Scenes
            section_heading(c, app, l, t, "Scenes", content.y, Some("saved views"));
            let btn = Rect::new(content.x, content.y + (26.0 * s) as i32, content.w, (30.0 * s) as i32);
            draw_flat_button(c, app, btn, "+  Save current view as scene", true, false, false, t, app.fonts.small);
            let rows = scene_rows(app, l);
            for (sid, r) in rows.iter() {
                let (sid, r) = (*sid, *r);
                let Some(sc) = tab.doc.scenes.iter().find(|s| s.id == sid) else { continue };
                c.round_rect(r.x, r.y + 2, r.w, r.h - 4, 5, t.raised, Some(t.border));
                draw_glyph(c, Glyph::Camera, r.x + (18.0 * s) as i32, r.y + r.h / 2, (14.0 * s) as i32, t.accent);
                c.text(&sc.name, r.x + (34.0 * s) as i32, r.y, r.w - (70.0 * s) as i32, r.h, app.fonts.body, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                draw_glyph(c, Glyph::Close, r.right() - (18.0 * s) as i32, r.y + r.h / 2, (11.0 * s) as i32, t.text_faint);
            }
            if rows.is_empty() {
                let y = content.y + (72.0 * s) as i32;
                c.text("No scenes yet. Frame a view you like, then save it here to return to its camera and tag visibility later.", content.x, y, content.w, (60.0 * s) as i32, app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
        }
        _ => {
            // Entity info
            let sel = &tab.selection;
            if sel.is_empty() {
                section_heading(c, app, l, t, "Entity info", content.y, None);
                c.text("Nothing selected", content.x, content.y + (40.0 * s) as i32, content.w, (24.0 * s) as i32, app.fonts.bold, t.text_dim, DT_LEFT | DT_SINGLELINE);
                c.text("Pick an object in the viewport or the Outliner to see its geometry, material and tag details.", content.x, content.y + (66.0 * s) as i32, content.w, (70.0 * s) as i32, app.fonts.small, t.text_faint, DT_LEFT | DT_WORDBREAK);
            } else if sel.len() == 1 {
                let Some(obj) = tab.doc.object(sel[0]) else {
                    return;
                };
                section_heading(c, app, l, t, &obj.name, content.y, None);
                let mesh = tab.doc.def_mesh(obj);
                let rep = mesh.map(|m| m.report());
                let kind = match obj.kind {
                    ObjKind::Group => "Group",
                    ObjKind::Component { .. } => "Component instance",
                };
                let rows: Vec<(&str, String)> = vec![
                    ("Type", kind.to_string()),
                    ("Material", tab.doc.material(tab.doc.effective_material_id(obj)).name.clone()),
                    ("Tag", tab.doc.tag(obj.tag_id).map(|tg| tg.name.clone()).unwrap_or_else(|| "Untagged".into())),
                    ("Visible", if obj.visible { "yes".into() } else { "hidden".into() }),
                    ("Vertices", rep.as_ref().map(|r| r.vertices.to_string()).unwrap_or("-".into())),
                    ("Faces", rep.as_ref().map(|r| r.faces.to_string()).unwrap_or("-".into())),
                    ("Edges", rep.as_ref().map(|r| r.edges.to_string()).unwrap_or("-".into())),
                    ("Triangles", rep.as_ref().map(|r| r.triangles.to_string()).unwrap_or("-".into())),
                    ("Watertight", rep.as_ref().map(|r| if r.watertight { "yes" } else { "no" }).unwrap_or("-").into()),
                    ("Volume", rep.as_ref().map(|r| format!("{:.3}", r.volume.abs())).unwrap_or("-".into())),
                ];
                let row_h = (22.0 * s) as i32;
                let mut y = content.y + (28.0 * s) as i32;
                for (label, value) in rows {
                    if y + row_h > info_buttons(app, l)[0].rect.y - 4 {
                        break;
                    }
                    c.text(label, content.x, y, ((content.w as f32) * 0.42) as i32, row_h, app.fonts.small, t.text_faint, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    c.text(&value, content.x + ((content.w as f32) * 0.42) as i32, y, ((content.w as f32) * 0.58) as i32, row_h, app.fonts.body, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    y += row_h;
                }
            } else {
                section_heading(c, app, l, t, &format!("{} objects selected", sel.len()), content.y, None);
                let mut faces = 0usize;
                let mut verts = 0usize;
                for id in sel {
                    if let Some(o) = tab.doc.object(*id) {
                        if let Some(m) = tab.doc.def_mesh(o) {
                            faces += m.faces.len();
                            verts += m.vertices.len();
                        }
                    }
                }
                let mut y = content.y + (30.0 * s) as i32;
                for (label, value) in [("Total faces", faces.to_string()), ("Total vertices", verts.to_string())] {
                    c.text(label, content.x, y, content.w / 2, (22.0 * s) as i32, app.fonts.small, t.text_faint, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    c.text(&value, content.x + content.w / 2, y, content.w / 2, (22.0 * s) as i32, app.fonts.body, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    y += (22.0 * s) as i32;
                }
                c.text("Use the buttons below to duplicate, repair or delete the whole selection.", content.x, y + (8.0 * s) as i32, content.w, (44.0 * s) as i32, app.fonts.tiny, t.text_faint, DT_LEFT | DT_WORDBREAK);
            }
            for b in info_buttons(app, l) {
                let danger = b.id == cmd::DELETE;
                draw_flat_button(c, app, b.rect, &b.label, b.enabled, b.id == cmd::DELETE, danger, t, app.fonts.small);
            }
        }
    }
}

pub fn paint_viewport_error(c: &Canvas, vp: &Rect, message: &str) {
    let t = Theme::dark();
    c.fill(vp.x, vp.y, vp.w, vp.h, win32::rgb(30, 32, 35));
    c.text("GPU viewport unavailable", vp.x + 20, vp.y + vp.h / 2 - 30, vp.w - 40, 28, std::ptr::null_mut(), t.danger, DT_CENTER | DT_SINGLELINE);
    c.text(message, vp.x + 20, vp.y + vp.h / 2, vp.w - 40, 80, std::ptr::null_mut(), t.text_dim, DT_CENTER | DT_WORDBREAK);
}

/// Lightweight text painting used by secondary windows (no fonts handle aside
/// from the ones passed in).
pub fn paint_secondary_shell(c: &Canvas, t: &Theme, title: &str, subtitle: &str, fonts: &Fonts) {
    c.fill(0, 0, c.w, c.h, t.bg);
    c.fill(0, 0, c.w, (52.0 * c.scale) as i32, t.panel);
    c.fill(0, (52.0 * c.scale) as i32, c.w, 1, t.border);
    c.text(title, (18.0 * c.scale) as i32, (6.0 * c.scale) as i32, c.w - 36, (26.0 * c.scale) as i32, fonts.title, t.text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    c.text(subtitle, (18.0 * c.scale) as i32, (27.0 * c.scale) as i32, c.w - 36, (18.0 * c.scale) as i32, fonts.small, t.text_dim, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
}
