//! Thin, safe-ish wrappers over the Win32 API used by the SketchCraft 3D
//! native interface: window registration, GDI drawing, menus, common dialogs,
//! DPI awareness and the dark title bar.

#![allow(non_snake_case)]

use std::ffi::c_void;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub type Hwnd = HWND;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn scale_color(c: u32, f: f32) -> u32 {
    let r = ((c & 0xff) as f32 * f).min(255.0) as u8;
    let g = (((c >> 8) & 0xff) as f32 * f).min(255.0) as u8;
    let b = (((c >> 16) & 0xff) as f32 * f).min(255.0) as u8;
    rgb(r, g, b)
}

pub fn mix_color(a: u32, b: u32, t: f32) -> u32 {
    let lerp = |x: u32, y: u32| (x as f32 + (y as f32 - x as f32) * t) as u32;
    rgb(
        lerp(a & 0xff, b & 0xff) as u8,
        lerp((a >> 8) & 0xff, (b >> 8) & 0xff) as u8,
        lerp((a >> 16) & 0xff, (b >> 16) & 0xff) as u8,
    )
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

pub fn enable_dpi_awareness() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn dpi_for(hwnd: HWND) -> u32 {
    let d = unsafe { GetDpiForWindow(hwnd) };
    if d == 0 {
        96
    } else {
        d
    }
}

pub fn register_class(name: &str, wndproc: WNDPROC, cursor_id: usize) -> bool {
    let class_name = wide(name);
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: wndproc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance(),
        hIcon: unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) },
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), cursor_id as *const u16) },
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    let atom = unsafe { RegisterClassW(&class) };
    atom != 0
}

pub fn create_window(
    ex_style: u32,
    class: &str,
    title: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    menu: HMENU,
    param: *mut c_void,
) -> HWND {
    unsafe {
        CreateWindowExW(
            ex_style,
            wide(class).as_ptr(),
            wide(title).as_ptr(),
            style,
            x,
            y,
            w,
            h,
            parent,
            menu,
            instance(),
            param,
        )
    }
}

pub fn dark_titlebar(hwnd: HWND, dark: bool) {
    let val: i32 = if dark { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            20,
            &val as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

pub fn center_window(hwnd: HWND, w: i32, h: i32) {
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            (sw - w) / 2,
            (sh - h) / 2,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

// ---------------------------------------------------------------------------
// Menus
// ---------------------------------------------------------------------------

pub struct MenuBuilder {
    pub root: HMENU,
    current: HMENU,
}

impl MenuBuilder {
    pub fn new() -> Self {
        let root = unsafe { CreateMenu() };
        Self { root, current: root }
    }

    /// Start a top-level popup menu. `label` is the menu title with `&`
    /// accelerator marker.
    pub fn popup(&mut self, label: &str) {
        let sub = unsafe { CreatePopupMenu() };
        unsafe {
            AppendMenuW(self.root, MF_POPUP | MF_STRING, sub as usize, wide(label).as_ptr());
        }
        self.current = sub;
    }

    pub fn item(&mut self, label: &str, id: u16) {
        unsafe {
            AppendMenuW(self.current, MF_STRING, id as usize, wide(label).as_ptr());
        }
    }

    pub fn item_enabled(&mut self, label: &str, id: u16, enabled: bool) {
        unsafe {
            let flags = MF_STRING | if enabled { 0 } else { MF_GRAYED };
            AppendMenuW(self.current, flags, id as usize, wide(label).as_ptr());
        }
    }

    pub fn check(&mut self, label: &str, id: u16, checked: bool) {
        unsafe {
            let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
            AppendMenuW(self.current, flags, id as usize, wide(label).as_ptr());
        }
    }

    pub fn separator(&mut self) {
        unsafe {
            AppendMenuW(self.current, MF_SEPARATOR, 0, std::ptr::null());
        }
    }
}

pub fn set_menu_checked(hwnd: HWND, id: u16, checked: bool) {
    unsafe {
        let menu = GetMenu(hwnd);
        if !menu.is_null() {
            CheckMenuItem(menu, id as u32, MF_BYCOMMAND | if checked { MF_CHECKED } else { MF_UNCHECKED });
        }
    }
}

pub fn set_menu_enabled(hwnd: HWND, id: u16, enabled: bool) {
    unsafe {
        let menu = GetMenu(hwnd);
        if !menu.is_null() {
            EnableMenuItem(menu, id as u32, MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED });
        }
    }
}

pub fn show_context_menu(hwnd: HWND, menu: HMENU, x: i32, y: i32) -> u16 {
    unsafe {
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            x,
            y,
            0,
            hwnd,
            std::ptr::null(),
        );
        cmd as u16
    }
}

// ---------------------------------------------------------------------------
// Message boxes and common dialogs
// ---------------------------------------------------------------------------

pub const MB_OK: u32 = 0;
pub const MB_YESNO: u32 = 4;
pub const MB_ICONERROR: u32 = 0x10;
pub const MB_ICONWARNING: u32 = 0x30;
pub const MB_ICONQUESTION: u32 = 0x20;
pub const MB_ICONINFORMATION: u32 = 0x40;
pub const IDYES: i32 = 6;
pub const IDOK: i32 = 1;

pub fn msgbox(parent: HWND, title: &str, text: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(parent, wide(text).as_ptr(), wide(title).as_ptr(), flags) }
}

fn filter_wide(pairs: &[(&str, &str)]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    for (label, pattern) in pairs {
        for ch in label.encode_utf16() {
            out.push(ch);
        }
        out.push(0);
        for ch in pattern.encode_utf16() {
            out.push(ch);
        }
        out.push(0);
    }
    out.push(0);
    out
}

fn run_file_dialog(
    parent: HWND,
    title: &str,
    pairs: &[(&str, &str)],
    default_ext: Option<&str>,
    save: bool,
) -> Option<String> {
    let mut buf = vec![0u16; 2048];
    let filter = filter_wide(pairs);
    let title_w = wide(title);
    let ext_w = default_ext.map(wide);
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = parent;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    if let Some(e) = &ext_w {
        ofn.lpstrDefExt = e.as_ptr();
    }
    ofn.Flags = OFN_EXPLORER
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR
        | if save {
            OFN_OVERWRITEPROMPT
        } else {
            OFN_FILEMUSTEXIST
        };
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

pub fn open_file_dialog(
    parent: HWND,
    title: &str,
    pairs: &[(&str, &str)],
    default_ext: Option<&str>,
) -> Option<String> {
    run_file_dialog(parent, title, pairs, default_ext, false)
}

pub fn save_file_dialog(
    parent: HWND,
    title: &str,
    pairs: &[(&str, &str)],
    default_ext: Option<&str>,
) -> Option<String> {
    run_file_dialog(parent, title, pairs, default_ext, true)
}

pub fn pick_folder(parent: HWND, title: &str) -> Option<String> {
    let mut display = vec![0u16; 512];
    let title_w = wide(title);
    let mut bi: BROWSEINFOW = unsafe { std::mem::zeroed() };
    bi.hwndOwner = parent;
    bi.pszDisplayName = display.as_mut_ptr();
    bi.lpszTitle = title_w.as_ptr();
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
    let pidl = unsafe { SHBrowseForFolderW(&bi) };
    if pidl.is_null() {
        return None;
    }
    let mut path = vec![0u16; 2048];
    let ok = unsafe { SHGetPathFromIDListW(pidl, path.as_mut_ptr()) };
    unsafe { CoTaskMemFree(pidl as *const c_void) };
    if ok == 0 {
        return None;
    }
    let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    Some(String::from_utf16_lossy(&path[..len]))
}

// ---------------------------------------------------------------------------
// GDI Canvas
// ---------------------------------------------------------------------------

pub const DT_LEFT: u32 = 0x0;
pub const DT_CENTER: u32 = 0x1;
pub const DT_RIGHT: u32 = 0x2;
pub const DT_VCENTER: u32 = 0x4;
pub const DT_WORDBREAK: u32 = 0x10;
pub const DT_SINGLELINE: u32 = 0x20;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const DT_NOPREFIX: u32 = 0x800;
pub const DT_CALCRECT: u32 = 0x400;
pub const DT_TOP: u32 = 0x0;

#[derive(Clone, Copy)]
pub struct Canvas {
    pub hdc: HDC,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
}

impl Canvas {
    pub fn new(hdc: HDC, w: i32, h: i32, scale: f32) -> Self {
        Self { hdc, w, h, scale }
    }

    pub fn sx(&self, v: f32) -> i32 {
        (v * self.scale) as i32
    }

    pub fn fill(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let mut rc = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            FillRect(self.hdc, &mut rc, brush);
            DeleteObject(brush as HGDIOBJ);
        }
    }

    pub fn frame(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let mut rc = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            FrameRect(self.hdc, &mut rc, brush);
            DeleteObject(brush as HGDIOBJ);
        }
    }

    pub fn round_rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, fill: u32, border: Option<u32>) {
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = match border {
                Some(c) => CreatePen(PS_SOLID, 1, c),
                None => CreatePen(PS_SOLID, 1, fill),
            };
            let old_brush = SelectObject(self.hdc, brush as HGDIOBJ);
            let old_pen = SelectObject(self.hdc, pen as HGDIOBJ);
            RoundRect(self.hdc, x, y, x + w, y + h, r, r);
            SelectObject(self.hdc, old_brush);
            SelectObject(self.hdc, old_pen);
            DeleteObject(brush as HGDIOBJ);
            DeleteObject(pen as HGDIOBJ);
        }
    }

    pub fn line(&self, x1: i32, y1: i32, x2: i32, y2: i32, width: i32, color: u32) {
        unsafe {
            let pen = CreatePen(PS_SOLID, width.max(1), color);
            let old = SelectObject(self.hdc, pen as HGDIOBJ);
            MoveToEx(self.hdc, x1, y1, std::ptr::null_mut());
            LineTo(self.hdc, x2, y2);
            SelectObject(self.hdc, old);
            DeleteObject(pen as HGDIOBJ);
        }
    }

    pub fn polyline(&self, pts: &[(i32, i32)], width: i32, color: u32) {
        if pts.len() < 2 {
            return;
        }
        unsafe {
            let pen = CreatePen(PS_SOLID, width.max(1), color);
            let old = SelectObject(self.hdc, pen as HGDIOBJ);
            let mut mpts: Vec<POINT> = pts.iter().map(|&(x, y)| POINT { x, y }).collect();
            Polyline(self.hdc, mpts.as_mut_ptr(), mpts.len() as i32);
            SelectObject(self.hdc, old);
            DeleteObject(pen as HGDIOBJ);
        }
    }

    pub fn polygon(&self, pts: &[(i32, i32)], fill: u32, border: Option<u32>) {
        if pts.len() < 3 {
            return;
        }
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = match border {
                Some(c) => CreatePen(PS_SOLID, 1, c),
                None => CreatePen(PS_SOLID, 1, fill),
            };
            let old_brush = SelectObject(self.hdc, brush as HGDIOBJ);
            let old_pen = SelectObject(self.hdc, pen as HGDIOBJ);
            let mut mpts: Vec<POINT> = pts.iter().map(|&(x, y)| POINT { x, y }).collect();
            Polygon(self.hdc, mpts.as_mut_ptr(), mpts.len() as i32);
            SelectObject(self.hdc, old_brush);
            SelectObject(self.hdc, old_pen);
            DeleteObject(brush as HGDIOBJ);
            DeleteObject(pen as HGDIOBJ);
        }
    }

    pub fn ellipse(&self, cx: i32, cy: i32, rx: i32, ry: i32, fill: u32, border: Option<u32>) {
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = match border {
                Some(c) => CreatePen(PS_SOLID, 1, c),
                None => CreatePen(PS_SOLID, 1, fill),
            };
            let old_brush = SelectObject(self.hdc, brush as HGDIOBJ);
            let old_pen = SelectObject(self.hdc, pen as HGDIOBJ);
            Ellipse(self.hdc, cx - rx, cy - ry, cx + rx, cy + ry);
            SelectObject(self.hdc, old_brush);
            SelectObject(self.hdc, old_pen);
            DeleteObject(brush as HGDIOBJ);
            DeleteObject(pen as HGDIOBJ);
        }
    }

    pub fn clip(&self, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            IntersectClipRect(self.hdc, x, y, x + w, y + h);
        }
    }

    pub fn save_dc(&self) -> i32 {
        unsafe { SaveDC(self.hdc) }
    }

    pub fn restore_dc(&self, saved: i32) {
        unsafe {
            RestoreDC(self.hdc, saved);
        }
    }

    pub fn text(
        &self,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        font: HFONT,
        color: u32,
        format: u32,
    ) {
        unsafe {
            let old = SelectObject(self.hdc, font as HGDIOBJ);
            SetTextColor(self.hdc, color);
            SetBkMode(self.hdc, TRANSPARENT as i32);
            let mut rc = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            let mut wtext = wide(text);
            DrawTextW(
                self.hdc,
                wtext.as_mut_ptr(),
                (wtext.len() - 1) as i32,
                &mut rc,
                format | DT_NOPREFIX,
            );
            SelectObject(self.hdc, old);
        }
    }

    pub fn measure(&self, text: &str, font: HFONT) -> (i32, i32) {
        unsafe {
            let old = SelectObject(self.hdc, font as HGDIOBJ);
            let mut wtext = wide(text);
            let mut size = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(
                self.hdc,
                wtext.as_mut_ptr(),
                (wtext.len() - 1) as i32,
                &mut size,
            );
            SelectObject(self.hdc, old);
            (size.cx, size.cy)
        }
    }
}

pub fn make_font(px_height: i32, bold: bool, italic: bool, face: &str) -> HFONT {
    unsafe {
        CreateFontW(
            -px_height,
            0,
            0,
            0,
            if bold { FW_SEMIBOLD } else { FW_NORMAL } as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            wide(face).as_ptr(),
        )
    }
}

pub fn fill_rect_rect(hdc: HDC, rc: &RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let mut r = *rc;
        FillRect(hdc, &mut r, brush);
        DeleteObject(brush as HGDIOBJ);
    }
}

// ---------------------------------------------------------------------------
// Accelerators
// ---------------------------------------------------------------------------

pub const FVIRTKEY: u8 = 0x01;
pub const FCONTROL: u8 = 0x08;
pub const FSHIFT: u8 = 0x04;
pub const FALT: u8 = 0x10;

pub fn create_accelerators(entries: &[(u8, u16, u16)]) -> HACCEL {
    let accels: Vec<ACCEL> = entries
        .iter()
        .map(|&(fVirt, key, cmd)| ACCEL {
            fVirt: fVirt as ACCEL_VIRT_FLAGS,
            key,
            cmd,
        })
        .collect();
    unsafe { CreateAcceleratorTableW(accels.as_ptr() as *mut ACCEL, accels.len() as i32) }
}

pub fn get_window_rect_client(hwnd: HWND) -> (i32, i32) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        (rc.right - rc.left, rc.bottom - rc.top)
    }
}

pub fn loword(v: usize) -> i32 {
    (v & 0xffff) as i16 as i32
}

pub fn hiword(v: usize) -> i32 {
    ((v >> 16) & 0xffff) as i16 as i32
}

pub fn x_lparam(lparam: isize) -> i32 {
    (lparam & 0xffff) as i16 as i32
}

pub fn y_lparam(lparam: isize) -> i32 {
    ((lparam >> 16) & 0xffff) as i16 as i32
}

pub fn make_lparam(x: i32, y: i32) -> isize {
    ((y as u16 as u32) << 16 | (x as u16 as u32)) as isize
}

pub fn invalidate(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

pub fn set_window_text(hwnd: HWND, text: &str) {
    unsafe {
        SetWindowTextW(hwnd, wide(text).as_ptr());
    }
}

pub fn post_quit() {
    unsafe {
        PostQuitMessage(0);
    }
}

pub fn set_userdata(hwnd: HWND, ptr: *mut c_void) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
    }
}

pub fn get_userdata(hwnd: HWND) -> *mut c_void {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut c_void }
}
