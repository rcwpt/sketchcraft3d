//! Minimal native installer / uninstaller for SketchCraft 3D.
//!
//! The application executable is embedded into this setup program, so the
//! single `SketchCraft3D_Setup_x64.exe` works offline. It installs per-user
//! into %LOCALAPPDATA%\Programs\SketchCraft3D, creates shortcuts, registers
//! an uninstall entry and copies itself as Uninstall.exe.

#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, IDYES};

const APP_BYTES: &[u8] = include_bytes!(r"../../../dist/SketchCraft3D.exe");
const APP_NAME: &str = "SketchCraft 3D";
const APP_VERSION: &str = "0.1.0";
const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SketchCraft3D";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn msg(title: &str, text: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), flags) }
}

fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("SketchCraft3D_Setup_x64.exe"))
}

fn default_install_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into())).join("AppData\\Local"));
    base.join("Programs").join("SketchCraft3D")
}

fn hidden_command(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

fn desktop_dir() -> Option<PathBuf> {
    let profile = std::env::var("USERPROFILE").ok()?;
    let p = PathBuf::from(&profile).join("Desktop");
    if p.is_dir() {
        Some(p)
    } else {
        // OneDrive-redirected desktops.
        let od = PathBuf::from(&profile).join("OneDrive").join("Desktop");
        od.is_dir().then_some(od)
    }
}

fn start_menu_dir() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(PathBuf::from(appdata).join("Microsoft").join("Windows").join("Start Menu").join("Programs"))
}

fn make_shortcut(lnk: &Path, target: &Path, args: &str, workdir: &Path) -> Result<(), String> {
    if let Some(parent) = lnk.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{}'; $s.Arguments='{}'; $s.WorkingDirectory='{}'; $s.Description='{}'; $s.Save()",
        ps_quote(&lnk.display().to_string()),
        ps_quote(&target.display().to_string()),
        ps_quote(args),
        ps_quote(&workdir.display().to_string()),
        APP_NAME
    );
    let output = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .output()
        .map_err(|e| format!("could not start PowerShell for shortcuts: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&output.stderr);
        let out = String::from_utf8_lossy(&output.stdout);
        Err(format!(
            "PowerShell could not create the shortcut (exit {:?}): {} {}",
            output.status.code(),
            err.trim().chars().take(200).collect::<String>(),
            out.trim().chars().take(120).collect::<String>()
        ))
    }
}

fn run_reg(args: &[&str]) -> bool {
    hidden_command("reg")
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn install(dir: &Path, shortcuts: bool, log: &mut Vec<String>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create install folder {}: {e}", dir.display()))?;
    let exe = dir.join("SketchCraft3D.exe");
    std::fs::write(&exe, APP_BYTES).map_err(|e| format!("could not write the application: {e}"))?;
    let self_path = exe_path();
    let self_bytes = std::fs::read(&self_path).map_err(|e| format!("could not read setup program: {e}"))?;
    let uninstaller = dir.join("Uninstall.exe");
    std::fs::write(&uninstaller, &self_bytes).map_err(|e| format!("could not write the uninstaller: {e}"))?;
    let readme = format!(
        "{APP_NAME} {APP_VERSION}\r\n\r\nSketchCraft3D.exe is a native Windows x64 desktop application.\r\nRun SketchCraft3D.exe to start. Uninstall.exe removes the program.\r\nUser data (projects, extensions, reports, settings) is kept in %APPDATA%\\SketchCraft3D and is not removed by the uninstaller.\r\n"
    );
    let _ = std::fs::write(dir.join("README.txt"), readme);
    log.push(format!("installed application to {}", exe.display()));

    if shortcuts {
        if let Some(desktop) = desktop_dir() {
            match make_shortcut(&desktop.join("SketchCraft 3D.lnk"), &exe, "", dir) {
                Ok(()) => log.push("desktop shortcut created".into()),
                Err(e) => log.push(format!("desktop shortcut: {e}")),
            }
        }
        if let Some(sm) = start_menu_dir() {
            let folder = sm.join("SketchCraft 3D");
            match make_shortcut(&folder.join("SketchCraft 3D.lnk"), &exe, "", dir) {
                Ok(()) => log.push("start menu shortcut created".into()),
                Err(e) => log.push(format!("start menu shortcut: {e}")),
            }
            match make_shortcut(&folder.join("Uninstall SketchCraft 3D.lnk"), &uninstaller, "--uninstall", dir) {
                Ok(()) => log.push("uninstall shortcut created".into()),
                Err(e) => log.push(format!("uninstall shortcut: {e}")),
            }
        }
    }

    let dir_s = dir.display().to_string();
    let exe_s = exe.display().to_string();
    let uninstall_cmd = format!("\"{}\" --uninstall", uninstaller.display());
    let quiet_cmd = format!("\"{}\" --uninstall --silent", uninstaller.display());
    let mut ok = true;
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "DisplayName", "/d", APP_NAME, "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "DisplayVersion", "/d", APP_VERSION, "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "Publisher", "/d", APP_NAME, "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "InstallLocation", "/d", &dir_s, "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "DisplayIcon", "/d", &exe_s, "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "UninstallString", "/d", &uninstall_cmd, "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "QuietUninstallString", "/d", &quiet_cmd, "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "NoModify", "/t", "REG_DWORD", "/d", "1", "/f"]);
    ok &= run_reg(&["add", UNINSTALL_KEY, "/v", "NoRepair", "/t", "REG_DWORD", "/d", "1", "/f"]);
    log.push(format!("uninstall registry entry {}", if ok { "written" } else { "could not be written" }));
    Ok(())
}

fn uninstall(dir: &Path, shortcuts: bool, log: &mut Vec<String>) -> Result<(), String> {
    if shortcuts {
        if let Some(desktop) = desktop_dir() {
            let lnk = desktop.join("SketchCraft 3D.lnk");
            if lnk.is_file() {
                let _ = std::fs::remove_file(&lnk);
                log.push("desktop shortcut removed".into());
            }
        }
        if let Some(sm) = start_menu_dir() {
            let folder = sm.join("SketchCraft 3D");
            if folder.is_dir() {
                let _ = std::fs::remove_dir_all(&folder);
                log.push("start menu shortcuts removed".into());
            }
        }
    }
    let removed_reg = run_reg(&["delete", UNINSTALL_KEY, "/f"]);
    log.push(format!("uninstall registry entry {}", if removed_reg { "removed" } else { "not present" }));

    // Remove application files except the running uninstaller, then schedule
    // the folder itself for deletion after this process exits.
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir).map_err(|e| format!("could not list {}: {e}", dir.display()))?.flatten() {
            let p = entry.path();
            let is_running = self_is_inside(&p);
            if is_running {
                continue;
            }
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(&p);
            } else {
                let _ = std::fs::remove_file(&p);
            }
        }
        log.push(format!("removed files in {}", dir.display()));
        // The running uninstaller cannot delete itself, so a hidden helper
        // removes the folder a couple of seconds after this process exits.
        let cleanup = format!(
            "Start-Sleep -Seconds 2; Remove-Item -LiteralPath '{}' -Recurse -Force -ErrorAction SilentlyContinue",
            ps_quote(&dir.display().to_string())
        );
        let _ = hidden_command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &cleanup])
            .spawn();
    }
    Ok(())
}

fn self_is_inside(candidate: &Path) -> bool {
    let me = exe_path();
    if let (Ok(a), Ok(b)) = (candidate.canonicalize(), me.canonicalize()) {
        return a == b || a.is_dir() && b.starts_with(&a);
    }
    false
}

fn write_status(path: Option<&str>, text: &str) {
    if let Some(p) = path {
        let _ = std::fs::write(p, text);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut silent = false;
    let mut uninstall_mode = false;
    let mut shortcuts = true;
    let mut install_dir: Option<PathBuf> = None;
    let mut status_file: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--silent" | "/S" => silent = true,
            "--uninstall" | "/U" => uninstall_mode = true,
            "--no-shortcuts" => shortcuts = false,
            "--install-dir" => {
                if i + 1 < args.len() {
                    install_dir = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            "--status-file" => {
                if i + 1 < args.len() {
                    status_file = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let dir = install_dir.unwrap_or_else(default_install_dir);
    let mut log: Vec<String> = Vec::new();
    log.push(format!("{} {} ({})", APP_NAME, APP_VERSION, if uninstall_mode { "uninstall" } else { "install" }));

    if uninstall_mode {
        if !silent {
            let r = msg(
                "Uninstall SketchCraft 3D",
                &format!("Remove SketchCraft 3D from:\n{}\n\nYour projects and settings in %APPDATA%\\SketchCraft3D are kept.", dir.display()),
                MB_YESNO | MB_ICONQUESTION,
            );
            if r != IDYES {
                write_status(status_file.as_deref(), "cancelled");
                return;
            }
        }
        match uninstall(&dir, shortcuts, &mut log) {
            Ok(()) => {
                log.push("RESULT: uninstalled".into());
                write_status(status_file.as_deref(), &log.join("\r\n"));
                if !silent {
                    msg("SketchCraft 3D", "SketchCraft 3D was removed. Your projects and settings were kept.", MB_OK | MB_ICONINFORMATION);
                }
                std::process::exit(0);
            }
            Err(e) => {
                log.push(format!("RESULT: failed - {e}"));
                write_status(status_file.as_deref(), &log.join("\r\n"));
                if !silent {
                    msg("Uninstall failed", &e, MB_OK | MB_ICONERROR);
                }
                std::process::exit(1);
            }
        }
    }

    if !silent {
        let r = msg(
            "Install SketchCraft 3D",
            &format!(
                "Install SketchCraft 3D {} for the current user?\n\nLocation:\n{}\n\nThis copies the native application and its uninstaller{}.\nNo administrator rights, network connection, Java, Ghidra or SketchUp SDK are required for the core modeler.",
                APP_VERSION,
                dir.display(),
                if shortcuts { ", and adds Desktop and Start Menu shortcuts" } else { "" }
            ),
            MB_YESNO | MB_ICONQUESTION,
        );
        if r != IDYES {
            write_status(status_file.as_deref(), "cancelled");
            return;
        }
    }

    match install(&dir, shortcuts, &mut log) {
        Ok(()) => {
            log.push("RESULT: installed".into());
            write_status(status_file.as_deref(), &log.join("\r\n"));
            if !silent {
                let r = msg(
                    "SketchCraft 3D installed",
                    &format!("SketchCraft 3D {} is installed in:\n{}\n\nStart it from the Desktop or Start Menu shortcut. Uninstall from Settings > Apps or the Start Menu shortcut.\n\nGhidra, Java and the SketchUp SDK are optional companions and are not bundled.", APP_VERSION, dir.display()),
                    MB_YESNO | MB_ICONINFORMATION,
                );
                if r == IDYES {
                    let exe = dir.join("SketchCraft3D.exe");
                    let _ = Command::new(&exe).current_dir(&dir).spawn();
                }
            }
            std::process::exit(0);
        }
        Err(e) => {
            log.push(format!("RESULT: failed - {e}"));
            write_status(status_file.as_deref(), &log.join("\r\n"));
            if !silent {
                msg("Installation failed", &e, MB_OK | MB_ICONERROR);
            }
            std::process::exit(1);
        }
    }
}
