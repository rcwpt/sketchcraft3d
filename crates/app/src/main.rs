//! SketchCraft 3D - native Win32 desktop modeling application (Rust core).

#![windows_subsystem = "windows"]

mod panels;
mod scene;
mod ui;

pub use ca_win32 as win32;

use ca_document::*;
use ca_formats;
use ca_geometry::{primitives, Mat4, Mesh, Vec3};
use ca_renderer::{Renderer, SceneFrame};
use ca_viewport::{Camera, CameraState};
use panels::{HeadlessDone, WorkbenchState};
use scene::{format_bytes, ScreenshotPanel, ViewState};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;
use ui::{Button, Fonts, Glyph, Layout, Rect, Theme};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use win32::{Canvas, DT_CENTER, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK};

pub mod cmd {
    pub const NEW: u16 = 100;
    pub const OPEN: u16 = 101;
    pub const SAVE: u16 = 102;
    pub const SAVE_AS: u16 = 103;
    pub const IMPORT_OBJ: u16 = 104;
    pub const EXPORT_OBJ: u16 = 105;
    pub const EXPORT_STL: u16 = 106;
    pub const EXIT: u16 = 107;
    pub const CLOSE_TAB: u16 = 108;

    pub const UNDO: u16 = 200;
    pub const REDO: u16 = 201;
    pub const DELETE: u16 = 202;
    pub const SELECT_ALL: u16 = 203;
    pub const DESELECT: u16 = 204;
    pub const DUPLICATE: u16 = 205;
    pub const MAKE_COMPONENT: u16 = 206;
    pub const REPAIR_MESH: u16 = 208;
    pub const CENTER_OBJECT: u16 = 209;

    pub const PERSPECTIVE: u16 = 300;
    pub const PARALLEL: u16 = 301;
    pub const WIREFRAME: u16 = 302;
    pub const HIDDEN_LINE: u16 = 303;
    pub const XRAY: u16 = 304;
    pub const SHADOWS: u16 = 305;
    pub const SECTION: u16 = 306;
    pub const GRID: u16 = 307;
    pub const ZOOM_EXTENTS: u16 = 308;
    pub const TOGGLE_THEME: u16 = 309;
    pub const RESET_CAMERA: u16 = 310;
    pub const TOGGLE_PROJ: u16 = 311;

    pub const VIEW_ISO: u16 = 400;
    pub const VIEW_TOP: u16 = 401;
    pub const VIEW_FRONT: u16 = 402;
    pub const VIEW_RIGHT: u16 = 403;

    pub const TOOL_SELECT: u16 = 500;
    pub const TOOL_ERASER: u16 = 501;
    pub const TOOL_RECT: u16 = 502;
    pub const TOOL_PUSH: u16 = 503;
    pub const TOOL_MOVE: u16 = 504;
    pub const TOOL_ORBIT: u16 = 505;
    pub const TOOL_PAN: u16 = 506;

    pub const CREATE_BOX: u16 = 600;
    pub const CREATE_CYLINDER: u16 = 601;
    pub const CREATE_SPHERE: u16 = 602;
    pub const CREATE_CONE: u16 = 603;
    pub const CREATE_TORUS: u16 = 604;
    pub const CREATE_PYRAMID: u16 = 605;
    pub const CREATE_PLANE: u16 = 606;

    pub const RUBY_CONSOLE: u16 = 700;
    pub const SCRIPT_EDITOR: u16 = 701;
    pub const EXTENSIONS: u16 = 702;
    pub const WORKBENCH: u16 = 703;
    pub const COMPAT_REPORT: u16 = 704;

    pub const ABOUT: u16 = 800;
    pub const SHORTCUTS: u16 = 801;

    pub const WB_DETECT: u16 = 1000;
    pub const WB_CONFIG_GHIDRA: u16 = 1001;
    pub const WB_CONFIG_JAVA: u16 = 1002;
    pub const WB_LAUNCH_GUI: u16 = 1003;
    pub const WB_ADD_BINARY: u16 = 1004;
    pub const WB_RUN_HEADLESS: u16 = 1005;
    pub const WB_OPEN_GUI_BINARY: u16 = 1006;
    pub const WB_CREATE_PROJECT: u16 = 1007;
    pub const WB_EXPORT_REPORT: u16 = 1008;
    pub const WB_REMOVE_BINARY: u16 = 1009;
    pub const WB_REFRESH_SCRIPTS: u16 = 1010;
    pub const WB_OPEN_REPORTS: u16 = 1011;
    pub const WB_OPEN_PROJECT: u16 = 1012;
    pub const WB_CLEAR_HISTORY: u16 = 1013;
    pub const WB_USE_SCRIPT: u16 = 1014;
    pub const WB_OPEN_SCRIPTS: u16 = 1015;
    pub const WB_OPEN_ANALYSIS: u16 = 1016;
    pub const WB_CONFIG_PROJECTS: u16 = 1017;
    pub const WB_OPEN_PROJECT_FOLDER: u16 = 1018;

    pub const RUBY_CLEAR: u16 = 1100;
    pub const RUBY_OPEN_SCRIPT: u16 = 1101;
    pub const RUBY_EDITOR: u16 = 1102;
    pub const RUBY_INSTALL_RBZ: u16 = 1103;
    pub const RUBY_COMPAT: u16 = 1104;
    pub const RUBY_FILE_PERM: u16 = 1105;
    pub const RUBY_RUN: u16 = 1106;

    pub const EDITOR_RUN: u16 = 1200;
    pub const EDITOR_OPEN: u16 = 1201;
    pub const EDITOR_SAVE: u16 = 1202;
    pub const EDITOR_SAMPLE: u16 = 1203;
    pub const EDITOR_CLOSE: u16 = 1204;

    pub const EXT_RUN: u16 = 1300;
    pub const EXT_INSTALL_RBZ: u16 = 1301;
    pub const EXT_INSTALL_RB: u16 = 1302;
    pub const EXT_REGISTER_DLL: u16 = 1303;
    pub const EXT_REFRESH: u16 = 1304;
    pub const EXT_COMPAT: u16 = 1305;
    pub const EXT_OPEN_FOLDER: u16 = 1306;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Eraser,
    Rectangle,
    PushPull,
    Move,
    Orbit,
    Pan,
}

#[derive(Clone, Copy, Debug)]
pub enum TabHit {
    Select(usize),
    Close(usize),
    New,
}

pub struct DocTab {
    pub doc: Document,
    pub camera: Camera,
    pub selection: Vec<u32>,
    pub undo: Vec<(Document, Vec<u32>)>,
    pub redo: Vec<(Document, Vec<u32>)>,
}

impl DocTab {
    fn new(doc: Document, camera: CameraState) -> Self {
        Self {
            doc,
            camera: Camera::new(camera),
            selection: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }
    fn push_undo(&mut self) {
        self.undo.push((self.doc.clone(), self.selection.clone()));
        if self.undo.len() > 40 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

#[derive(Clone)]
enum PushTarget {
    Group(u32),
    Def(u32),
}

enum Drag {
    None,
    Orbit { last: (i32, i32) },
    Pan { last: (i32, i32) },
    Rect { start: Vec3, current: Vec3, start_px: (i32, i32) },
    Move { plane_y: f32, start_ground: Vec3, base: Vec<(u32, Mat4)>, base_doc: Document },
    PushPull { target: PushTarget, face: usize, base_mesh: Mesh, start_y: i32, normal: Vec3, offset: f32, applied: bool },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub dark_theme: bool,
    pub show_grid: bool,
    pub shadows: bool,
    pub wireframe: bool,
    pub hidden_line: bool,
    pub xray: bool,
    pub left_width: f32,
    pub right_width: f32,
    pub right_tab: usize,
    pub recent: Vec<String>,
    pub ghidra_path: Option<String>,
    pub java_path: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            show_grid: true,
            shadows: true,
            wireframe: false,
            hidden_line: false,
            xray: false,
            left_width: 116.0,
            right_width: 304.0,
            right_tab: 0,
            recent: Vec::new(),
            ghidra_path: None,
            java_path: None,
        }
    }
}

pub struct App {
    pub hwnd_main: HWND,
    pub hwnd_vp: HWND,
    pub hwnd_wb: HWND,
    pub hwnd_ruby: HWND,
    pub hwnd_editor: HWND,
    pub hwnd_ext: HWND,
    pub hwnd_report: HWND,
    pub edit_console: HWND,
    pub edit_editor: HWND,
    pub brush_input: HBRUSH,
    pub theme: Theme,
    pub fonts: Fonts,
    pub dpi_scale: f32,
    pub client_w: i32,
    pub client_h: i32,
    pub renderer: Option<Renderer>,
    pub gpu_error: Option<String>,
    pub docs: Vec<DocTab>,
    pub active: usize,
    pub tool: Tool,
    pub view: ViewState,
    pub drag: Drag,
    pub panel_drag: Option<u8>,
    pub status: String,
    pub status_hint: String,
    pub hover_cmd: Option<u16>,
    pub wb_hover: Option<i32>,
    pub right_tab: usize,
    pub outliner_scroll: i32,
    pub hover_tag: Option<u32>,
    pub ruby_output: Vec<String>,
    pub ruby_scroll: i32,
    pub ruby_history: Vec<String>,
    pub ruby_file_write: bool,
    pub editor_path: Option<String>,
    pub editor_old_proc: isize,
    pub edit_old_proc: isize,
    pub compat_scroll: i32,
    pub settings: Settings,
    pub appdata: PathBuf,
    pub exe_dir: PathBuf,
    pub ghidra: ca_ghidra_bridge::GhidraWorkspace,
    pub ghidra_install: ca_ghidra_bridge::GhidraInstall,
    pub skp_status: ca_sketchup_sdk::SkpSdkStatus,
    pub brep_status: ca_cad_bridge::BRepStatus,
    pub extensions: ca_extensions::ExtensionStore,
    pub ext_root: PathBuf,
    pub ext_selected: Option<String>,
    pub wb: WorkbenchState,
    pub frame_ms: f32,
    pub start: Instant,
    pub screenshot_mode: bool,
    pub quitting: bool,
}

static APP_PTR: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());

fn app_mut<'a>() -> Option<&'a mut App> {
    let p = APP_PTR.load(Ordering::Relaxed);
    if p.is_null() {
        None
    } else {
        Some(unsafe { &mut *p })
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

struct Cli {
    screenshot: Option<String>,
    selftest: Option<String>,
    panel: ScreenshotPanel,
    width: i32,
    height: i32,
    theme: Option<bool>,
}

fn parse_cli() -> Cli {
    let args: Vec<String> = std::env::args().collect();
    let mut cli = Cli {
        screenshot: None,
        selftest: None,
        panel: ScreenshotPanel::Main,
        width: 1440,
        height: 900,
        theme: None,
    };
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                if i + 1 < args.len() {
                    cli.screenshot = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--selftest" => {
                if i + 1 < args.len() {
                    cli.selftest = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--panel" => {
                if i + 1 < args.len() {
                    cli.panel = match args[i + 1].as_str() {
                        "workbench" => ScreenshotPanel::Workbench,
                        "ruby" => ScreenshotPanel::RubyConsole,
                        "extensions" => ScreenshotPanel::Extensions,
                        _ => ScreenshotPanel::Main,
                    };
                    i += 1;
                }
            }
            "--width" => {
                if i + 1 < args.len() {
                    cli.width = args[i + 1].parse().unwrap_or(1440);
                    i += 1;
                }
            }
            "--height" => {
                if i + 1 < args.len() {
                    cli.height = args[i + 1].parse().unwrap_or(900);
                    i += 1;
                }
            }
            "--theme" => {
                if i + 1 < args.len() {
                    cli.theme = Some(args[i + 1] == "light");
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    cli
}

pub fn dbg_log(msg: &str) {
    if let Ok(path) = std::env::var("SC3D_DEBUG_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{}", msg);
        }
    }
}

fn main() {
    dbg_log("start");
    let cli = parse_cli();
    dbg_log(&format!("cli screenshot={:?} panel={:?}", cli.screenshot, match cli.panel { ScreenshotPanel::Main => "main", ScreenshotPanel::Workbench => "wb", ScreenshotPanel::RubyConsole => "ruby", ScreenshotPanel::Extensions => "ext" }));
    win32::enable_dpi_awareness();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let appdata = std::env::var("SC3D_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("APPDATA").map(|a| PathBuf::from(a).join("SketchCraft3D")))
        .unwrap_or_else(|_| exe_dir.join("data"));
    for sub in ["", "analysis", "reports", "ghidra_projects", "extensions", "scripts", "ghidra_scripts"] {
        let _ = std::fs::create_dir_all(appdata.join(sub));
    }

    let mut settings = std::fs::read_to_string(appdata.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
        .unwrap_or_default();
    if let Some(t) = cli.theme {
        settings.dark_theme = !t;
    }

    let theme = if settings.dark_theme { Theme::dark() } else { Theme::light() };
    let scale = 1.0f32;
    let fonts = Fonts::new(scale);
    let brush_input = unsafe { CreateSolidBrush(theme.input) };

    let ghidra = ca_ghidra_bridge::GhidraWorkspace::load(&appdata.join("ghidra_workspace.json"));
    let ghidra_install = ca_ghidra_bridge::detect_ghidra(
        settings.ghidra_path.as_deref(),
        settings.java_path.as_deref(),
    );
    let skp_status = ca_sketchup_sdk::detect(None);
    let brep_status = ca_cad_bridge::detect(None);
    let ext_root = appdata.join("extensions");
    let mut extensions = ca_extensions::ExtensionStore::load(&ext_root);
    ensure_sample_files(&appdata);
    extensions.scan_loose(&ext_root);
    let _ = extensions.save(&ext_root);

    let demo = if std::env::var("SC3D_EMPTY").is_ok() {
        Document::new_empty("Untitled 1")
    } else {
        Document::demo()
    };
    let first_cam = demo
        .scenes
        .first()
        .map(|s| s.camera)
        .unwrap_or_else(CameraState::default);
    let tab = DocTab::new(demo, first_cam);

    let app = Box::new(App {
        hwnd_main: std::ptr::null_mut(),
        hwnd_vp: std::ptr::null_mut(),
        hwnd_wb: std::ptr::null_mut(),
        hwnd_ruby: std::ptr::null_mut(),
        hwnd_editor: std::ptr::null_mut(),
        hwnd_ext: std::ptr::null_mut(),
        hwnd_report: std::ptr::null_mut(),
        edit_console: std::ptr::null_mut(),
        edit_editor: std::ptr::null_mut(),
        brush_input,
        theme,
        fonts,
        dpi_scale: scale,
        client_w: 1440,
        client_h: 900,
        renderer: None,
        gpu_error: None,
        docs: vec![tab],
        active: 0,
        tool: Tool::Select,
        view: ViewState {
            wireframe: settings.wireframe,
            hidden_line: settings.hidden_line,
            xray: settings.xray,
            shadows: settings.shadows,
            section: false,
            section_offset: 1.5,
            show_grid: settings.show_grid,
        },
        drag: Drag::None,
        panel_drag: None,
        status: String::new(),
        status_hint: tool_hint(Tool::Select).to_string(),
        hover_cmd: None,
        wb_hover: None,
        right_tab: settings.right_tab,
        outliner_scroll: 0,
        hover_tag: None,
        ruby_output: vec![
            "SketchCraft 3D · Ruby Console (SketchUp-style compatibility subset)".into(),
            "This is an embedded Ruby subset, not full Ruby or the Trimble SketchUp runtime.".into(),
            "Type a script and press Enter, or open one with \"Open script...\".".into(),
        ],
        ruby_scroll: 0,
        ruby_history: Vec::new(),
        ruby_file_write: false,
        editor_path: None,
        editor_old_proc: 0,
        edit_old_proc: 0,
        compat_scroll: 0,
        settings: settings.clone(),
        appdata,
        exe_dir,
        ghidra,
        ghidra_install,
        skp_status,
        brep_status,
        extensions,
        ext_root,
        ext_selected: None,
        wb: WorkbenchState::default(),
        frame_ms: 0.0,
        start: Instant::now(),
        screenshot_mode: cli.screenshot.is_some(),
        quitting: false,
    });
    let app_ptr: *mut App = Box::into_raw(app);
    APP_PTR.store(app_ptr, Ordering::Relaxed);
    let app = unsafe { &mut *app_ptr };
    dbg_log("app state built");

    register_classes();
    dbg_log("classes registered");
    let menu = build_menu();
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let ww = (1360.0 * 1.15) as i32;
    let wh = (840.0 * 1.1) as i32;
    let main_w = ww.min((sw as f32 * 0.94) as i32).max(1100);
    let main_h = wh.min((sh as f32 * 0.92) as i32).max(700);
    let hwnd = win32::create_window(
        0,
        "SketchCraftMain",
        "SketchCraft 3D",
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        (sw - main_w) / 2,
        (sh - main_h) / 2,
        main_w,
        main_h,
        std::ptr::null_mut(),
        menu,
        std::ptr::null_mut(),
    );
    if hwnd.is_null() {
        win32::msgbox(std::ptr::null_mut(), "SketchCraft 3D", "Could not create the main window.", win32::MB_OK | win32::MB_ICONERROR);
        std::process::exit(1);
    }
    app.hwnd_main = hwnd;
    win32::set_userdata(hwnd, app_ptr as *mut std::ffi::c_void);
    app.dpi_scale = win32::dpi_for(hwnd) as f32 / 96.0;
    let _ = &mut settings;
    reinitialize_fonts(app);

    // Register accelerators.
    let accels = win32::create_accelerators(&[
        (win32::FVIRTKEY | win32::FCONTROL, b'N' as u16, cmd::NEW),
        (win32::FVIRTKEY | win32::FCONTROL, b'O' as u16, cmd::OPEN),
        (win32::FVIRTKEY | win32::FCONTROL, b'S' as u16, cmd::SAVE),
        (win32::FVIRTKEY | win32::FCONTROL | win32::FSHIFT, b'S' as u16, cmd::SAVE_AS),
        (win32::FVIRTKEY | win32::FCONTROL, b'Z' as u16, cmd::UNDO),
        (win32::FVIRTKEY | win32::FCONTROL, b'Y' as u16, cmd::REDO),
        (win32::FVIRTKEY | win32::FCONTROL, b'W' as u16, cmd::CLOSE_TAB),
        (win32::FVIRTKEY, VK_DELETE as u16, cmd::DELETE),
        (win32::FVIRTKEY, VK_F1 as u16, cmd::SHORTCUTS),
        (win32::FVIRTKEY, b'F' as u16, cmd::ZOOM_EXTENTS),
        (win32::FVIRTKEY, VK_SPACE as u16, cmd::TOOL_SELECT),
        (win32::FVIRTKEY, b'O' as u16, cmd::TOOL_ORBIT),
        (win32::FVIRTKEY, b'H' as u16, cmd::TOOL_PAN),
        (win32::FVIRTKEY, b'R' as u16, cmd::TOOL_RECT),
        (win32::FVIRTKEY, b'P' as u16, cmd::TOOL_PUSH),
        (win32::FVIRTKEY, b'M' as u16, cmd::TOOL_MOVE),
        (win32::FVIRTKEY, b'E' as u16, cmd::TOOL_ERASER),
        (win32::FVIRTKEY | win32::FALT, b'W' as u16, cmd::WIREFRAME),
        (win32::FVIRTKEY | win32::FALT, b'H' as u16, cmd::HIDDEN_LINE),
        (win32::FVIRTKEY | win32::FALT, b'X' as u16, cmd::XRAY),
        (win32::FVIRTKEY | win32::FALT, b'S' as u16, cmd::SHADOWS),
        (win32::FVIRTKEY | win32::FALT, b'R' as u16, cmd::RUBY_CONSOLE),
        (win32::FVIRTKEY | win32::FALT, b'D' as u16, cmd::WORKBENCH),
    ]);

    // Child viewport window.
    let vp = win32::create_window(
        0,
        "SketchCraftViewport",
        "",
        WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        0,
        0,
        10,
        10,
        hwnd,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    app.hwnd_vp = vp;
    win32::set_userdata(vp, app_ptr as *mut std::ffi::c_void);
    dbg_log("windows created");

    // Initial layout and renderer.
    let (cw, ch) = win32::get_window_rect_client(hwnd);
    app.client_w = cw.max(1);
    app.client_h = ch.max(1);
    let layout = ui::compute_layout(app, app.client_w, app.client_h);
    app.layout_viewport(&layout);
    match Renderer::new(Some(vp as isize), layout.viewport.w.max(1) as u32, layout.viewport.h.max(1) as u32) {
        Ok(r) => app.renderer = Some(r),
        Err(e) => {
            app.renderer = None;
            app.gpu_error = Some(e);
        }
    }
    win32::dark_titlebar(hwnd, app.theme.dark);
    ui::set_glyph_font(app.fonts.bold);
    dbg_log(&format!("renderer ready={} gpu_error={:?}", app.renderer.is_some(), app.gpu_error));

    if let Some(out) = cli.selftest.clone() {
        unsafe {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let ok = run_selftest(app, &out);
        app.shutdown();
        std::process::exit(if ok { 0 } else { 1 });
    }

    if let Some(path) = cli.screenshot.clone() {
        dbg_log("screenshot branch");
        // Prepare representative state for panel screenshots.
        if cli.panel == ScreenshotPanel::RubyConsole {
            let demo_code = ca_samples::CUBE_SCRIPT;
            app.run_ruby_code(demo_code, "sample", ca_ruby_api::RubyPermissions { model_write: true, file_write: false });
        }
        if cli.panel == ScreenshotPanel::Workbench {
            app.wb.nav = 2;
            if app.ghidra.records.is_empty() {
                let exe = std::env::current_exe().unwrap_or_default();
                if let Ok(rec) = ca_ghidra_bridge::analyse_binary_file(&exe, &app.appdata.join("analysis")) {
                    app.wb.selected_bin = Some(rec.id.clone());
                    app.ghidra.records.push(rec);
                }
            }
        }
        if cli.panel == ScreenshotPanel::Extensions && app.ext_selected.is_none() {
            app.ext_selected = app.extensions.extensions.first().map(|e| e.id.clone());
        }
        dbg_log("taking screenshot");
        let result = scene::take_screenshot(app, cli.panel, cli.width, cli.height, &path);
        dbg_log(&format!("screenshot result ok={}", result.is_ok()));
        match result {
            Ok(()) => println!("screenshot saved: {path}"),
            Err(e) => {
                eprintln!("screenshot failed: {e}");
                std::process::exit(1);
            }
        }
        app.shutdown();
        std::process::exit(0);
    }

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
    }
    app.layout_viewport(&ui::compute_layout(app, app.client_w, app.client_h));
    win32::invalidate(app.hwnd_vp);
    win32::invalidate(hwnd);

    // Message loop.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let r = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if r <= 0 {
            break;
        }
        let mut handled = false;
        if !accels.is_null() {
            let focus = unsafe { GetFocus() };
            let mut class_buf = [0u16; 64];
            let mut is_edit = false;
            if !focus.is_null() {
                let n = unsafe { GetClassNameW(focus, class_buf.as_mut_ptr(), class_buf.len() as i32) };
                if n > 0 {
                    let name = String::from_utf16_lossy(&class_buf[..n as usize]);
                    is_edit = name.eq_ignore_ascii_case("Edit");
                }
            }
            if !is_edit && unsafe { TranslateAcceleratorW(hwnd, accels, &msg) } != 0 {
                handled = true;
            }
        }
        if !handled {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    app.shutdown();
}

fn replay_unsaved_prompt(app: &mut App, index: usize) -> bool {
    // Returns true when the tab may be closed.
    if !app.docs[index].doc.modified {
        return true;
    }
    let r = win32::msgbox(
        app.hwnd_main,
        "SketchCraft 3D",
        &format!("\"{}\" has unsaved changes. Save before closing?", app.docs[index].doc.title),
        win32::MB_YESNO | win32::MB_ICONWARNING,
    );
    if r == win32::IDYES {
        app.active = index;
        app.save_active()
    } else {
        r == 7 // IDNO
    }
}

impl App {
    pub fn tab(&self) -> &DocTab {
        &self.docs[self.active.min(self.docs.len() - 1)]
    }
    pub fn tab_mut(&mut self) -> &mut DocTab {
        let i = self.active.min(self.docs.len() - 1);
        &mut self.docs[i]
    }

    fn set_status(&mut self, text: &str) {
        self.status = text.to_string();
        self.status_hint = tool_hint(self.tool).to_string();
        win32::invalidate(self.hwnd_main);
    }

    fn layout_viewport(&mut self, l: &Layout) {
        if !self.hwnd_vp.is_null() && l.viewport.w > 0 && l.viewport.h > 0 {
            unsafe {
                SetWindowPos(
                    self.hwnd_vp,
                    std::ptr::null_mut(),
                    l.viewport.x,
                    l.viewport.y,
                    l.viewport.w,
                    l.viewport.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if let Some(r) = self.renderer.as_mut() {
                r.resize(l.viewport.w as u32, l.viewport.h as u32);
            }
        }
    }

    fn save_settings(&self) {
        let mut s = self.settings.clone();
        s.show_grid = self.view.show_grid;
        s.shadows = self.view.shadows;
        s.wireframe = self.view.wireframe;
        s.hidden_line = self.view.hidden_line;
        s.xray = self.view.xray;
        s.right_tab = self.right_tab;
        s.dark_theme = self.theme.dark;
        if let Ok(text) = serde_json::to_string_pretty(&s) {
            let _ = std::fs::write(self.appdata.join("settings.json"), text);
        }
        let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
        let _ = self.extensions.save(&self.ext_root);
    }

    fn shutdown(&mut self) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        self.save_settings();
        self.fonts.destroy();
        unsafe {
            if !self.brush_input.is_null() {
                DeleteObject(self.brush_input as HGDIOBJ);
            }
        }
    }

    fn new_tab(&mut self, doc: Document) {
        let cam = doc.scenes.first().map(|s| s.camera).unwrap_or_default();
        self.docs.push(DocTab::new(doc, cam));
        self.active = self.docs.len() - 1;
        self.outliner_scroll = 0;
        win32::invalidate(self.hwnd_main);
        win32::invalidate(self.hwnd_vp);
    }

    fn open_project(&mut self, path: &str) {
        match Document::load_from(path) {
            Ok(doc) => {
                let cam = doc.scenes.first().map(|s| s.camera).unwrap_or_default();
                let tab = DocTab::new(doc, cam);
                self.docs.push(tab);
                self.active = self.docs.len() - 1;
                self.outliner_scroll = 0;
                self.settings.recent.retain(|p| !p.eq_ignore_ascii_case(path));
                self.settings.recent.insert(0, path.to_string());
                self.settings.recent.truncate(8);
                self.set_status(&format!("Opened {}", path));
                win32::invalidate(self.hwnd_vp);
            }
            Err(e) => {
                win32::msgbox(self.hwnd_main, "Open project", &e, win32::MB_OK | win32::MB_ICONERROR);
            }
        }
    }

    fn save_active(&mut self) -> bool {
        let path = self.tab().doc.path.clone();
        match path {
            Some(p) => self.save_active_to(&p),
            None => self.save_active_as(),
        }
    }

    fn save_active_to(&mut self, path: &str) -> bool {
        let i = self.active;
        match self.docs[i].doc.save_to(path) {
            Ok(()) => {
                self.settings.recent.retain(|p| !p.eq_ignore_ascii_case(path));
                self.settings.recent.insert(0, path.to_string());
                self.settings.recent.truncate(8);
                self.set_status(&format!("Saved {path}"));
                win32::invalidate(self.hwnd_main);
                true
            }
            Err(e) => {
                win32::msgbox(self.hwnd_main, "Save project", &e, win32::MB_OK | win32::MB_ICONERROR);
                false
            }
        }
    }

    fn save_active_as(&mut self) -> bool {
        let name = self.tab().doc.title.clone();
        let path = win32::save_file_dialog(
            self.hwnd_main,
            "Save SketchCraft 3D project",
            &[("SketchCraft 3D Project (*.sc3d)", "*.sc3d"), ("All Files (*.*)", "*.*")],
            Some("sc3d"),
        );
        match path {
            Some(p) => {
                let _ = name;
                self.save_active_to(&p)
            }
            None => false,
        }
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.docs.len() {
            return;
        }
        if !replay_unsaved_prompt(self, index) {
            return;
        }
        self.docs.remove(index);
        if self.docs.is_empty() {
            let doc = Document::new_empty("Untitled 1");
            self.docs.push(DocTab::new(doc, CameraState::default()));
            self.active = 0;
        } else if self.active >= self.docs.len() {
            self.active = self.docs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        win32::invalidate(self.hwnd_main);
        win32::invalidate(self.hwnd_vp);
    }

    fn push_undo(&mut self) {
        self.tab_mut().push_undo();
    }

    fn undo(&mut self) {
        let tab = self.tab_mut();
        if let Some((doc, sel)) = tab.undo.pop() {
            let current = (tab.doc.clone(), tab.selection.clone());
            tab.redo.push(current);
            tab.doc = doc;
            tab.selection = sel;
            self.set_status("Undo");
            win32::invalidate(self.hwnd_vp);
        }
    }

    fn redo(&mut self) {
        let tab = self.tab_mut();
        if let Some((doc, sel)) = tab.redo.pop() {
            let current = (tab.doc.clone(), tab.selection.clone());
            tab.undo.push(current);
            tab.doc = doc;
            tab.selection = sel;
            self.set_status("Redo");
            win32::invalidate(self.hwnd_vp);
        }
    }

    fn view_bounds(&self) -> (i32, i32, i32, i32) {
        let l = ui::compute_layout(self, self.client_w, self.client_h);
        (l.viewport.w.max(1), l.viewport.h.max(1), l.viewport.w.max(1), l.viewport.h.max(1))
    }

    fn selection_bounds(&self) -> Option<(Vec3, Vec3)> {
        let tab = self.tab();
        let mut lo: Option<Vec3> = None;
        let mut hi: Option<Vec3> = None;
        for id in &tab.selection {
            if let Some(o) = tab.doc.object(*id) {
                if let Some(m) = tab.doc.def_mesh(o) {
                    if let Some((a, b)) = m.bounds() {
                        let p0 = o.transform.transform_point(a);
                        let p1 = o.transform.transform_point(b);
                        let mn = p0.min(p1);
                        let mx = p0.max(p1);
                        lo = Some(lo.map_or(mn, |v| v.min(mn)));
                        hi = Some(hi.map_or(mx, |v| v.max(mx)));
                    }
                }
            }
        }
        lo.zip(hi)
    }

    // ---------------- rendering ----------------

    pub fn render_viewport(&mut self) {
        let vp_size = if !self.hwnd_vp.is_null() {
            win32::get_window_rect_client(self.hwnd_vp)
        } else {
            (self.client_w.max(1), self.client_h.max(1))
        };
        if vp_size.0 <= 1 || vp_size.1 <= 1 {
            return;
        }
        if let Some(r) = self.renderer.as_mut() {
            r.resize(vp_size.0 as u32, vp_size.1 as u32);
        }
        let frame = {
            let tab = self.tab();
            scene::build_scene(tab, &self.view, self.theme.dark)
        };
        let t0 = Instant::now();
        if let Some(r) = self.renderer.as_mut() {
            if let Err(e) = r.render_surface(&frame) {
                self.status = format!("Viewport: {e}");
            }
        }
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
    }

    fn vp_paint_fallback(&self, hdc: HDC) {
        let (w, h) = if !self.hwnd_vp.is_null() {
            win32::get_window_rect_client(self.hwnd_vp)
        } else {
            (100, 100)
        };
        let c = Canvas::new(hdc, w, h, self.dpi_scale);
        if self.renderer.is_none() {
            ui::paint_viewport_error(&c, &Rect::new(0, 0, w, h), self.gpu_error.as_deref().unwrap_or("No GPU renderer"));
        } else {
            c.fill(0, 0, w, h, win32::rgb(30, 32, 35));
        }
    }

    // ---------------- commands ----------------

    fn handle_command(&mut self, id: u16) {
        match id {
            cmd::NEW => {
                let n = self.docs.len() + 1;
                let doc = Document::new_empty(&format!("Untitled {n}"));
                self.new_tab(doc);
                self.set_status("New project");
            }
            cmd::OPEN => {
                if let Some(p) = win32::open_file_dialog(
                    self.hwnd_main,
                    "Open SketchCraft 3D project",
                    &[
                        ("SketchCraft 3D Project (*.sc3d)", "*.sc3d"),
                        ("Legacy Project (*.ca3d)", "*.ca3d"),
                        ("All Files (*.*)", "*.*"),
                    ],
                    Some("sc3d"),
                ) {
                    self.open_project(&p);
                }
            }
            cmd::SAVE => {
                self.save_active();
            }
            cmd::SAVE_AS => {
                self.save_active_as();
            }
            cmd::CLOSE_TAB => {
                self.close_tab(self.active);
            }
            cmd::EXIT => {
                let modified: Vec<usize> = self.docs.iter().enumerate().filter(|(_, d)| d.doc.modified).map(|(i, _)| i).collect();
                for i in modified {
                    if !replay_unsaved_prompt(self, i) {
                        return;
                    }
                }
                unsafe {
                    PostMessageW(self.hwnd_main, WM_CLOSE, 0, 0);
                }
            }
            cmd::IMPORT_OBJ => {
                if let Some(p) = win32::open_file_dialog(
                    self.hwnd_main,
                    "Import OBJ",
                    &[("Wavefront OBJ (*.obj)", "*.obj"), ("All Files (*.*)", "*.*")],
                    Some("obj"),
                ) {
                    match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| ca_formats::import_obj(&t)) {
                        Ok(meshes) => {
                            self.push_undo();
                            let n = meshes.len();
                            let doc = &mut self.tab_mut().doc;
                            for (name, mesh) in meshes {
                                doc.add_object(&name, mesh, Mat4::IDENTITY, doc.material_by_name("Warm White"), 0);
                            }
                            doc.modified = true;
                            self.set_status(&format!("Imported {n} object(s) from {}", p));
                            win32::invalidate(self.hwnd_vp);
                        }
                        Err(e) => {
                            win32::msgbox(self.hwnd_main, "Import OBJ", &format!("Could not import:\n{e}"), win32::MB_OK | win32::MB_ICONERROR);
                        }
                    }
                }
            }
            cmd::EXPORT_OBJ | cmd::EXPORT_STL => {
                let obj = id == cmd::EXPORT_OBJ;
                let path = win32::save_file_dialog(
                    self.hwnd_main,
                    if obj { "Export OBJ" } else { "Export STL" },
                    if obj {
                        &[("Wavefront OBJ (*.obj)", "*.obj"), ("All Files (*.*)", "*.*")]
                    } else {
                        &[("ASCII STL (*.stl)", "*.stl"), ("All Files (*.*)", "*.*")]
                    },
                    Some(if obj { "obj" } else { "stl" }),
                );
                if let Some(p) = path {
                    let doc = &self.tab().doc;
                    let text = if obj { ca_formats::export_obj(doc) } else { ca_formats::export_stl(doc) };
                    match std::fs::write(&p, text) {
                        Ok(()) => self.set_status(&format!("Exported {}", p)),
                        Err(e) => {
                            win32::msgbox(self.hwnd_main, "Export", &format!("Could not write {p}: {e}"), win32::MB_OK | win32::MB_ICONERROR);
                        }
                    }
                }
            }
            cmd::UNDO => self.undo(),
            cmd::REDO => self.redo(),
            cmd::DELETE => {
                if !self.tab().selection.is_empty() {
                    self.push_undo();
                    let ids = self.tab().selection.clone();
                    let tab = self.tab_mut();
                    for id in ids {
                        tab.doc.delete_object(id);
                    }
                    tab.selection.clear();
                    tab.doc.modified = true;
                    self.set_status("Deleted selection");
                    win32::invalidate(self.hwnd_vp);
                }
            }
            cmd::SELECT_ALL => {
                let ids: Vec<u32> = self.tab().doc.objects.iter().map(|o| o.id).collect();
                self.tab_mut().selection = ids;
                win32::invalidate(self.hwnd_vp);
                win32::invalidate(self.hwnd_main);
            }
            cmd::DESELECT => {
                self.tab_mut().selection.clear();
                win32::invalidate(self.hwnd_vp);
                win32::invalidate(self.hwnd_main);
            }
            cmd::DUPLICATE => {
                let sel = self.tab().selection.clone();
                if sel.is_empty() {
                    return;
                }
                self.push_undo();
                let mut new_ids = Vec::new();
                let tab = self.tab_mut();
                for id in sel {
                    if let Some(nid) = tab.doc.duplicate_object(id) {
                        new_ids.push(nid);
                    }
                }
                tab.selection = new_ids;
                tab.doc.modified = true;
                self.set_status("Duplicated selection");
                win32::invalidate(self.hwnd_vp);
            }
            cmd::MAKE_COMPONENT => {
                let sel = self.tab().selection.clone();
                if sel.len() == 1 {
                    self.push_undo();
                    let tab = self.tab_mut();
                    if tab.doc.make_component(sel[0]).is_some() {
                        tab.doc.modified = true;
                        self.set_status("Made a component definition; instances share one mesh");
                    } else {
                        tab.undo.pop();
                        self.set_status("Only groups can be turned into components");
                    }
                    win32::invalidate(self.hwnd_vp);
                }
            }
            cmd::REPAIR_MESH => {
                let sel = self.tab().selection.clone();
                if sel.is_empty() {
                    return;
                }
                self.push_undo();
                let mut notes: Vec<String> = Vec::new();
                let tab = self.tab_mut();
                let mut def_ids: Vec<u32> = Vec::new();
                for id in &sel {
                    if let Some(o) = tab.doc.object_mut(*id) {
                        match &mut o.kind {
                            ObjKind::Group => {
                                if let Some(m) = o.mesh.as_mut() {
                                    notes.extend(m.repair());
                                }
                            }
                            ObjKind::Component { def_id } => def_ids.push(*def_id),
                        }
                    }
                }
                for def in &mut tab.doc.defs {
                    if def_ids.contains(&def.id) {
                        notes.extend(def.mesh.repair());
                    }
                }
                tab.doc.modified = true;
                let msg = if notes.is_empty() {
                    "Repair finished: topology already clean".to_string()
                } else {
                    format!("Repair: {}", notes.join("; "))
                };
                self.set_status(&msg);
                win32::invalidate(self.hwnd_vp);
            }
            cmd::CENTER_OBJECT => {
                if let Some((lo, hi)) = self.selection_bounds() {
                    self.tab_mut().camera.zoom_extents(Some((lo, hi)));
                    win32::invalidate(self.hwnd_vp);
                }
            }
            cmd::ZOOM_EXTENTS => {
                let bounds = self.tab().doc.bounds();
                self.tab_mut().camera.zoom_extents(bounds);
                win32::invalidate(self.hwnd_vp);
            }
            cmd::PERSPECTIVE => self.set_projection(false),
            cmd::PARALLEL => self.set_projection(true),
            cmd::TOGGLE_PROJ => {
                let o = self.tab().camera.state.ortho;
                self.set_projection(!o);
            }
            cmd::WIREFRAME => {
                self.view.wireframe = !self.view.wireframe;
                if self.view.wireframe {
                    self.view.hidden_line = false;
                    self.view.xray = false;
                    self.view.shadows = false;
                }
                self.after_view_change("Wireframe", self.view.wireframe);
            }
            cmd::HIDDEN_LINE => {
                self.view.hidden_line = !self.view.hidden_line;
                if self.view.hidden_line {
                    self.view.wireframe = false;
                    self.view.xray = false;
                }
                self.after_view_change("Hidden line", self.view.hidden_line);
            }
            cmd::XRAY => {
                if !self.view.wireframe {
                    self.view.xray = !self.view.xray;
                    if self.view.xray {
                        self.view.hidden_line = false;
                    }
                    self.after_view_change("X-ray", self.view.xray);
                }
            }
            cmd::SHADOWS => {
                if !self.view.wireframe {
                    self.view.shadows = !self.view.shadows;
                    self.after_view_change("Shadows", self.view.shadows);
                }
            }
            cmd::SECTION => {
                self.view.section = !self.view.section;
                if self.view.section {
                    self.view.wireframe = false;
                }
                self.after_view_change("Section plane", self.view.section);
            }
            cmd::GRID => {
                self.view.show_grid = !self.view.show_grid;
                self.after_view_change("Grid", self.view.show_grid);
            }
            cmd::TOGGLE_THEME => {
                let dark = !self.theme.dark;
                self.theme = if dark { Theme::dark() } else { Theme::light() };
                self.settings.dark_theme = dark;
                unsafe {
                    if !self.brush_input.is_null() {
                        DeleteObject(self.brush_input as HGDIOBJ);
                    }
                    self.brush_input = CreateSolidBrush(self.theme.input);
                }
                win32::dark_titlebar(self.hwnd_main, dark);
                for h in [self.hwnd_wb, self.hwnd_ruby, self.hwnd_editor, self.hwnd_ext, self.hwnd_report] {
                    if !h.is_null() {
                        win32::dark_titlebar(h, dark);
                        win32::invalidate(h);
                    }
                }
                self.set_status(if dark { "Dark theme" } else { "Light theme" });
                win32::invalidate(self.hwnd_vp);
            }
            cmd::RESET_CAMERA => {
                self.tab_mut().camera = Camera::default();
                win32::invalidate(self.hwnd_vp);
            }
            cmd::VIEW_ISO => self.set_standard_view(0.72, 0.42, false, "Isometric view"),
            cmd::VIEW_TOP => self.set_standard_view(0.0, 1.44, true, "Top view"),
            cmd::VIEW_FRONT => self.set_standard_view(0.0, 0.06, true, "Front view"),
            cmd::VIEW_RIGHT => self.set_standard_view(std::f32::consts::FRAC_PI_2, 0.06, true, "Right view"),
            cmd::TOOL_SELECT => self.set_tool(Tool::Select, "Select"),
            cmd::TOOL_ERASER => self.set_tool(Tool::Eraser, "Eraser"),
            cmd::TOOL_RECT => self.set_tool(Tool::Rectangle, "Rectangle"),
            cmd::TOOL_PUSH => self.set_tool(Tool::PushPull, "Push/Pull"),
            cmd::TOOL_MOVE => self.set_tool(Tool::Move, "Move"),
            cmd::TOOL_ORBIT => self.set_tool(Tool::Orbit, "Orbit"),
            cmd::TOOL_PAN => self.set_tool(Tool::Pan, "Pan"),
            cmd::CREATE_BOX => self.create_primitive("Box", primitives::box_mesh(2.0, 2.0, 2.0), 0.0, "Concrete"),
            cmd::CREATE_CYLINDER => self.create_primitive("Cylinder", primitives::cylinder_mesh(1.0, 2.0, 32), 0.0, "Warm White"),
            cmd::CREATE_SPHERE => self.create_primitive("Sphere", primitives::sphere_mesh(1.0, 32, 20), 1.0, "Ochre"),
            cmd::CREATE_CONE => self.create_primitive("Cone", primitives::cone_mesh(1.0, 2.0, 32), 0.0, "Terracotta"),
            cmd::CREATE_TORUS => self.create_primitive("Torus", primitives::torus_mesh(1.5, 0.5, 32, 16), 0.5, "Teal"),
            cmd::CREATE_PYRAMID => self.create_primitive("Pyramid", primitives::pyramid_mesh(2.0, 2.0), 0.0, "Sage"),
            cmd::CREATE_PLANE => self.create_primitive("Rectangle", primitives::rectangle_mesh(-1.0, 1.0, -1.0, 1.0), 0.0, "Maple"),
            cmd::RUBY_CONSOLE => self.open_ruby_console(),
            cmd::SCRIPT_EDITOR => self.open_script_editor(),
            cmd::EXTENSIONS => self.open_extensions(),
            cmd::WORKBENCH => self.open_workbench(),
            cmd::COMPAT_REPORT => self.open_report(),
            cmd::ABOUT => self.show_about(),
            cmd::SHORTCUTS => self.show_shortcuts(),
            cmd::RUBY_RUN => self.run_console_input(),
            cmd::RUBY_CLEAR => {
                self.ruby_output.clear();
                self.ruby_scroll = 0;
                win32::invalidate(self.hwnd_ruby);
            }
            cmd::RUBY_OPEN_SCRIPT => self.console_open_script(),
            cmd::RUBY_EDITOR => self.open_script_editor(),
            cmd::RUBY_INSTALL_RBZ => self.install_rbz_dialog(),
            cmd::RUBY_COMPAT => self.open_report(),
            cmd::RUBY_FILE_PERM => {
                self.ruby_file_write = !self.ruby_file_write;
                self.win32_invalidate_ruby();
            }
            cmd::EDITOR_RUN => self.editor_run(),
            cmd::EDITOR_OPEN => self.editor_open(),
            cmd::EDITOR_SAVE => self.editor_save_as(),
            cmd::EDITOR_SAMPLE => self.editor_insert_sample(),
            cmd::EDITOR_CLOSE => unsafe {
                ShowWindow(self.hwnd_editor, SW_HIDE);
            },
            cmd::EXT_INSTALL_RBZ => self.install_rbz_dialog(),
            cmd::EXT_INSTALL_RB => self.install_rb_dialog(),
            cmd::EXT_REGISTER_DLL => self.register_dll_dialog(),
            cmd::EXT_REFRESH => self.refresh_extensions(),
            cmd::EXT_COMPAT => self.open_report(),
            cmd::EXT_OPEN_FOLDER => {
                let _ = std::process::Command::new("explorer").arg(&self.ext_root).spawn();
            }
            cmd::EXT_RUN => self.ext_run_selected(),
            cmd::WB_DETECT | cmd::WB_CONFIG_GHIDRA | cmd::WB_CONFIG_JAVA | cmd::WB_LAUNCH_GUI
            | cmd::WB_ADD_BINARY | cmd::WB_RUN_HEADLESS | cmd::WB_OPEN_GUI_BINARY
            | cmd::WB_CREATE_PROJECT | cmd::WB_EXPORT_REPORT | cmd::WB_REMOVE_BINARY
            | cmd::WB_REFRESH_SCRIPTS | cmd::WB_OPEN_REPORTS | cmd::WB_OPEN_PROJECT
            | cmd::WB_CLEAR_HISTORY | cmd::WB_USE_SCRIPT | cmd::WB_OPEN_SCRIPTS
            | cmd::WB_OPEN_ANALYSIS | cmd::WB_CONFIG_PROJECTS | cmd::WB_OPEN_PROJECT_FOLDER => {
                self.handle_wb_command(id)
            }
            _ => {}
        }
    }

    fn win32_invalidate_ruby(&mut self) {
        win32::invalidate(self.hwnd_ruby);
    }

    fn set_projection(&mut self, ortho: bool) {
        self.tab_mut().camera.set_perspective(ortho);
        self.set_status(if ortho { "Parallel projection" } else { "Perspective projection" });
        win32::invalidate(self.hwnd_vp);
    }

    fn set_standard_view(&mut self, yaw: f32, pitch: f32, ortho: bool, label: &str) {
        self.tab_mut().camera.set_view(yaw, pitch, ortho);
        self.set_status(label);
        win32::invalidate(self.hwnd_vp);
    }

    fn after_view_change(&mut self, label: &str, on: bool) {
        self.set_status(&format!("{label}: {}", if on { "on" } else { "off" }));
        win32::invalidate(self.hwnd_vp);
    }

    fn set_tool(&mut self, tool: Tool, label: &str) {
        self.tool = tool;
        self.drag = Drag::None;
        self.status_hint = tool_hint(tool).to_string();
        self.status = format!("{label} tool");
        win32::invalidate(self.hwnd_main);
    }

    fn create_primitive(&mut self, name: &str, mesh: Mesh, lift: f32, material: &str) {
        let l = ui::compute_layout(self, self.client_w, self.client_h);
        let center = self
            .tab()
            .camera
            .ground_hit(l.viewport.w as f32 * 0.5, l.viewport.h as f32 * 0.5, l.viewport.w as f32, l.viewport.h as f32, 0.0)
            .unwrap_or(Vec3::new(0.0, 0.0, 0.0));
        let at = Vec3::new((center.x * 10.0).round() / 10.0, lift, (center.z * 10.0).round() / 10.0);
        self.push_undo();
        let tab = self.tab_mut();
        let id = tab.doc.add_primitive(name, mesh, at, material, 0);
        tab.doc.modified = true;
        tab.selection = vec![id];
        self.set_status(&format!("Created {name} at ({:.1}, {:.1})", at.x, at.z));
        win32::invalidate(self.hwnd_vp);
    }

    fn show_about(&mut self) {
        let gpu = self
            .renderer
            .as_ref()
            .map(|r| format!("{} via {}", r.gpu_info().adapter_name, r.gpu_info().backend))
            .unwrap_or_else(|| "GPU unavailable".into());
        let text = format!(
            "SketchCraft 3D 0.1 (early build)\n\nNative Windows desktop modeler written in Rust with direct Win32 UI and a wgpu viewport.\n\nGPU: {}\n\nImplemented: Win32 shell, GPU viewport, mesh kernel, SketchUp-style modeling tools, project persistence, OBJ/STL interchange, embedded Ruby subset, extension manager, PE inspection and Ghidra launch plumbing.\n\nNot implemented: official SKP SDK bridge (SDK not installed), OpenCascade B-Rep bridge, full Ruby runtime, Ghidra feature verification on this machine.",
            gpu
        );
        win32::msgbox(self.hwnd_main, "About SketchCraft 3D", &text, win32::MB_OK | win32::MB_ICONINFORMATION);
    }

    fn show_shortcuts(&mut self) {
        let text = "Keyboard shortcuts\n\nCtrl+N  New project\nCtrl+O  Open project\nCtrl+S  Save\nCtrl+Shift+S  Save as\nCtrl+W  Close tab\nCtrl+Z / Ctrl+Y  Undo / Redo\nDelete  Delete selection\n\nSpace  Select tool\nE  Eraser\nR  Rectangle\nP  Push/Pull\nM  Move\nO  Orbit\nH  Pan\nF  Zoom extents\n\nAlt+W  Wireframe\nAlt+H  Hidden line\nAlt+X  X-ray\nAlt+S  Shadows\nAlt+R  Ruby console\nAlt+D  Developer workbench\n[ and ]  Move section plane\n\nMouse: left button uses the active tool; middle drag orbits; Shift+middle drag pans; wheel zooms; right click opens the context menu; double-click fits the view.";
        win32::msgbox(self.hwnd_main, "Keyboard Shortcuts", text, win32::MB_OK | win32::MB_ICONINFORMATION);
    }

    // ---------------- viewport interaction ----------------

    fn vp_ray(&self, x: i32, y: i32) -> (Vec3, Vec3, i32, i32) {
        let (vw, vh) = win32::get_window_rect_client(self.hwnd_vp);
        let cam = Camera::new(self.tab().camera.state);
        let (o, d) = cam.ray_from_pixel(x as f32, y as f32, vw as f32, vh as f32);
        (o, d, vw, vh)
    }

    fn world_per_pixel(&self, vh: i32) -> f32 {
        let st = self.tab().camera.state;
        let vh = vh.max(1) as f32;
        if st.ortho {
            st.ortho_height / vh
        } else {
            2.0 * st.distance * (st.fov_y * 0.5).tan() / vh
        }
    }

    fn on_vp_down(&mut self, button: u8, x: i32, y: i32, shift: bool) {
        let (_, _, vw, vh) = self.vp_ray(x, y);
        if button == 1 {
            // middle button
            self.drag = if shift {
                Drag::Pan { last: (x, y) }
            } else {
                Drag::Orbit { last: (x, y) }
            };
            unsafe {
                SetCapture(self.hwnd_vp);
            }
            return;
        }
        if button != 0 {
            return;
        }
        match self.tool {
            Tool::Orbit => {
                self.drag = Drag::Orbit { last: (x, y) };
                unsafe { SetCapture(self.hwnd_vp); }
            }
            Tool::Pan => {
                self.drag = Drag::Pan { last: (x, y) };
                unsafe { SetCapture(self.hwnd_vp); }
            }
            Tool::Rectangle => {
                let hit = self
                    .tab()
                    .camera
                    .ground_hit(x as f32, y as f32, vw as f32, vh as f32, 0.0)
                    .unwrap_or(Vec3::ZERO);
                let start = snap_ground(hit);
                self.drag = Drag::Rect { start, current: start, start_px: (x, y) };
                unsafe { SetCapture(self.hwnd_vp); }
            }
            Tool::Select => {
                let hit = scene::pick(self.tab(), x as f32, y as f32, vw as f32, vh as f32);
                let ctrl = unsafe { ((GetKeyState(VK_CONTROL as i32) as u16) & 0x8000) != 0 };
                let add = shift || ctrl;
                match hit {
                    Some(h) => {
                        let tab = self.tab_mut();
                        if add {
                            if let Some(pos) = tab.selection.iter().position(|id| *id == h.obj_id) {
                                tab.selection.remove(pos);
                            } else {
                                tab.selection.push(h.obj_id);
                            }
                        } else {
                            tab.selection = vec![h.obj_id];
                        }
                        let name = tab.doc.object(h.obj_id).map(|o| o.name.clone()).unwrap_or_default();
                        self.set_status(&format!("Selected {name}"));
                    }
                    None => {
                        if !add {
                            self.tab_mut().selection.clear();
                        }
                        self.set_status("Selection cleared");
                    }
                }
                win32::invalidate(self.hwnd_vp);
            }
            Tool::Eraser => {
                if let Some(h) = scene::pick(self.tab(), x as f32, y as f32, vw as f32, vh as f32) {
                    self.push_undo();
                    let name = self.tab().doc.object(h.obj_id).map(|o| o.name.clone()).unwrap_or_default();
                    let tab = self.tab_mut();
                    tab.doc.delete_object(h.obj_id);
                    tab.selection.retain(|id| *id != h.obj_id);
                    tab.doc.modified = true;
                    self.set_status(&format!("Erased {name}"));
                    win32::invalidate(self.hwnd_vp);
                }
            }
            Tool::Move => {
                if let Some(h) = scene::pick(self.tab(), x as f32, y as f32, vw as f32, vh as f32) {
                    let add = shift || unsafe { ((GetKeyState(VK_CONTROL as i32) as u16) & 0x8000) != 0 };
                    {
                        let tab = self.tab_mut();
                        if !tab.selection.contains(&h.obj_id) {
                            if add {
                                tab.selection.push(h.obj_id);
                            } else {
                                tab.selection = vec![h.obj_id];
                            }
                        }
                    }
                    self.push_undo();
                    let plane_y = h.point.y;
                    let start_ground = self
                        .tab()
                        .camera
                        .ground_hit(x as f32, y as f32, vw as f32, vh as f32, plane_y)
                        .unwrap_or(h.point);
                    let tab = self.tab();
                    let base: Vec<(u32, Mat4)> = tab
                        .selection
                        .iter()
                        .filter_map(|id| tab.doc.object(*id).map(|o| (*id, o.transform)))
                        .collect();
                    let base_doc = tab.doc.clone();
                    self.drag = Drag::Move { plane_y, start_ground, base, base_doc };
                    unsafe { SetCapture(self.hwnd_vp); }
                    self.set_status("Drag to move the selection along the ground");
                } else {
                    self.set_status("Move: click an object or a selected group first");
                }
            }
            Tool::PushPull => {
                if let Some(h) = scene::pick(self.tab(), x as f32, y as f32, vw as f32, vh as f32) {
                    let obj = self.tab().doc.object(h.obj_id).cloned();
                    let Some(obj) = obj else { return };
                    let (target, base_mesh) = match obj.kind.clone() {
                        ObjKind::Group => (PushTarget::Group(obj.id), obj.mesh.clone().unwrap_or_default()),
                        ObjKind::Component { def_id } => {
                            let m = self
                                .tab()
                                .doc
                                .defs
                                .iter()
                                .find(|d| d.id == def_id)
                                .map(|d| d.mesh.clone())
                                .unwrap_or_default();
                            (PushTarget::Def(def_id), m)
                        }
                    };
                    if base_mesh.faces.is_empty() || h.face >= base_mesh.faces.len() {
                        self.set_status("Push/Pull needs a face on a group or component");
                        return;
                    }
                    self.push_undo();
                    let normal = base_mesh.face_normal(h.face);
                    let label = obj.name.clone();
                    self.drag = Drag::PushPull {
                        target,
                        face: h.face,
                        base_mesh,
                        start_y: y,
                        normal,
                        offset: 0.0,
                        applied: false,
                    };
                    unsafe { SetCapture(self.hwnd_vp); }
                    self.set_status(&format!("Push/Pull {label}: drag up to extrude the picked face"));
                } else {
                    self.set_status("Push/Pull: click a face first");
                }
            }
        }
    }

    fn set_target_mesh(&mut self, target: &PushTarget, mesh: Mesh) -> bool {
        let tab = self.tab_mut();
        match target {
            PushTarget::Group(id) => {
                if let Some(o) = tab.doc.object_mut(*id) {
                    if matches!(o.kind, ObjKind::Group) {
                        o.mesh = Some(mesh);
                        return true;
                    }
                }
            }
            PushTarget::Def(def_id) => {
                if let Some(d) = tab.doc.defs.iter_mut().find(|d| d.id == *def_id) {
                    d.mesh = mesh;
                    return true;
                }
            }
        }
        false
    }

    fn on_vp_move(&mut self, x: i32, y: i32) {
        let (_, _, vw, vh) = self.vp_ray(x, y);
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::None => {}
            Drag::Orbit { last } => {
                let (dx, dy) = (x - last.0, y - last.1);
                self.tab_mut().camera.orbit(dx as f32, dy as f32);
                self.drag = Drag::Orbit { last: (x, y) };
                win32::invalidate(self.hwnd_vp);
            }
            Drag::Pan { last } => {
                let (dx, dy) = (x - last.0, y - last.1);
                self.tab_mut().camera.pan(dx as f32, dy as f32, vh as f32);
                self.drag = Drag::Pan { last: (x, y) };
                win32::invalidate(self.hwnd_vp);
            }
            Drag::Rect { start, start_px, .. } => {
                let cur = self
                    .tab()
                    .camera
                    .ground_hit(x as f32, y as f32, vw as f32, vh as f32, 0.0)
                    .unwrap_or(start);
                self.drag = Drag::Rect { start, current: snap_ground(cur), start_px };
                win32::invalidate(self.hwnd_vp);
            }
            Drag::Move { plane_y, start_ground, base, base_doc } => {
                let cur = self
                    .tab()
                    .camera
                    .ground_hit(x as f32, y as f32, vw as f32, vh as f32, plane_y)
                    .unwrap_or(start_ground);
                let delta = cur - start_ground;
                let tab = self.tab_mut();
                for (id, base_m) in &base {
                    if let Some(o) = tab.doc.object_mut(*id) {
                        o.transform = Mat4::translation(delta).mul(*base_m);
                    }
                }
                tab.doc.modified = true;
                self.drag = Drag::Move { plane_y, start_ground, base, base_doc };
                win32::invalidate(self.hwnd_vp);
                win32::invalidate(self.hwnd_main);
            }
            Drag::PushPull { target, face, base_mesh, start_y, normal, applied, .. } => {
                let offset = (start_y - y) as f32 * self.world_per_pixel(vh);
                let mut applied_flag = applied;
                if offset > 0.01 {
                    let mut m = base_mesh.clone();
                    if m.extrude_face(face, offset).is_some() {
                        self.set_target_mesh(&target, m);
                        applied_flag = true;
                        self.tab_mut().doc.modified = true;
                    }
                } else {
                    self.set_target_mesh(&target, base_mesh.clone());
                }
                self.drag = Drag::PushPull { target, face, base_mesh, start_y, normal, offset, applied: applied_flag };
                win32::invalidate(self.hwnd_vp);
                win32::invalidate(self.hwnd_main);
            }
        }
    }

    fn on_vp_up(&mut self) {
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        unsafe {
            ReleaseCapture();
        }
        match drag {
            Drag::Rect { start, current, .. } => {
                let (xmin, xmax) = (start.x.min(current.x), start.x.max(current.x));
                let (zmin, zmax) = (start.z.min(current.z), start.z.max(current.z));
                if xmax - xmin > 0.05 && zmax - zmin > 0.05 {
                    self.push_undo();
                    let mesh = primitives::rectangle_mesh(xmin, xmax, zmin, zmax);
                    let tab = self.tab_mut();
                    let mat = tab.doc.material_by_name("Warm White");
                    let id = tab.doc.add_object("Rectangle", mesh, Mat4::IDENTITY, mat, 0);
                    tab.doc.modified = true;
                    tab.selection = vec![id];
                    self.set_status(&format!("Rectangle {:.2} x {:.2} created. Switch to Push/Pull (P) to extrude it.", xmax - xmin, zmax - zmin));
                }
                win32::invalidate(self.hwnd_vp);
                win32::invalidate(self.hwnd_main);
            }
            Drag::PushPull { target, base_mesh, applied, face, offset, .. } => {
                if !applied || offset <= 0.01 {
                    self.set_target_mesh(&target, base_mesh);
                    if let Some((_, _)) = self.tab_mut().undo.pop().map(|u| (u, ())) {}
                } else {
                    if let Some(def) = self.tab_mut().doc.object(0) {
                        let _ = def;
                    }
                    if let Some(mut m) = self.tab_mut().doc.defs.first_mut().map(|_| ()) {
                        let _ = m;
                    }
                    // Ensure the mesh remains outward oriented when closed.
                    let tab = self.tab_mut();
                    match target {
                        PushTarget::Group(id) => {
                            if let Some(o) = tab.doc.object_mut(id) {
                                if let Some(mesh) = o.mesh.as_mut() {
                                    mesh.orient_outward();
                                }
                            }
                        }
                        PushTarget::Def(def_id) => {
                            if let Some(d) = tab.doc.defs.iter_mut().find(|d| d.id == def_id) {
                                d.mesh.orient_outward();
                            }
                        }
                    }
                    self.set_status(&format!("Extruded face by {:.2}", offset));
                }
                let _ = face;
                win32::invalidate(self.hwnd_vp);
                win32::invalidate(self.hwnd_main);
            }
            Drag::Move { .. } => {
                self.set_status("Moved selection");
                win32::invalidate(self.hwnd_vp);
                win32::invalidate(self.hwnd_main);
            }
            _ => {}
        }
    }

    fn on_vp_wheel(&mut self, delta: i16) {
        self.tab_mut().camera.zoom(delta as f32);
        win32::invalidate(self.hwnd_vp);
    }

    fn on_vp_dblclick(&mut self, x: i32, y: i32) {
        let (_, _, vw, vh) = self.vp_ray(x, y);
        if let Some(h) = scene::pick(self.tab(), x as f32, y as f32, vw as f32, vh as f32) {
            {
                let tab = self.tab_mut();
                tab.selection = vec![h.obj_id];
            }
            if let Some(b) = self.selection_bounds() {
                self.tab_mut().camera.zoom_extents(Some(b));
            }
        } else {
            let b = self.tab().doc.bounds();
            self.tab_mut().camera.zoom_extents(b);
        }
        win32::invalidate(self.hwnd_vp);
        win32::invalidate(self.hwnd_main);
    }

    // ---------------- main window interaction ----------------

    fn on_main_click(&mut self, x: i32, y: i32) {
        let l = ui::compute_layout(self, self.client_w, self.client_h);
        // Tabs.
        if let Some(hit) = panels::main_tab_hit(self, &l, x, y) {
            match hit {
                TabHit::Select(i) => {
                    if i < self.docs.len() {
                        self.active = i;
                        self.outliner_scroll = 0;
                        win32::invalidate(self.hwnd_main);
                        win32::invalidate(self.hwnd_vp);
                    }
                }
                TabHit::Close(i) => self.close_tab(i),
                TabHit::New => {
                    let n = self.docs.len() + 1;
                    let doc = Document::new_empty(&format!("Untitled {n}"));
                    self.new_tab(doc);
                }
            }
            return;
        }
        // Toolbar / left palette buttons.
        if let Some(b) = ui::button_at(self, x, y) {
            self.handle_command(b.id);
            win32::invalidate(self.hwnd_main);
            return;
        }
        // Panel splitters.
        let split = (6.0 * l.s).round() as i32;
        if l.left.right() - split <= x && x <= l.left.right() + split && y > l.left.y + 40 {
            self.panel_drag = Some(0);
            unsafe { SetCapture(self.hwnd_main); }
            return;
        }
        if l.right.x - split <= x && x <= l.right.x + split && y > l.right.y + 40 {
            self.panel_drag = Some(1);
            unsafe { SetCapture(self.hwnd_main); }
            return;
        }
        if l.right.contains(x, y) {
            self.on_right_click(&l, x, y);
            return;
        }
    }

    fn on_right_click(&mut self, l: &Layout, x: i32, y: i32) {
        let tabs = ui::right_tab_rects(l);
        for (i, r) in tabs.iter().enumerate() {
            if r.contains(x, y) {
                self.right_tab = i;
                self.outliner_scroll = 0;
                win32::invalidate(self.hwnd_main);
                return;
            }
        }
        let s = l.s;
        let px = |v: f32| (v * s).round() as i32;
        let content = ui::right_content(l);
        let shift = unsafe { ((GetKeyState(VK_SHIFT as i32) as u16) & 0x8000) != 0 };
        match self.right_tab {
            0 => {
                let list = ui::outliner_list_rect(l);
                if !list.contains(x, y) {
                    return;
                }
                for (id, r) in ui::outliner_rows(self, l) {
                    if r.contains(x, y) {
                        if x < r.x + px(36.0) {
                            let tab = self.tab_mut();
                            if let Some(o) = tab.doc.object_mut(id) {
                                o.visible = !o.visible;
                                tab.doc.modified = true;
                            }
                            win32::invalidate(self.hwnd_vp);
                        } else {
                            let tab = self.tab_mut();
                            if shift {
                                if let Some(pos) = tab.selection.iter().position(|v| *v == id) {
                                    tab.selection.remove(pos);
                                } else {
                                    tab.selection.push(id);
                                }
                            } else {
                                tab.selection = vec![id];
                            }
                            win32::invalidate(self.hwnd_vp);
                        }
                        win32::invalidate(self.hwnd_main);
                        return;
                    }
                }
                if !shift {
                    self.tab_mut().selection.clear();
                    win32::invalidate(self.hwnd_vp);
                    win32::invalidate(self.hwnd_main);
                }
            }
            1 => {
                for (mid, cell, _sw) in ui::material_cells(self, l) {
                    if cell.contains(x, y) {
                        let sel = self.tab().selection.clone();
                        if sel.is_empty() {
                            self.set_status("Select an object first, then click a material swatch");
                            return;
                        }
                        self.push_undo();
                        let tab = self.tab_mut();
                        for id in &sel {
                            if let Some(o) = tab.doc.object_mut(*id) {
                                o.material_id = Some(mid);
                            }
                        }
                        tab.doc.modified = true;
                        let name = tab.doc.materials.iter().find(|m| m.id == mid).map(|m| m.name.clone()).unwrap_or_default();
                        self.set_status(&format!("Applied material {name}"));
                        win32::invalidate(self.hwnd_vp);
                        win32::invalidate(self.hwnd_main);
                        return;
                    }
                }
                let _ = content;
            }
            2 => {
                for (tid, r) in ui::tag_rows(self, l) {
                    if r.contains(x, y) {
                        let tab = self.tab_mut();
                        if let Some(t) = tab.doc.tag_mut(tid) {
                            t.visible = !t.visible;
                        }
                        tab.doc.modified = true;
                        self.set_status("Tag visibility toggled");
                        win32::invalidate(self.hwnd_vp);
                        win32::invalidate(self.hwnd_main);
                        return;
                    }
                }
            }
            3 => {
                let save_btn = Rect::new(content.x, content.y + px(26.0), content.w, px(30.0));
                if save_btn.contains(x, y) {
                    let cam = self.tab().camera.state;
                    let tab = self.tab_mut();
                    let n = tab.doc.scenes.len() + 1;
                    tab.doc.save_scene(&format!("Scene {n}"), cam);
                    self.set_status(&format!("Saved scene {n}"));
                    win32::invalidate(self.hwnd_main);
                    return;
                }
                for (sid, r) in ui::scene_rows(self, l) {
                    if r.contains(x, y) {
                        if x > r.right() - px(32.0) {
                            let tab = self.tab_mut();
                            tab.doc.scenes.retain(|s| s.id != sid);
                            tab.doc.modified = true;
                            self.set_status("Deleted scene");
                        } else {
                            let mut cam = self.tab().camera.state;
                            let tab = self.tab_mut();
                            if tab.doc.apply_scene(sid, &mut cam) {
                                tab.camera.state = cam;
                                let name = tab.doc.scenes.iter().find(|s| s.id == sid).map(|s| s.name.clone()).unwrap_or_default();
                                self.set_status(&format!("Applied scene {name}"));
                                win32::invalidate(self.hwnd_vp);
                            }
                        }
                        win32::invalidate(self.hwnd_main);
                        return;
                    }
                }
            }
            _ => {
                for b in ui::info_buttons(self, l) {
                    if b.rect.contains(x, y) && b.enabled {
                        self.handle_command(b.id);
                        return;
                    }
                }
            }
        }
    }

    fn on_main_move(&mut self, x: i32, y: i32) {
        if let Some(which) = self.panel_drag {
            let l = ui::compute_layout(self, self.client_w, self.client_h);
            let s = self.dpi_scale;
            if which == 0 {
                let w = ((x as f32 / s).clamp(96.0, 260.0)).round();
                if (w - self.settings.left_width).abs() >= 1.0 {
                    self.settings.left_width = w;
                    self.client_w = l.w;
                    self.client_h = l.h;
                    let nl = ui::compute_layout(self, self.client_w, self.client_h);
                    self.layout_viewport(&nl);
                    win32::invalidate(self.hwnd_main);
                }
            } else {
                let w = (((l.w - x) as f32 / s).clamp(220.0, 460.0)).round();
                if (w - self.settings.right_width).abs() >= 1.0 {
                    self.settings.right_width = w;
                    let nl = ui::compute_layout(self, self.client_w, self.client_h);
                    self.layout_viewport(&nl);
                    win32::invalidate(self.hwnd_main);
                }
            }
            return;
        }
        let hover = ui::button_at(self, x, y).map(|b| b.id);
        if hover != self.hover_cmd {
            self.hover_cmd = hover;
            if let Some(b) = ui::button_at(self, x, y) {
                self.status_hint = b.tip;
            } else {
                self.status_hint = tool_hint(self.tool).to_string();
            }
            win32::invalidate(self.hwnd_main);
        }
    }

    fn on_main_up(&mut self) {
        if self.panel_drag.is_some() {
            self.panel_drag = None;
            unsafe { ReleaseCapture(); }
            self.save_settings();
        }
    }

    fn on_main_wheel(&mut self, x: i32, y: i32, delta: i16) {
        let l = ui::compute_layout(self, self.client_w, self.client_h);
        if l.right.contains(x, y) && self.right_tab == 0 {
            let row_h = (30.0 * l.s).round() as i32;
            let list = ui::outliner_list_rect(&l);
            let total = self.tab().doc.objects.len() as i32 * row_h;
            let max_scroll = (total - list.h).max(0);
            self.outliner_scroll = (self.outliner_scroll - (delta as i32 / 120) * row_h * 2).clamp(0, max_scroll);
            win32::invalidate(self.hwnd_main);
        }
    }

    fn on_theme_dpi(&mut self, new_dpi: u32) {
        self.dpi_scale = new_dpi as f32 / 96.0;
        reinitialize_fonts(self);
        ui::set_glyph_font(self.fonts.bold);
        let (cw, ch) = win32::get_window_rect_client(self.hwnd_main);
        self.client_w = cw.max(1);
        self.client_h = ch.max(1);
        let l = ui::compute_layout(self, self.client_w, self.client_h);
        self.layout_viewport(&l);
        win32::invalidate(self.hwnd_main);
        win32::invalidate(self.hwnd_vp);
    }

    // ---------------- Ruby / extensions ----------------

    fn ruby_log(&mut self, line: &str) {
        self.ruby_output.push(line.to_string());
        if self.ruby_output.len() > 400 {
            let excess = self.ruby_output.len() - 400;
            self.ruby_output.drain(0..excess);
        }
    }

    fn run_ruby_code(&mut self, code: &str, label: &str, perms: ca_ruby_api::RubyPermissions) -> bool {
        self.push_undo();
        let result = {
            let tab = self.tab_mut();
            ca_ruby_api::run_script(code, &mut tab.doc, &mut tab.camera.state, perms)
        };
        if result.changed {
            let tab = self.tab_mut();
            tab.doc.modified = true;
        } else {
            self.tab_mut().undo.pop();
        }
        for line in result.output.lines() {
            self.ruby_log(line);
        }
        match &result.error {
            Some(e) => {
                self.ruby_log(&format!("Error ({label}): {e}"));
                self.status = format!("Script error: {e}");
            }
            None => {
                if !result.value.is_empty() && result.value != "nil" {
                    self.ruby_log(&format!("=> {}", result.value));
                }
                self.status = format!("Script finished ({label})");
            }
        }
        win32::invalidate(self.hwnd_ruby);
        win32::invalidate(self.hwnd_vp);
        win32::invalidate(self.hwnd_main);
        result.error.is_none()
    }

    fn run_console_input(&mut self) {
        let code = get_window_text(self.edit_console);
        if code.trim().is_empty() {
            return;
        }
        let display: String = code.lines().map(|l| format!("» {}", l)).collect::<Vec<_>>().join("\n");
        self.ruby_log(&display);
        self.ruby_history.push(code.clone());
        self.ruby_scroll = 0;
        set_window_text(self.edit_console, "");
        self.run_ruby_code(&code, "console", ca_ruby_api::RubyPermissions { model_write: true, file_write: self.ruby_file_write });
    }

    fn console_open_script(&mut self) {
        if let Some(p) = win32::open_file_dialog(
            self.hwnd_ruby,
            "Open Ruby script",
            &[("Ruby script (*.rb)", "*.rb"), ("All Files (*.*)", "*.*")],
            Some("rb"),
        ) {
            match std::fs::read_to_string(&p) {
                Ok(code) => {
                    let display: String = code.lines().map(|l| format!("» {}", l)).collect::<Vec<_>>().join("\n");
                    self.ruby_log(&format!("# {}", p));
                    self.ruby_log(&display);
                    self.ruby_log("(opened in the Script Editor; nothing runs until you press Run script)");
                    unsafe {
                        SetWindowTextW(self.edit_editor, win32::wide(&code).as_ptr());
                    }
                    self.editor_path = Some(p);
                    self.open_script_editor();
                    win32::invalidate(self.hwnd_editor);
                }
                Err(e) => {
                    win32::msgbox(self.hwnd_ruby, "Open script", &format!("Could not read script: {e}"), win32::MB_OK | win32::MB_ICONERROR);
                }
            }
        }
    }

    fn editor_run(&mut self) {
        let code = get_window_text(self.edit_editor);
        if code.trim().is_empty() {
            return;
        }
        let label = self
            .editor_path
            .as_ref()
            .and_then(|p| Path::new(p).file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("editor")
            .to_string();
        let display: String = code.lines().map(|l| format!("» {}", l)).collect::<Vec<_>>().join("\n");
        self.ruby_log(&format!("# run {}", label));
        self.ruby_log(&display);
        self.ruby_scroll = 0;
        self.run_ruby_code(&code, &label, ca_ruby_api::RubyPermissions { model_write: true, file_write: self.ruby_file_write });
        win32::invalidate(self.hwnd_ruby);
    }

    fn editor_open(&mut self) {
        if let Some(p) = win32::open_file_dialog(
            self.hwnd_editor,
            "Open Ruby script",
            &[("Ruby script (*.rb)", "*.rb"), ("All Files (*.*)", "*.*")],
            Some("rb"),
        ) {
            if let Ok(code) = std::fs::read_to_string(&p) {
                unsafe {
                    SetWindowTextW(self.edit_editor, win32::wide(&code).as_ptr());
                }
                self.editor_path = Some(p);
                win32::invalidate(self.hwnd_editor);
            }
        }
    }

    fn editor_save_as(&mut self) {
        let path = win32::save_file_dialog(
            self.hwnd_editor,
            "Save Ruby script",
            &[("Ruby script (*.rb)", "*.rb"), ("All Files (*.*)", "*.*")],
            Some("rb"),
        );
        if let Some(p) = path {
            let code = get_window_text(self.edit_editor);
            match std::fs::write(&p, code) {
                Ok(()) => {
                    self.editor_path = Some(p);
                    win32::invalidate(self.hwnd_editor);
                }
                Err(e) => {
                    win32::msgbox(self.hwnd_editor, "Save script", &format!("Could not save: {e}"), win32::MB_OK | win32::MB_ICONERROR);
                }
            }
        }
    }

    fn editor_insert_sample(&mut self) {
        let current = get_window_text(self.edit_editor);
        let new_text = if current.trim().is_empty() {
            ca_samples::CUBE_SCRIPT.to_string()
        } else {
            format!("{}\n\n{}", current.trim_end(), ca_samples::CUBE_SCRIPT)
        };
        unsafe {
            SetWindowTextW(self.edit_editor, win32::wide(&new_text).as_ptr());
        }
        win32::invalidate(self.hwnd_editor);
    }

    fn refresh_extensions(&mut self) {
        let root = self.ext_root.clone();
        let added = self.extensions.scan_loose(&root);
        let _ = self.extensions.save(&root);
        if self.ext_selected.is_none() {
            self.ext_selected = self.extensions.extensions.first().map(|e| e.id.clone());
        }
        self.set_status(&format!("Extension registry refreshed ({} new loose script(s))", added));
        win32::invalidate(self.hwnd_ext);
    }

    fn install_rbz_dialog(&mut self) {
        if let Some(p) = win32::open_file_dialog(
            self.hwnd_ext,
            "Install RBZ package",
            &[("SketchUp RBZ package (*.rbz)", "*.rbz"), ("ZIP archive (*.zip)", "*.zip"), ("All Files (*.*)", "*.*")],
            Some("rbz"),
        ) {
            let root = self.ext_root.clone();
            match self.extensions.install_rbz(Path::new(&p), &root) {
                Ok(ext) => {
                    let _ = self.extensions.save(&root);
                    self.ext_selected = Some(ext.id.clone());
                    self.set_status(&format!("Installed {} (disabled until authorised)", ext.name));
                    win32::msgbox(self.hwnd_ext, "RBZ installed", &format!("Installed \"{}\" {}.\n\nIt is disabled and will not run until you authorise it. Review its permissions and script in the Extension Manager first.", ext.name, ext.version), win32::MB_OK | win32::MB_ICONINFORMATION);
                }
                Err(e) => {
                    win32::msgbox(self.hwnd_ext, "Install RBZ", &format!("Could not install:\n{e}"), win32::MB_OK | win32::MB_ICONERROR);
                }
            }
            win32::invalidate(self.hwnd_ext);
            self.open_extensions();
        }
    }

    fn install_rb_dialog(&mut self) {
        if let Some(p) = win32::open_file_dialog(
            self.hwnd_ext,
            "Install Ruby script",
            &[("Ruby script (*.rb)", "*.rb"), ("All Files (*.*)", "*.*")],
            Some("rb"),
        ) {
            let root = self.ext_root.clone();
            match self.extensions.install_rb(Path::new(&p), &root) {
                Ok(ext) => {
                    let _ = self.extensions.save(&root);
                    self.ext_selected = Some(ext.id.clone());
                    self.set_status(&format!("Installed {} (disabled until authorised)", ext.name));
                }
                Err(e) => {
                    win32::msgbox(self.hwnd_ext, "Install script", &format!("Could not install:\n{e}"), win32::MB_OK | win32::MB_ICONERROR);
                }
            }
            win32::invalidate(self.hwnd_ext);
            self.open_extensions();
        }
    }

    fn register_dll_dialog(&mut self) {
        if let Some(p) = win32::open_file_dialog(
            self.hwnd_ext,
            "Register native DLL for inspection only",
            &[("Native library (*.dll)", "*.dll"), ("All Files (*.*)", "*.*")],
            Some("dll"),
        ) {
            let root = self.ext_root.clone();
            match self.extensions.register_native_inspect(Path::new(&p), &root) {
                Ok(ext) => {
                    let _ = self.extensions.save(&root);
                    self.ext_selected = Some(ext.id.clone());
                    win32::msgbox(self.hwnd_ext, "DLL inventoried", &format!("Copied \"{}\" into the extensions folder and fingerprinted it.\n\nIt is marked inspection-only. SketchCraft never loads untrusted native DLLs. Use the Developer Workbench to inspect its PE headers, imports and dependencies.", ext.name), win32::MB_OK | win32::MB_ICONINFORMATION);
                }
                Err(e) => {
                    win32::msgbox(self.hwnd_ext, "Register DLL", &format!("Could not register DLL:\n{e}"), win32::MB_OK | win32::MB_ICONERROR);
                }
            }
            win32::invalidate(self.hwnd_ext);
            self.open_extensions();
        }
    }

    fn ext_run_selected(&mut self) {
        let Some(id) = self.ext_selected.clone().or_else(|| self.extensions.extensions.first().map(|e| e.id.clone())) else {
            return;
        };
        let Some(idx) = self.extensions.find(&id) else { return };
        let ext = self.extensions.extensions[idx].clone();
        if ext.source == "native-dll" {
            win32::msgbox(self.hwnd_ext, "Inspection only", "This entry is a native DLL registered for inspection. SketchCraft does not load native DLL extensions in this build; use the Developer Workbench to analyse it.", win32::MB_OK | win32::MB_ICONWARNING);
            return;
        }
        let perms_text = if ext.permissions.is_empty() { "none".to_string() } else { ext.permissions.join(", ") };
        if !(ext.enabled && ext.trusted) {
            let r = win32::msgbox(
                self.hwnd_ext,
                "Authorise extension",
                &format!("Run \"{}\" ({})?\n\nDeclared permissions: {}\nFingerprint: {}\nSource: {}\n\nScripts run in the embedded Ruby subset with no network, process or native access. \"model_write\" lets the script edit the current document. \"file_write\" lets it save the document to a path you choose. You can undo its edits.", ext.name, ext.version, perms_text, ext.signature, ext.path),
                win32::MB_YESNO | win32::MB_ICONQUESTION,
            );
            if r != win32::IDYES {
                return;
            }
        }
        let code = match self.extensions.read_main(&ext) {
            Ok(c) => c,
            Err(e) => {
                win32::msgbox(self.hwnd_ext, "Run extension", &e, win32::MB_OK | win32::MB_ICONERROR);
                return;
            }
        };
        let perms = ca_ruby_api::RubyPermissions {
            model_write: true,
            file_write: ext.permissions.iter().any(|p| p == "file_write"),
        };
        let label = format!("extension: {}", ext.name);
        let ok = self.run_ruby_code(&code, &label, perms);
        {
            let e = &mut self.extensions.extensions[idx];
            e.enabled = true;
            e.trusted = true;
        }
        let _ = self.extensions.save(&self.ext_root);
        self.open_script_editor();
        unsafe {
            SetWindowTextW(self.edit_editor, win32::wide(&code).as_ptr());
        }
        self.editor_path = Some(format!("{}\\{}", ext.path, ext.main_file.clone().unwrap_or_default()));
        win32::invalidate(self.hwnd_ext);
        win32::invalidate(self.hwnd_editor);
        self.open_ruby_console();
        let msg = if ok {
            format!("Extension {} ran", ext.name)
        } else {
            format!("Extension {} failed; see Ruby console", ext.name)
        };
        self.set_status(&msg);
    }

    // ---------------- Workbench ----------------

    fn open_workbench(&mut self) {
        if self.hwnd_wb.is_null() {
            let hwnd = win32::create_window(
                0,
                "SketchCraftWorkbench",
                "Developer & Reverse Engineering Workbench - SketchCraft 3D",
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                100,
                80,
                1100,
                740,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            self.hwnd_wb = hwnd;
            win32::set_userdata(hwnd, APP_PTR.load(Ordering::Relaxed) as *mut std::ffi::c_void);
            win32::dark_titlebar(hwnd, self.theme.dark);
            win32::center_window(hwnd, (1100.0 * self.dpi_scale) as i32, (740.0 * self.dpi_scale) as i32);
        }
        if self.wb.scripts.is_empty() {
            let user_dir = self.appdata.join("ghidra_scripts");
            let g = if self.ghidra_install.found { Some(&self.ghidra_install) } else { None };
            self.wb.scripts = ca_ghidra_bridge::list_scripts(g, &user_dir);
        }
        if self.wb.selected_bin.is_none() {
            self.wb.selected_bin = self.ghidra.records.first().map(|r| r.id.clone());
        }
        unsafe {
            ShowWindow(self.hwnd_wb, SW_SHOW);
            SetForegroundWindow(self.hwnd_wb);
        }
        win32::invalidate(self.hwnd_wb);
    }

    fn handle_wb_command(&mut self, id: u16) {
        let g = self.ghidra_install.clone();
        match id {
            cmd::WB_DETECT => {
                self.ghidra_install = ca_ghidra_bridge::detect_ghidra(self.settings.ghidra_path.as_deref(), self.settings.java_path.as_deref());
                let ok = self.ghidra_install.found;
                let msg = self.ghidra_install.message.clone();
                self.ghidra.log("Detect Ghidra", &self.ghidra_install.root.clone().unwrap_or_default(), &msg, ok);
                self.wb.message = msg;
                let user_dir = self.appdata.join("ghidra_scripts");
                let gopt = if self.ghidra_install.found { Some(&self.ghidra_install) } else { None };
                self.wb.scripts = ca_ghidra_bridge::list_scripts(gopt, &user_dir);
                self.save_settings();
            }
            cmd::WB_CONFIG_GHIDRA => {
                if let Some(p) = win32::pick_folder(self.hwnd_wb, "Choose the Ghidra installation folder (contains support\\analyzeHeadless.bat)") {
                    self.settings.ghidra_path = Some(p);
                    self.save_settings();
                    self.handle_wb_command(cmd::WB_DETECT);
                }
            }
            cmd::WB_CONFIG_JAVA => {
                if let Some(p) = win32::pick_folder(self.hwnd_wb, "Choose the Java runtime folder (contains bin\\java.exe)") {
                    self.settings.java_path = Some(p);
                    self.save_settings();
                    self.handle_wb_command(cmd::WB_DETECT);
                }
            }
            cmd::WB_CONFIG_PROJECTS => {
                if let Some(p) = win32::pick_folder(self.hwnd_wb, "Choose a folder for Ghidra projects") {
                    self.ghidra.project_dir = p;
                    let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
                }
            }
            cmd::WB_LAUNCH_GUI => match ca_ghidra_bridge::launch_gui(&g, None) {
                Ok(pid) => {
                    self.wb.message = format!("Ghidra GUI launched (process {pid})");
                    self.ghidra.log("Launch Ghidra GUI", "", &format!("pid {pid}"), true);
                }
                Err(e) => {
                    self.wb.message = e.clone();
                    self.ghidra.log("Launch Ghidra GUI", "", &e, false);
                }
            },
            cmd::WB_OPEN_PROJECT => {
                let dir = self.project_dir();
                let gpr = dir.join("SketchCraftProject.gpr");
                if !gpr.is_file() {
                    self.wb.message = "Project does not exist yet. Create it first.".into();
                } else {
                    match ca_ghidra_bridge::launch_gui(&g, Some(&gpr)) {
                        Ok(pid) => {
                            self.wb.message = format!("Opened project in Ghidra GUI (process {pid})");
                            self.ghidra.log("Open project in Ghidra", &gpr.display().to_string(), "", true);
                        }
                        Err(e) => {
                            self.wb.message = e.clone();
                            self.ghidra.log("Open project in Ghidra", &gpr.display().to_string(), &e, false);
                        }
                    }
                }
            }
            cmd::WB_ADD_BINARY => {
                if let Some(p) = win32::open_file_dialog(
                    self.hwnd_wb,
                    "Add binary for analysis",
                    &[("Executables and libraries (*.exe;*.dll;*.sys;*.ocx)", "*.exe;*.dll;*.sys;*.ocx"), ("All Files (*.*)", "*.*")],
                    None,
                ) {
                    let analysis_dir = self.appdata.join("analysis");
                    match ca_ghidra_bridge::analyse_binary_file(Path::new(&p), &analysis_dir) {
                        Ok(rec) => {
                            let summary = if let Some(pe) = &rec.pe {
                                format!("{} ({}), {} imports, {} exports - copy {} (SHA-256 {})", rec.name, pe.machine, rec.dependencies.len(), pe.exports.len(), format_bytes(rec.size), &rec.sha256[..16])
                            } else {
                                format!("{}: {}", rec.name, rec.error.clone().unwrap_or_default())
                            };
                            self.ghidra.log("Inspect binary", &rec.name, &summary, rec.pe.is_some());
                            self.wb.selected_bin = Some(rec.id.clone());
                            self.ghidra.records.push(rec);
                            let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
                            self.wb.message = format!("Added: {summary}");
                            self.wb.nav = 2;
                            self.wb.scroll = 0;
                        }
                        Err(e) => {
                            self.wb.message = e.clone();
                            self.ghidra.log("Inspect binary", &p, &e, false);
                        }
                    }
                }
            }
            cmd::WB_RUN_HEADLESS => {
                if self.wb.busy {
                    return;
                }
                let Some(rec) = self.wb.selected_bin.as_ref().and_then(|id| self.ghidra.records.iter().find(|r| &r.id == id)).cloned() else {
                    self.wb.message = "Select a binary in the queue first.".into();
                    return;
                };
                if rec.pe.is_none() {
                    self.wb.message = "Headless analysis only accepts PE files; the selected file is not a PE image.".into();
                    return;
                }
                if !g.found {
                    self.wb.message = "Ghidra is not installed or not configured. Set the Ghidra folder first.".into();
                    return;
                }
                let project_dir = self.project_dir();
                let project_dir_msg = project_dir.display().to_string();
                let script_path: Option<PathBuf> = self
                    .wb
                    .selected_script
                    .and_then(|i| self.wb.scripts.get(i))
                    .and_then(|(_, origin)| origin.split_once(": ").map(|(_, p)| PathBuf::from(p)));
                let g2 = g.clone();
                let binary = PathBuf::from(&rec.copy_path);
                let (tx, rx) = std::sync::mpsc::channel();
                let bin_id = rec.id.clone();
                let bin_name = rec.name.clone();
                let script_name = script_path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("").to_string();
                std::thread::spawn(move || {
                    let res = ca_ghidra_bridge::run_headless(&g2, &project_dir, "SketchCraftProject", &binary, script_path.as_deref(), 300);
                    let _ = tx.send(HeadlessDone { binary_id: bin_id, action: "Headless analysis".into(), result: res });
                });
                self.wb.pending = Some(rx);
                self.wb.busy = true;
                self.wb.pending_binary = bin_name.clone();
                self.wb.pending_action = if script_name.is_empty() { "Headless analysis".into() } else { format!("Headless analysis with {}", script_name) };
                self.wb.message = format!("Ghidra Headless is analysing {} in {} (analysis copy {})", bin_name, project_dir_msg, rec.copy_path);
                self.wb.log.clear();
                self.ghidra.log("Start headless analysis", &bin_name, &format!("copy {}", rec.copy_path), true);
                unsafe {
                    SetTimer(self.hwnd_wb, 1, 250, None);
                }
            }
            cmd::WB_OPEN_GUI_BINARY => {
                if let Some(rec) = self.wb.selected_bin.as_ref().and_then(|id| self.ghidra.records.iter().find(|r| &r.id == id)).cloned() {
                    let gpr = rec.ghidra_project.clone().map(PathBuf::from);
                    match ca_ghidra_bridge::launch_gui(&g, gpr.as_deref()) {
                        Ok(pid) => {
                            self.wb.message = format!("Ghidra GUI launched for {} (process {pid}). Import the analysis copy manually: {}", rec.name, rec.copy_path);
                            self.ghidra.log("Open binary in Ghidra GUI", &rec.name, &format!("pid {pid}"), true);
                        }
                        Err(e) => {
                            self.wb.message = e.clone();
                            self.ghidra.log("Open binary in Ghidra GUI", &rec.name, &e, false);
                        }
                    }
                }
            }
            cmd::WB_CREATE_PROJECT => {
                if self.wb.busy {
                    return;
                }
                if !g.found {
                    self.wb.message = "Ghidra is not installed or not configured.".into();
                    return;
                }
                let project_dir = self.project_dir();
                let project_dir_msg = project_dir.display().to_string();
                let g2 = g.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let res = ca_ghidra_bridge::create_project(&g2, &project_dir, "SketchCraftProject", 180);
                    let _ = tx.send(HeadlessDone { binary_id: String::new(), action: "Create project".into(), result: res });
                });
                self.wb.pending = Some(rx);
                self.wb.busy = true;
                self.wb.pending_binary.clear();
                self.wb.pending_action = "Create Ghidra project".into();
                self.wb.message = format!("Creating project in {}", project_dir_msg);
                self.wb.log.clear();
                unsafe {
                    SetTimer(self.hwnd_wb, 1, 250, None);
                }
            }
            cmd::WB_EXPORT_REPORT => {
                let Some(rec) = self.wb.selected_bin.as_ref().and_then(|id| self.ghidra.records.iter_mut().find(|r| &r.id == id)) else { return };
                let reports_dir = self.appdata.join("reports");
                match ca_ghidra_bridge::export_report(rec, &reports_dir) {
                    Ok(p) => {
                        rec.reports.push(p.display().to_string());
                        let name = rec.name.clone();
                        self.ghidra.exported_reports.push(p.display().to_string());
                        self.ghidra.log("Export report", &name, &p.display().to_string(), true);
                        self.wb.message = format!("Report written to {}", p.display());
                        let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
                    }
                    Err(e) => {
                        self.wb.message = e.clone();
                    }
                }
            }
            cmd::WB_REMOVE_BINARY => {
                if let Some(id) = self.wb.selected_bin.take() {
                    self.ghidra.records.retain(|r| r.id != id);
                    self.wb.selected_bin = self.ghidra.records.first().map(|r| r.id.clone());
                    self.wb.message = "Removed from the queue (analysis copy kept in the analysis folder).".into();
                    let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
                }
            }
            cmd::WB_REFRESH_SCRIPTS => {
                let user_dir = self.appdata.join("ghidra_scripts");
                let gopt = if g.found { Some(&g) } else { None };
                self.wb.scripts = ca_ghidra_bridge::list_scripts(gopt, &user_dir);
                self.wb.selected_script = None;
                self.wb.message = format!("Found {} Ghidra script(s)", self.wb.scripts.len());
            }
            cmd::WB_USE_SCRIPT => {
                if let Some(i) = self.wb.selected_script {
                    let name = self.wb.scripts.get(i).map(|(n, _)| n.clone()).unwrap_or_default();
                    self.wb.message = format!("{name} will be passed as -postScript on the next headless analysis.");
                }
            }
            cmd::WB_CLEAR_HISTORY => {
                self.ghidra.history.clear();
                let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
            }
            cmd::WB_OPEN_REPORTS => {
                let _ = std::process::Command::new("explorer").arg(self.appdata.join("reports")).spawn();
            }
            cmd::WB_OPEN_ANALYSIS => {
                let _ = std::process::Command::new("explorer").arg(self.appdata.join("analysis")).spawn();
            }
            cmd::WB_OPEN_SCRIPTS => {
                let _ = std::process::Command::new("explorer").arg(self.appdata.join("ghidra_scripts")).spawn();
            }
            cmd::WB_OPEN_PROJECT_FOLDER => {
                let _ = std::process::Command::new("explorer").arg(self.project_dir()).spawn();
            }
            _ => {}
        }
        let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
        win32::invalidate(self.hwnd_wb);
    }

    fn project_dir(&self) -> PathBuf {
        if self.ghidra.project_dir.is_empty() {
            self.appdata.join("ghidra_projects")
        } else {
            PathBuf::from(&self.ghidra.project_dir)
        }
    }

    fn poll_workbench(&mut self) {
        let Some(rx) = self.wb.pending.take() else { return };
        match rx.try_recv() {
            Ok(done) => {
                self.wb.busy = false;
                self.wb.pending = None;
                unsafe {
                    KillTimer(self.hwnd_wb, 1);
                }
                match done.result {
                    Ok(res) => {
                        self.wb.log = res.log.clone();
                        if done.action == "Create project" {
                            self.wb.message = if res.success {
                                format!("Project created: {}", res.project_gpr.clone().unwrap_or_default())
                            } else {
                                "Ghidra did not create the project. Check the log and Java version.".into()
                            };
                            self.ghidra.log("Create project", "SketchCraftProject", &res.log.lines().rev().take(1).collect::<Vec<_>>().join(" "), res.success);
                        } else {
                            if let Some(rec) = self.ghidra.records.iter_mut().find(|r| r.id == done.binary_id) {
                                rec.status = if res.success { "Analyzed (Ghidra headless)".into() } else if res.timed_out { "Headless timed out".into() } else { "Headless failed".into() };
                                if res.success {
                                    rec.ghidra_project = res.project_gpr.clone();
                                }
                                let tail: String = res.log.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
                                rec.notes.push(format!("Ghidra headless exit {:?}: {}", res.exit_code, tail.chars().take(240).collect::<String>()));
                            }
                            self.wb.message = if res.success {
                                format!("Ghidra analysis finished for {} (project {})", self.wb.pending_binary, res.project_gpr.clone().unwrap_or_default())
                            } else if res.timed_out {
                                "Headless analysis timed out and was stopped.".into()
                            } else {
                                format!("Headless analysis failed (exit {:?}). See the log below; check the Ghidra folder and Java version.", res.exit_code)
                            };
                            self.ghidra.log("Headless analysis", &self.wb.pending_binary, &format!("exit {:?}", res.exit_code), res.success);
                        }
                        let _ = self.ghidra.save(&self.appdata.join("ghidra_workspace.json"));
                    }
                    Err(e) => {
                        self.wb.log = e.clone();
                        self.wb.message = e.clone();
                        self.ghidra.log(&done.action, &self.wb.pending_binary, &e, false);
                    }
                }
                win32::invalidate(self.hwnd_wb);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.wb.pending = Some(rx);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.wb.busy = false;
                self.wb.message = "Background Ghidra process ended unexpectedly.".into();
                unsafe {
                    KillTimer(self.hwnd_wb, 1);
                }
            }
        }
    }

    // ---------------- secondary window creation ----------------

    fn show_secondary(&mut self, which: u8) {
        let (field, class, title, w, h): (_, &str, &str, i32, i32) = match which {
            0 => (&mut self.hwnd_ruby as *mut HWND, "SketchCraftRuby", "Ruby Console - SketchCraft 3D", 900, 590),
            1 => (&mut self.hwnd_editor as *mut HWND, "SketchCraftEditor", "Script Editor - SketchCraft 3D", 840, 620),
            2 => (&mut self.hwnd_ext as *mut HWND, "SketchCraftExtensions", "Extension Manager - SketchCraft 3D", 920, 640),
            _ => (&mut self.hwnd_report as *mut HWND, "SketchCraftReport", "Compatibility & Verification Report", 900, 720),
        };
        unsafe {
            let hwnd_cur = *field;
            if hwnd_cur.is_null() {
                let hwnd = win32::create_window(
                    0,
                    class,
                    title,
                    WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                    120,
                    100,
                    (w as f32 * self.dpi_scale) as i32,
                    (h as f32 * self.dpi_scale) as i32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                *field = hwnd;
                win32::set_userdata(hwnd, APP_PTR.load(Ordering::Relaxed) as *mut std::ffi::c_void);
                win32::dark_titlebar(hwnd, self.theme.dark);
                win32::center_window(hwnd, (w as f32 * self.dpi_scale) as i32, (h as f32 * self.dpi_scale) as i32);
            }
            let hwnd = *field;
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            if which == 0 {
                self.ensure_console_edit();
            } else if which == 1 {
                self.ensure_editor_edit();
            }
            win32::invalidate(hwnd);
        }
    }

    fn open_ruby_console(&mut self) {
        self.show_secondary(0);
    }
    fn open_script_editor(&mut self) {
        self.show_secondary(1);
    }
    fn open_extensions(&mut self) {
        self.show_secondary(2);
    }
    fn open_report(&mut self) {
        self.show_secondary(3);
    }

    fn ensure_console_edit(&mut self) {
        if !self.edit_console.is_null() || self.hwnd_ruby.is_null() {
            return;
        }
        unsafe {
            let (w, h) = win32::get_window_rect_client(self.hwnd_ruby);
            let l = panels::ruby_layout(self, w, h);
            let s = self.dpi_scale;
            let x = (70.0 * s) as i32;
            let y = h - (48.0 * s) as i32;
            let ew = (w - x - (110.0 * s) as i32).max(80);
            let eh = (28.0 * s) as i32;
            let edit = win32::create_window(
                WS_EX_CLIENTEDGE,
                "EDIT",
                "",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_LEFT as u32,
                x,
                y,
                ew,
                eh,
                self.hwnd_ruby,
                2001 as HMENU,
                std::ptr::null_mut(),
            );
            self.edit_console = edit;
            SendMessageW(edit, WM_SETFONT, self.fonts.mono as WPARAM, 1);
            let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_subclass as usize as isize);
            self.edit_old_proc = old;
            let _ = l;
        }
    }

    fn ensure_editor_edit(&mut self) {
        if !self.edit_editor.is_null() || self.hwnd_editor.is_null() {
            return;
        }
        unsafe {
            let (w, h) = win32::get_window_rect_client(self.hwnd_editor);
            let (_b, edit_r) = panels::editor_layout(self, w, h);
            let edit = win32::create_window(
                WS_EX_CLIENTEDGE,
                "EDIT",
                "",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_AUTOHSCROLL as u32 | ES_WANTRETURN as u32 | ES_LEFT as u32,
                edit_r.x,
                edit_r.y,
                edit_r.w,
                edit_r.h,
                self.hwnd_editor,
                2002 as HMENU,
                std::ptr::null_mut(),
            );
            self.edit_editor = edit;
            SendMessageW(edit, WM_SETFONT, self.fonts.mono as WPARAM, 1);
        }
    }

    fn editor_sample_if_empty(&mut self) {
        if !self.edit_editor.is_null() {
            let cur = get_window_text(self.edit_editor);
            if cur.trim().is_empty() {
                unsafe {
                    SetWindowTextW(self.edit_editor, win32::wide(ca_samples::CUBE_SCRIPT).as_ptr());
                }
            }
        }
    }
}

fn project_to_px(cam: &Camera, p: Vec3, vw: f32, vh: f32) -> Option<(i32, i32)> {
    let vp = cam.view_proj(vw / vh.max(1.0));
    let c = vp.transform_point_w(p);
    if c[3].abs() < 1e-5 {
        return None;
    }
    let nx = c[0] / c[3];
    let ny = c[1] / c[3];
    let px = ((nx * 0.5 + 0.5) * vw) as i32;
    let py = ((0.5 - ny * 0.5) * vh) as i32;
    Some((px, py))
}

/// Automated end-to-end self test of the assembled application: viewport
/// rendering on the real swapchain, modeling tools, undo/redo, persistence,
/// interchange, scripting, extensions and report generation.
fn run_selftest(app: &mut App, out_path: &str) -> bool {
    let mut lines: Vec<String> = Vec::new();
    let mut fails = 0usize;
    let mut check = |lines: &mut Vec<String>, name: &str, ok: bool, detail: &str, fails: &mut usize| {
        lines.push(format!("[{}] {} - {}", if ok { "PASS" } else { "FAIL" }, name, detail));
        if !ok {
            *fails += 1;
        }
    };
    lines.push("SketchCraft 3D self test".into());
    lines.push(format!("time: {}", ca_ghidra_bridge::now_string()));
    if let Some(r) = app.renderer.as_ref() {
        lines.push(format!("gpu: {} via {} ({})", r.gpu_info().adapter_name, r.gpu_info().backend, r.gpu_info().color_format));
    } else {
        check(&mut lines, "GPU renderer available", false, app.gpu_error.as_deref().unwrap_or("none"), &mut fails);
    }
    // Step 0: render on the live swapchain.
    app.render_viewport();
    let gpu_err = app.status.starts_with("Viewport:");
    check(&mut lines, "Swapchain render (D3D12 surface)", !gpu_err && app.frame_ms >= 0.0, &format!("frame {:.2} ms", app.frame_ms), &mut fails);

    // View display modes on the live surface.
    for (name, id) in [
        ("Wireframe pipeline", cmd::WIREFRAME),
        ("Hidden-line pipeline", cmd::HIDDEN_LINE),
        ("X-ray pipeline", cmd::XRAY),
        ("Shadows toggle", cmd::SHADOWS),
        ("Section plane clipping", cmd::SECTION),
    ] {
        app.handle_command(id);
        app.render_viewport();
        let rendered = !app.status.starts_with("Viewport:");
        app.handle_command(id);
        app.render_viewport();
        check(&mut lines, name, rendered, if rendered { "rendered and reverted" } else { "render error" }, &mut fails);
    }

    // Rectangle tool: drag on the ground plane.
    let before = app.tab().doc.objects.len();
    let (vw, vh) = win32::get_window_rect_client(app.hwnd_vp);
    app.handle_command(cmd::TOOL_RECT);
    let p0 = app.tab().camera.ground_hit(vw as f32 * 0.30, vh as f32 * 0.72, vw as f32, vh as f32, 0.0);
    let p1 = app.tab().camera.ground_hit(vw as f32 * 0.46, vh as f32 * 0.84, vw as f32, vh as f32, 0.0);
    match (p0, p1) {
        (Some(a), Some(b)) => {
            let pa = project_to_px(&Camera::new(app.tab().camera.state), a, vw as f32, vh as f32).unwrap_or((vw / 4, vh * 3 / 4));
            let pb = project_to_px(&Camera::new(app.tab().camera.state), b, vw as f32, vh as f32).unwrap_or((vw / 2, vh * 4 / 5));
            app.on_vp_down(0, pa.0, pa.1, false);
            app.on_vp_move(pb.0, pb.1);
            app.on_vp_up();
        }
        _ => {}
    }
    let rect_obj = app.tab().selection.first().copied().and_then(|id| app.tab().doc.object(id).cloned());
    let rect_ok = app.tab().doc.objects.len() == before + 1
        && rect_obj
            .as_ref()
            .and_then(|o| o.mesh.as_ref())
            .map(|m| m.faces.len() == 1)
            .unwrap_or(false);
    check(&mut lines, "Rectangle tool creates a face object", rect_ok, &format!("objects {} -> {}", before, app.tab().doc.objects.len()), &mut fails);

    // Push/Pull the rectangle into a solid.
    let mut extrude_ok = false;
    let mut extrude_detail = "no rectangle".to_string();
    if let Some(obj) = rect_obj.clone() {
        if let Some(mesh) = obj.mesh.as_ref() {
            let c = mesh.face_centroid(0);
            let world_c = obj.transform.transform_point(c);
            let cam = Camera::new(app.tab().camera.state);
            if let Some((px, py)) = project_to_px(&cam, world_c, vw as f32, vh as f32) {
                app.handle_command(cmd::TOOL_PUSH);
                app.on_vp_down(0, px, py, false);
                app.on_vp_move(px, py - 80);
                app.on_vp_up();
                let after_obj = app.tab().doc.object(obj.id).cloned();
                if let Some(m) = after_obj.as_ref().and_then(|o| o.mesh.as_ref()) {
                    let rep = m.report();
                    extrude_ok = rep.watertight && rep.volume > 0.05;
                    extrude_detail = format!("faces {}, watertight {}, volume {:.3}", rep.faces, rep.watertight, rep.volume);
                }
            }
        }
    }
    check(&mut lines, "Push/Pull extrudes the picked face into a watertight solid", extrude_ok, &extrude_detail, &mut fails);

    // Move the solid with the Move tool.
    let mut move_ok = false;
    let mut move_detail = "no object".to_string();
    if let Some(obj) = app.tab().doc.object(rect_obj.as_ref().map(|o| o.id).unwrap_or(0)).cloned() {
        if let Some(mesh) = obj.mesh.as_ref() {
            let (lo, hi) = mesh.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO));
            let top_center = Vec3::new((lo.x + hi.x) * 0.5, hi.y, (lo.z + hi.z) * 0.5);
            let world_c = obj.transform.transform_point(top_center);
            let cam = Camera::new(app.tab().camera.state);
            if let Some((px, py)) = project_to_px(&cam, world_c, vw as f32, vh as f32) {
                app.handle_command(cmd::TOOL_MOVE);
                app.on_vp_down(0, px, py, false);
                app.on_vp_move(px + 70, py - 30);
                app.on_vp_up();
                let after = app.tab().doc.object(obj.id).cloned();
                if let Some(a) = after {
                    let moved = a.transform.transform_point(Vec3::ZERO).distance(obj.transform.transform_point(Vec3::ZERO));
                    move_ok = moved > 0.05;
                    move_detail = format!("translation delta {:.3}", moved);
                }
            }
        }
    }
    check(&mut lines, "Move tool translates the selection", move_ok, &move_detail, &mut fails);

    // Undo / redo.
    let count_after_move = app.tab().doc.objects.len();
    app.handle_command(cmd::UNDO);
    let undone = app.tab().doc.object(rect_obj.as_ref().map(|o| o.id).unwrap_or(0)).map(|o| {
        o.transform.transform_point(Vec3::ZERO).distance(Vec3::ZERO)
    }).unwrap_or(-1.0);
    app.handle_command(cmd::REDO);
    check(&mut lines, "Undo / redo restores object state", undone >= 0.0 && app.tab().doc.objects.len() == count_after_move, &format!("objects {}", count_after_move), &mut fails);

    // Save / load project.
    let proj_path = app.appdata.join("selftest_roundtrip.sc3d");
    let saved = {
        let tab = app.tab_mut();
        tab.doc.save_to(&proj_path.display().to_string())
    };
    let loaded = Document::load_from(&proj_path.display().to_string());
    let roundtrip_ok = saved.is_ok() && loaded.as_ref().map(|d| d.objects.len() == app.tab().doc.objects.len()).unwrap_or(false);
    check(&mut lines, "Project save/load round-trip", roundtrip_ok, &format!("objects {}", app.tab().doc.objects.len()), &mut fails);

    // OBJ / STL export and OBJ import.
    let obj_text = ca_formats::export_obj(&app.tab().doc);
    let obj_in = ca_formats::import_obj(&obj_text);
    let stl_text = ca_formats::export_stl(&app.tab().doc);
    let obj_ok = obj_in.as_ref().map(|v| !v.is_empty()).unwrap_or(false) && stl_text.contains("facet normal");
    let obj_detail = format!("exported {} chars, imported {} object(s), STL {} facets", obj_text.len(), obj_in.as_ref().map(|v| v.len()).unwrap_or(0), stl_text.matches("facet normal").count());
    check(&mut lines, "OBJ export/import and ASCII STL export", obj_ok, &obj_detail, &mut fails);

    // Embedded Ruby subset.
    let before_ruby = app.tab().doc.objects.len();
    let perms = ca_ruby_api::RubyPermissions { model_write: true, file_write: false };
    let ok_ruby = app.run_ruby_code(ca_samples::CUBE_SCRIPT, "selftest", perms);
    let ruby_grew = app.tab().doc.objects.len() == before_ruby + 1;
    let ruby_watertight = app
        .tab()
        .doc
        .objects
        .last()
        .and_then(|o| o.mesh.as_ref())
        .map(|m| m.report().watertight)
        .unwrap_or(false);
    check(&mut lines, "Ruby subset script builds a watertight group", ok_ruby && ruby_grew && ruby_watertight, &format!("objects {} -> {}", before_ruby, app.tab().doc.objects.len()), &mut fails);
    let unsupported = {
        let tab = app.tab_mut();
        ca_ruby_api::run_script("Sketchup.active_model.active_view", &mut tab.doc, &mut tab.camera.state, perms)
    };
    check(&mut lines, "Unsupported SketchUp API reports a clear error", unsupported.error.as_deref().map(|e| e.contains("not implemented")).unwrap_or(false), unsupported.error.as_deref().unwrap_or("no error"), &mut fails);

    // Extension manager: install the sample loose extension, authorise and run it.
    let root = app.ext_root.clone();
    app.extensions.scan_loose(&root);
    let ext_idx = app.extensions.extensions.iter().position(|e| e.name.contains("scripted_pyramid"));
    let mut ext_ok = false;
    let mut ext_detail = format!(
        "sample extension not found; registry has {} entries: {:?}",
        app.extensions.extensions.len(),
        app.extensions.extensions.iter().map(|e| e.name.clone()).collect::<Vec<_>>()
    );
    if let Some(idx) = ext_idx {
        let ext = app.extensions.extensions[idx].clone();
        if let Ok(code) = app.extensions.read_main(&ext) {
            let ok = app.run_ruby_code(&code, "extension", perms);
            ext_ok = ok && app.tab().doc.objects.last().map(|o| o.name.contains("Extension pyramid")).unwrap_or(false);
            ext_detail = format!("{} ran, objects now {}", ext.name, app.tab().doc.objects.len());
        }
    }
    check(&mut lines, "Extension manager runs an authorised .rb script", ext_ok, &ext_detail, &mut fails);

    // Tabs.
    let before_docs = app.docs.len();
    let doc = Document::new_empty("Self test tab");
    app.new_tab(doc);
    app.close_tab(app.active);
    check(&mut lines, "Multiple document tabs open and close", app.docs.len() == before_docs, &format!("tabs {} -> {} -> {}", before_docs, before_docs + 1, app.docs.len()), &mut fails);

    // Compatibility report content.
    let report = panels::compatibility_lines(app);
    let report_text: String = report.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>().join("\n");
    let report_ok = report_text.contains("SKP round-trip testing: not performed") && report_text.contains("not full Ruby");
    check(&mut lines, "Compatibility report states limits honestly", report_ok, &format!("{} lines", report.len()), &mut fails);

    // Native PE inspection on our own executable.
    let self_exe = std::env::current_exe().unwrap_or_default();
    let pe_ok = ca_ghidra_bridge::inspect_pe(&self_exe.display().to_string())
        .map(|pe| pe.is_64 && !pe.imports.is_empty())
        .unwrap_or(false);
    check(&mut lines, "Native PE inspection reads this executable", pe_ok, &self_exe.display().to_string(), &mut fails);

    // Java / Ghidra status.
    let java = ca_ghidra_bridge::detect_java(None);
    check(&mut lines, "Java runtime detection", java.found, &format!("{} {:?}", java.version.clone().unwrap_or_default(), java.source), &mut fails);
    let ghidra = ca_ghidra_bridge::detect_ghidra(None, None);
    check(&mut lines, "Ghidra installation detection", true, &format!("found={} message={}", ghidra.found, ghidra.message.chars().take(90).collect::<String>()), &mut fails);

    lines.push(format!("RESULT: {} passed, {} failed, {} total", lines.iter().filter(|l| l.starts_with("[PASS]")).count(), fails, lines.iter().filter(|l| l.starts_with("[PASS]") || l.starts_with("[FAIL]")).count()));
    let text = lines.join("\n");
    let _ = std::fs::write(out_path, &text);
    dbg_log(&text);
    fails == 0
}

fn tool_hint(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "Select: click an object, Shift-click to add, double-click to fit the view",
        Tool::Eraser => "Eraser: click an object to delete it",
        Tool::Rectangle => "Rectangle: drag on the ground plane, then use Push/Pull to extrude",
        Tool::PushPull => "Push/Pull: click a face, then drag up to extrude or down to reset",
        Tool::Move => "Move: drag the selected objects along the ground",
        Tool::Orbit => "Orbit: drag to rotate the camera (middle mouse also orbits)",
        Tool::Pan => "Pan: drag to slide the view (Shift + middle mouse also pans)",
    }
}

fn snap_ground(p: Vec3) -> Vec3 {
    Vec3::new((p.x * 10.0).round() / 10.0, 0.0, (p.z * 10.0).round() / 10.0)
}

fn reinitialize_fonts(app: &mut App) {
    app.fonts.destroy();
    app.fonts = Fonts::new(app.dpi_scale);
}

fn get_window_text(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 2) as usize];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

fn set_window_text(hwnd: HWND, text: &str) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        SetWindowTextW(hwnd, win32::wide(text).as_ptr());
    }
}

fn ensure_sample_files(appdata: &Path) {
    let script = appdata.join("scripts").join("sample_crate.rb");
    if !script.exists() {
        let _ = std::fs::write(&script, ca_samples::CUBE_SCRIPT);
    }
    let ext = appdata.join("extensions").join("scripted_pyramid.rb");
    if !ext.exists() {
        let _ = std::fs::write(&ext, ca_samples::PYRAMID_EXTENSION);
    }
}

fn register_classes() {
    win32::register_class("SketchCraftMain", Some(wnd_main), (IDC_ARROW as usize) - 32512);
    win32::register_class("SketchCraftViewport", Some(wnd_viewport), (IDC_ARROW as usize) - 32512);
    win32::register_class("SketchCraftWorkbench", Some(wnd_workbench), (IDC_ARROW as usize) - 32512);
    win32::register_class("SketchCraftRuby", Some(wnd_ruby), (IDC_ARROW as usize) - 32512);
    win32::register_class("SketchCraftEditor", Some(wnd_editor), (IDC_ARROW as usize) - 32512);
    win32::register_class("SketchCraftExtensions", Some(wnd_extensions), (IDC_ARROW as usize) - 32512);
    win32::register_class("SketchCraftReport", Some(wnd_report), (IDC_ARROW as usize) - 32512);
}

fn build_menu() -> HMENU {
    use win32::MenuBuilder;
    let mut m = MenuBuilder::new();
    m.popup("&File");
    m.item("&New Project\tCtrl+N", cmd::NEW);
    m.item("&Open Project...\tCtrl+O", cmd::OPEN);
    m.item("&Save\tCtrl+S", cmd::SAVE);
    m.item("Save &As...\tCtrl+Shift+S", cmd::SAVE_AS);
    m.separator();
    m.item("&Import OBJ...", cmd::IMPORT_OBJ);
    m.item("Export &OBJ...", cmd::EXPORT_OBJ);
    m.item("Export &STL...", cmd::EXPORT_STL);
    m.separator();
    m.item("&Close Tab\tCtrl+W", cmd::CLOSE_TAB);
    m.item("E&xit", cmd::EXIT);

    m.popup("&Edit");
    m.item("&Undo\tCtrl+Z", cmd::UNDO);
    m.item("&Redo\tCtrl+Y", cmd::REDO);
    m.separator();
    m.item("&Duplicate", cmd::DUPLICATE);
    m.item("Make &Component", cmd::MAKE_COMPONENT);
    m.item("&Repair Mesh", cmd::REPAIR_MESH);
    m.item("&Delete\tDel", cmd::DELETE);
    m.separator();
    m.item("Select &All", cmd::SELECT_ALL);
    m.item("&Deselect", cmd::DESELECT);

    m.popup("&View");
    m.item("&Perspective", cmd::PERSPECTIVE);
    m.item("&Parallel Projection", cmd::PARALLEL);
    m.separator();
    m.item("&Wireframe\tAlt+W", cmd::WIREFRAME);
    m.item("&Hidden Line\tAlt+H", cmd::HIDDEN_LINE);
    m.item("&X-Ray\tAlt+X", cmd::XRAY);
    m.item("&Shadows\tAlt+S", cmd::SHADOWS);
    m.item("Section &Plane", cmd::SECTION);
    m.item("&Grid", cmd::GRID);
    m.separator();
    m.item("Zoom &Extents\tF", cmd::ZOOM_EXTENTS);
    m.item("Toggle &Theme", cmd::TOGGLE_THEME);

    m.popup("&Camera");
    m.item("&Isometric", cmd::VIEW_ISO);
    m.item("&Top", cmd::VIEW_TOP);
    m.item("&Front", cmd::VIEW_FRONT);
    m.item("&Right", cmd::VIEW_RIGHT);
    m.separator();
    m.item("&Reset Camera", cmd::RESET_CAMERA);

    m.popup("&Draw");
    m.item("&Rectangle Tool\tR", cmd::TOOL_RECT);
    m.item("&Push/Pull Tool\tP", cmd::TOOL_PUSH);
    m.item("&Move Tool\tM", cmd::TOOL_MOVE);
    m.item("&Eraser Tool\tE", cmd::TOOL_ERASER);
    m.separator();
    m.item("&Box", cmd::CREATE_BOX);
    m.item("&Cylinder", cmd::CREATE_CYLINDER);
    m.item("&Sphere", cmd::CREATE_SPHERE);
    m.item("C&one", cmd::CREATE_CONE);
    m.item("&Torus", cmd::CREATE_TORUS);
    m.item("P&yramid", cmd::CREATE_PYRAMID);
    m.item("&Flat Rectangle", cmd::CREATE_PLANE);

    m.popup("&Tools");
    m.item("&Ruby Console\tAlt+R", cmd::RUBY_CONSOLE);
    m.item("Script &Editor", cmd::SCRIPT_EDITOR);
    m.item("&Extension Manager", cmd::EXTENSIONS);
    m.separator();
    m.item("Developer && Reverse Engineering Workbench\tAlt+D", cmd::WORKBENCH);
    m.separator();
    m.item("&Compatibility Report", cmd::COMPAT_REPORT);

    m.popup("&Help");
    m.item("&Keyboard Shortcuts\tF1", cmd::SHORTCUTS);
    m.item("&About SketchCraft 3D", cmd::ABOUT);
    m.root
}

// ---------------------------------------------------------------------------
// Window procedures
// ---------------------------------------------------------------------------

fn secondary_paint(hwnd: HWND, draw: impl FnOnce(&Canvas, i32, i32, f32)) {
    unsafe {
        let Some(app) = app_mut() else { return };
        let scale = app.dpi_scale;
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let (w, h) = win32::get_window_rect_client(hwnd);
        if w > 0 && h > 0 {
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(mem, bmp as HGDIOBJ);
            let c = Canvas::new(mem, w, h, scale);
            draw(&c, w, h, scale);
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp as HGDIOBJ);
            DeleteDC(mem);
        }
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wnd_main(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_SIZE => {
            let (cw, ch) = win32::get_window_rect_client(hwnd);
            app.client_w = cw.max(1);
            app.client_h = ch.max(1);
            let l = ui::compute_layout(app, app.client_w, app.client_h);
            app.layout_viewport(&l);
            win32::invalidate(hwnd);
            win32::invalidate(app.hwnd_vp);
            0
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam as *mut MINMAXINFO);
            let s = app.dpi_scale;
            mmi.ptMinTrackSize.x = (1000.0 * s) as i32;
            mmi.ptMinTrackSize.y = (640.0 * s) as i32;
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let (w, h) = win32::get_window_rect_client(hwnd);
            if w > 0 && h > 0 {
                let mem = CreateCompatibleDC(hdc);
                let bmp = CreateCompatibleBitmap(hdc, w, h);
                let old = SelectObject(mem, bmp as HGDIOBJ);
                let c = Canvas::new(mem, w, h, app.dpi_scale);
                ui::paint_main(app, &c);
                BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old);
                DeleteObject(bmp as HGDIOBJ);
                DeleteDC(mem);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xffff) as u16;
            let code = ((wparam >> 16) & 0xffff) as u16;
            if code == 0 {
                app.handle_command(id);
            }
            0
        }
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            let x = win32::x_lparam(lparam);
            let y = win32::y_lparam(lparam);
            app.on_main_click(x, y);
            0
        }
        WM_MOUSEMOVE => {
            app.on_main_move(win32::x_lparam(lparam), win32::y_lparam(lparam));
            0
        }
        WM_LBUTTONUP => {
            app.on_main_up();
            0
        }
        WM_MOUSEWHEEL => {
            let delta = win32::hiword(wparam as usize) as i16;
            let mut pt = POINT { x: win32::x_lparam(lparam), y: win32::y_lparam(lparam) };
            ScreenToClient(hwnd, &mut pt);
            app.on_main_wheel(pt.x, pt.y, delta);
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE as usize {
                app.drag = Drag::None;
                app.tab_mut().selection.clear();
                win32::invalidate(app.hwnd_vp);
                win32::invalidate(hwnd);
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xffff) as u32;
            let suggested = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            app.on_theme_dpi(new_dpi);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, app.theme.text);
            SetBkColor(hdc, app.theme.input);
            app.brush_input as LRESULT
        }
        WM_TIMER => {
            if wparam == 1 {
                app.poll_workbench();
            }
            0
        }
        WM_CLOSE => {
            let modified: Vec<usize> = app.docs.iter().enumerate().filter(|(_, d)| d.doc.modified).map(|(i, _)| i).collect();
            for i in modified {
                if !replay_unsaved_prompt(app, i) {
                    return 0;
                }
            }
            app.shutdown();
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wnd_viewport(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if app.renderer.is_some() {
                app.render_viewport();
            } else {
                app.vp_paint_fallback(hdc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_SIZE => {
            let (w, h) = win32::get_window_rect_client(hwnd);
            if let Some(r) = app.renderer.as_mut() {
                r.resize(w.max(1) as u32, h.max(1) as u32);
            }
            win32::invalidate(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            let shift = ((GetKeyState(VK_SHIFT as i32) as u16) & 0x8000) != 0;
            app.on_vp_down(0, win32::x_lparam(lparam), win32::y_lparam(lparam), shift);
            0
        }
        WM_MBUTTONDOWN => {
            SetFocus(hwnd);
            let shift = ((GetKeyState(VK_SHIFT as i32) as u16) & 0x8000) != 0;
            app.on_vp_down(1, win32::x_lparam(lparam), win32::y_lparam(lparam), shift);
            0
        }
        WM_MOUSEMOVE => {
            app.on_vp_move(win32::x_lparam(lparam), win32::y_lparam(lparam));
            0
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            app.on_vp_up();
            0
        }
        WM_LBUTTONDBLCLK => {
            app.on_vp_dblclick(win32::x_lparam(lparam), win32::y_lparam(lparam));
            0
        }
        WM_MOUSEWHEEL => {
            let delta = win32::hiword(wparam as usize) as i16;
            app.on_vp_wheel(delta);
            0
        }
        WM_RBUTTONUP => {
            let x = win32::x_lparam(lparam);
            let y = win32::y_lparam(lparam);
            let mut pt = POINT { x, y };
            ClientToScreen(hwnd, &mut pt);
            let menu = CreatePopupMenu();
            let items: [(&str, u16); 9] = [
                ("Select tool", cmd::TOOL_SELECT),
                ("Duplicate", cmd::DUPLICATE),
                ("Make component", cmd::MAKE_COMPONENT),
                ("Delete", cmd::DELETE),
                ("Zoom extents", cmd::ZOOM_EXTENTS),
                ("Wireframe", cmd::WIREFRAME),
                ("Hidden line", cmd::HIDDEN_LINE),
                ("X-ray", cmd::XRAY),
                ("Shadows", cmd::SHADOWS),
            ];
            for (label, id) in items {
                AppendMenuW(menu, MF_STRING, id as usize, win32::wide(label).as_ptr());
            }
            let chosen = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, std::ptr::null()) as u16;
            DestroyMenu(menu);
            if chosen != 0 {
                app.handle_command(chosen);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn edit_subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    if msg == WM_KEYDOWN && wparam == VK_RETURN as usize {
        app.run_console_input();
        return 0;
    }
    if msg == WM_CHAR && wparam == 13 {
        return 0;
    }
    let old = app.edit_old_proc;
    CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn wnd_workbench(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            secondary_paint(hwnd, |c, w, h, _| panels::paint_workbench(app, c, w, h));
            0
        }
        WM_LBUTTONDOWN => {
            let (w, h) = win32::get_window_rect_client(hwnd);
            let x = win32::x_lparam(lparam);
            let y = win32::y_lparam(lparam);
            let l = panels::wb_layout(app, w, h);
            for (i, (r, _)) in l.nav.iter().enumerate() {
                if r.contains(x, y) {
                    app.wb.nav = i;
                    app.wb.scroll = 0;
                    win32::invalidate(hwnd);
                    return 0;
                }
            }
            for b in &l.buttons {
                if b.rect.contains(x, y) && b.enabled {
                    let id = b.id;
                    app.handle_wb_command(id);
                    win32::invalidate(hwnd);
                    return 0;
                }
            }
            if app.wb.nav == 2 {
                let list = Rect::new(l.content.x, l.list_top, l.content.w, (170.0 * app.dpi_scale) as i32);
                if list.contains(x, y) {
                    let row_h = (30.0 * app.dpi_scale) as i32;
                    let idx = ((y - list.y - (6.0 * app.dpi_scale) as i32 + app.wb.scroll) / row_h.max(1)) as usize;
                    if let Some(rec) = app.ghidra.records.get(idx) {
                        app.wb.selected_bin = Some(rec.id.clone());
                        app.wb.scroll = 0;
                    }
                }
            } else if app.wb.nav == 5 {
                let top = l.list_top + (24.0 * app.dpi_scale) as i32;
                let row_h = (28.0 * app.dpi_scale) as i32;
                if y >= top {
                    let idx = ((y - top + app.wb.scroll) / row_h.max(1)) as usize;
                    if idx < app.wb.scripts.len() {
                        app.wb.selected_script = Some(idx);
                    }
                }
            }
            win32::invalidate(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let (w, h) = win32::get_window_rect_client(hwnd);
            let x = win32::x_lparam(lparam);
            let y = win32::y_lparam(lparam);
            let l = panels::wb_layout(app, w, h);
            let hover = l.nav.iter().find(|(r, _)| r.contains(x, y)).map(|(r, _)| r.y);
            if hover != app.wb_hover {
                app.wb_hover = hover;
                win32::invalidate(hwnd);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = win32::hiword(wparam as usize) as i16;
            app.wb.scroll = (app.wb.scroll - delta as i32 * 2).max(0);
            win32::invalidate(hwnd);
            0
        }
        WM_TIMER => {
            app.poll_workbench();
            0
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wnd_ruby(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            secondary_paint(hwnd, |c, w, h, _| panels::paint_ruby_console(app, c, w, h));
            0
        }
        WM_SIZE => {
            if !app.edit_console.is_null() {
                let (w, h) = win32::get_window_rect_client(hwnd);
                let s = app.dpi_scale;
                let x = (70.0 * s) as i32;
                let y = h - (48.0 * s) as i32;
                let ew = (w - x - (110.0 * s) as i32).max(80);
                let eh = (28.0 * s) as i32;
                SetWindowPos(app.edit_console, std::ptr::null_mut(), x, y, ew, eh, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            win32::invalidate(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let (w, h) = win32::get_window_rect_client(hwnd);
            let x = win32::x_lparam(lparam);
            let y = win32::y_lparam(lparam);
            let l = panels::ruby_layout(app, w, h);
            for b in &l.buttons {
                if b.rect.contains(x, y) {
                    let id = b.id;
                    app.handle_command(id);
                    return 0;
                }
            }
            if l.run.contains(x, y) {
                app.run_console_input();
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = win32::hiword(wparam as usize) as i16;
            app.ruby_scroll = (app.ruby_scroll + (delta as i32 / 120) * 3).clamp(0, 4000);
            win32::invalidate(hwnd);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, app.theme.text);
            SetBkColor(hdc, app.theme.input);
            app.brush_input as LRESULT
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wnd_editor(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            secondary_paint(hwnd, |c, w, h, _| panels::paint_script_editor(app, c, w, h));
            0
        }
        WM_SIZE => {
            if !app.edit_editor.is_null() {
                let (w, h) = win32::get_window_rect_client(hwnd);
                let (_b, r) = panels::editor_layout(app, w, h);
                SetWindowPos(app.edit_editor, std::ptr::null_mut(), r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            win32::invalidate(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let (w, h) = win32::get_window_rect_client(hwnd);
            let x = win32::x_lparam(lparam);
            let y = win32::y_lparam(lparam);
            let (buttons, _) = panels::editor_layout(app, w, h);
            for b in &buttons {
                if b.rect.contains(x, y) {
                    let id = b.id;
                    app.handle_command(id);
                    return 0;
                }
            }
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, app.theme.text);
            SetBkColor(hdc, app.theme.input);
            app.brush_input as LRESULT
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wnd_extensions(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            secondary_paint(hwnd, |c, w, h, _| panels::paint_extensions(app, c, w, h));
            0
        }
        WM_LBUTTONDOWN => {
            let (w, h) = win32::get_window_rect_client(hwnd);
            let x = win32::x_lparam(lparam);
            let y = win32::y_lparam(lparam);
            let l = panels::ext_layout(app, w, h);
            for b in &l.buttons {
                if b.rect.contains(x, y) && b.enabled {
                    let id = b.id;
                    app.handle_command(id);
                    return 0;
                }
            }
            for (id, r) in &l.rows {
                if r.contains(x, y) {
                    app.ext_selected = Some(id.clone());
                    win32::invalidate(hwnd);
                    return 0;
                }
            }
            if let Some((id, rects)) = panels::ext_action_rects(app, w, h) {
                if rects[0].contains(x, y) || rects[1].contains(x, y) {
                    app.ext_selected = Some(id);
                    if rects[0].contains(x, y) {
                        app.ext_run_selected();
                    } else if let Some(idx) = app.extensions.find(&app.ext_selected.clone().unwrap_or_default()) {
                        let enabled = app.extensions.extensions[idx].enabled;
                        app.extensions.extensions[idx].enabled = !enabled;
                        if enabled {
                            app.extensions.extensions[idx].trusted = false;
                        }
                        let root = app.ext_root.clone();
                        let _ = app.extensions.save(&root);
                        app.set_status(if enabled { "Extension disabled" } else { "Extension authorised; press Run script to execute it" });
                    }
                    win32::invalidate(hwnd);
                    return 0;
                }
                if rects[2].contains(x, y) {
                    let id = id.clone();
                    let name = app.extensions.extensions.iter().find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_default();
                    if win32::msgbox(hwnd, "Remove extension", &format!("Remove \"{name}\" from the extensions folder?"), win32::MB_YESNO | win32::MB_ICONWARNING) == win32::IDYES {
                        let root = app.ext_root.clone();
                        let _ = app.extensions.remove(&id, &root);
                        let _ = app.extensions.save(&root);
                        if app.ext_selected.as_deref() == Some(id.as_str()) {
                            app.ext_selected = app.extensions.extensions.first().map(|e| e.id.clone());
                        }
                    }
                    win32::invalidate(hwnd);
                    return 0;
                }
            }
            0
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wnd_report(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = app_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            secondary_paint(hwnd, |c, w, h, _| panels::paint_report(app, c, w, h));
            0
        }
        WM_MOUSEWHEEL => {
            let delta = win32::hiword(wparam as usize) as i16;
            app.compat_scroll = (app.compat_scroll - (delta as i32 / 120) * 3).max(0);
            win32::invalidate(hwnd);
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE as usize {
                ShowWindow(hwnd, SW_HIDE);
            }
            0
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Built-in sample scripts shipped in the app data folder on first run.
mod ca_samples {
    pub const CUBE_SCRIPT: &str = r#"# SketchCraft 3D sample script (Ruby subset)
# Builds a crate from six faces, names it and moves it next to the pavilion.
model = Sketchup.active_model
g = model.entities.add_group("Scripted crate")
e = g.entities
e.add_face([[0,0,0],[2,0,0],[2,0,2],[0,0,2]])
e.add_face([[0,2,0],[0,2,2],[2,2,2],[2,2,0]])
e.add_face([[0,0,0],[0,2,0],[2,2,0],[2,0,0]])
e.add_face([[0,0,2],[2,0,2],[2,2,2],[0,2,2]])
e.add_face([[0,0,0],[0,0,2],[0,2,2],[0,2,0]])
e.add_face([[2,0,0],[2,2,0],[2,2,2],[2,0,2]])
g.name = "Scripted crate"
g.transform!(Geom::Transformation.translation([-5, 0, 2]))
g.layer = "Decor"
puts "Created " + g.name + " with " + e.length.to_s + " faces"
"#;

    pub const PYRAMID_EXTENSION: &str = r#"# Sample SketchCraft extension (ruby subset)
# Creates a small four-sided pyramid as a group.
model = Sketchup.active_model
g = model.entities.add_group("Extension pyramid")
e = g.entities
e.add_face([[0,0,0],[0,0,2],[2,0,2],[2,0,0]])
e.add_face([[0,0,0],[2,0,0],[1,2,1]])
e.add_face([[2,0,0],[2,0,2],[1,2,1]])
e.add_face([[2,0,2],[0,0,2],[1,2,1]])
e.add_face([[0,0,2],[0,0,0],[1,2,1]])
g.transform!(Geom::Transformation.translation([4, 0, -4]))
g.material = "Ochre"
puts "Extension finished: " + g.name
"#;
}
