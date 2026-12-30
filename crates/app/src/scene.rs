//! Scene construction for the renderer, CPU picking and offscreen screenshots.

use ca_geometry::{Mat4, Vec3};
use ca_renderer::{DrawItem, RenderOptions, SceneFrame};
use ca_viewport::Camera;
use crate::{App, DocTab};
use crate::ui;
use crate::win32::{self, Canvas};

#[derive(Clone, Debug)]
pub struct ViewState {
    pub wireframe: bool,
    pub hidden_line: bool,
    pub xray: bool,
    pub shadows: bool,
    pub section: bool,
    pub section_offset: f32,
    pub show_grid: bool,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            wireframe: false,
            hidden_line: false,
            xray: false,
            shadows: true,
            section: false,
            section_offset: 1.5,
            show_grid: true,
        }
    }
}

impl ViewState {
    pub fn options(&self, dark: bool) -> RenderOptions {
        let mut o = RenderOptions::default();
        o.wireframe = self.wireframe;
        o.hidden_line = self.hidden_line;
        o.xray = self.xray;
        o.shadows = self.shadows;
        o.show_grid = self.show_grid;
        o.section = if self.section {
            let n = Vec3::new(1.0, 0.0, 0.0);
            Some([n.x, n.y, n.z, self.section_offset])
        } else {
            None
        };
        o.apply_theme(!dark);
        o
    }
}

fn ground_item(ground_color: [f32; 3]) -> DrawItem {
    let s = 160.0f32;
    let verts: Vec<f32> = vec![
        -s, 0.0, -s, 0.0, 1.0, 0.0, -s, 0.0, s, 0.0, 1.0, 0.0, s, 0.0, s, 0.0, 1.0, 0.0, s, 0.0,
        -s, 0.0, 1.0, 0.0,
    ];
    DrawItem {
        id: 0,
        vertices: verts,
        indices: vec![0, 1, 2, 0, 2, 3],
        edge_positions: Vec::new(),
        model: Mat4::translation(Vec3::new(0.0, -0.004, 0.0)),
        color: [ground_color[0], ground_color[1], ground_color[2], 1.0],
        selected: false,
        visible: true,
        is_ground: true,
        bounds: None,
    }
}

pub fn build_scene(tab: &DocTab, view: &ViewState, dark: bool) -> SceneFrame {
    let opts = view.options(dark);
    let mut items: Vec<DrawItem> = Vec::with_capacity(tab.doc.objects.len() + 1);
    items.push(ground_item(opts.ground));
    for obj in &tab.doc.objects {
        if !obj.visible || !tab.doc.tag_visible(obj.tag_id) {
            continue;
        }
        let Some(mesh) = tab.doc.def_mesh(obj) else { continue };
        if mesh.is_empty() {
            continue;
        }
        let (verts, indices) = mesh.render_vertices();
        let mut edges: Vec<[f32; 3]> = Vec::new();
        for (a, b) in mesh.edge_segments() {
            edges.push([a.x, a.y, a.z]);
            edges.push([b.x, b.y, b.z]);
        }
        let mat = tab.doc.material(tab.doc.effective_material_id(obj));
        let color = [mat.color[0], mat.color[1], mat.color[2], mat.opacity.clamp(0.1, 1.0)];
        items.push(DrawItem {
            id: obj.id,
            vertices: verts,
            indices,
            edge_positions: edges,
            model: obj.transform,
            color,
            selected: tab.selection.contains(&obj.id),
            visible: true,
            is_ground: false,
            bounds: mesh.bounds(),
        });
    }
    SceneFrame {
        items,
        camera: Camera::new(tab.camera.state),
        options: opts,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PickHit {
    pub obj_id: u32,
    pub face: usize,
    pub point: Vec3,
    pub t: f32,
}

/// CPU ray cast against all visible objects in the active document.
pub fn pick(tab: &DocTab, px: f32, py: f32, w: f32, h: f32) -> Option<PickHit> {
    let cam = Camera::new(tab.camera.state);
    let (origin, dir) = cam.ray_from_pixel(px, py, w, h);
    let mut best: Option<PickHit> = None;
    for obj in &tab.doc.objects {
        if !obj.visible || !tab.doc.tag_visible(obj.tag_id) || obj.locked {
            continue;
        }
        let Some(mesh) = tab.doc.def_mesh(obj) else { continue };
        let inv = obj.transform.inverse();
        let o_local = inv.transform_point(origin);
        let d_local = inv.transform_vector(dir).normalized();
        if let Some(hit) = mesh.raycast(o_local, d_local) {
            if best.map_or(true, |b| hit.t < b.t) {
                best = Some(PickHit {
                    obj_id: obj.id,
                    face: hit.face,
                    point: obj.transform.transform_point(hit.point),
                    t: hit.t,
                });
            }
        }
    }
    best
}

// ---------------------------------------------------------------------------
// Offscreen buffers and PNG output
// ---------------------------------------------------------------------------

pub fn save_bgra_png(pixels: &[u8], w: u32, h: u32, path: &str) -> Result<(), String> {
    if pixels.len() < (w * h * 4) as usize {
        return Err("screenshot buffer is smaller than expected".into());
    }
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for px in pixels.chunks_exact(4) {
        rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    let file = std::fs::File::create(path).map_err(|e| format!("could not create {path}: {e}"))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    Ok(())
}

/// Create a 32-bit top-down DIB, let `draw` paint into it through GDI and
/// return the BGRA pixels.
pub fn with_dib<F: FnOnce(&Canvas)>(w: i32, h: i32, scale: f32, draw: F) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Graphics::Gdi::*;
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return Err("could not create memory DC".into());
        }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return Err("could not create DIB section".into());
        }
        let old = SelectObject(dc, bmp as HGDIOBJ);
        let canvas = Canvas::new(dc, w, h, scale);
        draw(&canvas);
        GdiFlush();
        let mut out = vec![0u8; (w * h * 4) as usize];
        std::ptr::copy_nonoverlapping(bits as *const u8, out.as_mut_ptr(), out.len());
        SelectObject(dc, old);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(dc);
        Ok(out)
    }
}

pub fn composite_bgra(dst: &mut [u8], dst_w: i32, dst_h: i32, src: &[u8], src_w: i32, src_h: i32, x: i32, y: i32) {
    for row in 0..src_h {
        let dy = y + row;
        if dy < 0 || dy >= dst_h {
            continue;
        }
        for col in 0..src_w {
            let dx = x + col;
            if dx < 0 || dx >= dst_w {
                continue;
            }
            let si = ((row * src_w + col) * 4) as usize;
            let di = ((dy * dst_w + dx) * 4) as usize;
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
}

/// Render the active viewport offscreen at the requested pixel size.
pub fn render_viewport_offscreen(app: &mut App, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let (frame, _camera_state) = {
        let tab = app.tab();
        (build_scene(tab, &app.view, app.theme.dark), tab.camera.state)
    };
    match app.renderer.as_mut() {
        Some(r) => {
            let t0 = std::time::Instant::now();
            let res = r.render_offscreen(&frame, width.max(1), height.max(1));
            app.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
            res
        }
        None => Err(app
            .gpu_error
            .clone()
            .unwrap_or_else(|| "GPU renderer unavailable".into())),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum ScreenshotPanel {
    Main,
    Workbench,
    RubyConsole,
    Extensions,
}

/// Render a full window (native UI + GPU viewport) into a PNG at any size.
pub fn take_screenshot(app: &mut App, panel: ScreenshotPanel, w: i32, h: i32, path: &str) -> Result<(), String> {
    match panel {
        ScreenshotPanel::Main => {
            let scale = app.dpi_scale;
            let layout = ui::compute_layout(app, w, h);
            let pixels = with_dib(w, h, scale, |c| ui::paint_main(app, c))?;
            let vp = layout.viewport;
            let pixels = if vp.w > 2 && vp.h > 2 {
                match render_viewport_offscreen(app, vp.w as u32, vp.h as u32) {
                    Ok(vpix) => {
                        let mut p = pixels;
                        composite_bgra(&mut p, w, h, &vpix, vp.w, vp.h, vp.x, vp.y);
                        p
                    }
                    Err(e) => with_dib(w, h, scale, |c| {
                        ui::paint_viewport_error(c, &vp, &e);
                    })?,
                }
            } else {
                pixels
            };
            save_bgra_png(&pixels, w as u32, h as u32, path)
        }
        ScreenshotPanel::Workbench => {
            let scale = app.dpi_scale;
            app.wb.nav = app.wb.nav.min(6);
            let pixels = with_dib(w, h, scale, |c| crate::panels::paint_workbench(app, c, w, h))?;
            save_bgra_png(&pixels, w as u32, h as u32, path)
        }
        ScreenshotPanel::RubyConsole => {
            let scale = app.dpi_scale;
            let pixels = with_dib(w, h, scale, |c| crate::panels::paint_ruby_console(app, c, w, h))?;
            save_bgra_png(&pixels, w as u32, h as u32, path)
        }
        ScreenshotPanel::Extensions => {
            let scale = app.dpi_scale;
            let pixels = with_dib(w, h, scale, |c| crate::panels::paint_extensions(app, c, w, h))?;
            save_bgra_png(&pixels, w as u32, h as u32, path)
        }
    }
}

pub fn format_bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0))
    }
}
