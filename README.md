# SketchCraft 3D

<p align="center">
  <img src="https://img.shields.io/badge/Privacy-100%25%20Local--First-brightgreen?style=for-the-badge&logo=shield&logoColor=white" alt="Local-First">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20x64-blue?style=for-the-badge&logo=windows11&logoColor=white" alt="Windows">
  <img src="https://img.shields.io/badge/Stack-Rust%20%7C%20Win32%20%7C%20wgpu-DEA584?style=for-the-badge&logo=rust&logoColor=black" alt="Rust">
  <img src="https://img.shields.io/badge/License-MIT-green?style=for-the-badge" alt="License">
  <a href="https://www.instagram.com/c.wijaya.t">
    <img src="https://img.shields.io/badge/Instagram-@c.wijaya.t-E4405F?style=for-the-badge&logo=instagram&logoColor=white" alt="Instagram">
  </a>
</p>

**SketchCraft 3D** is a native Windows x64 desktop 3D modeling application written in Rust, with a direct Win32 interface and a `wgpu` viewport (Direct3D 12 with Vulkan fallback). No browser, WebView, local web server, or JavaScript UI framework is used. It is built as an early, working Phase 1–4 build with honest limits documented below.

<p align="center">
  <b>Created with ❤️ by <a href="https://github.com/rcwpt">rcwpt</a></b> • 
  <b>Follow on Instagram: <a href="https://www.instagram.com/c.wijaya.t">@c.wijaya.t</a></b>
</p>

---

## 🖼️ Screenshots

| Main Viewport (Dark) | Main Viewport (Light) |
| :---: | :---: |
| ![Main Dark](docs/screenshots/main_dark.png) | ![Main Light](docs/screenshots/main_light.png) |

| Ruby Console | Extension Manager | Ghidra Workbench |
| :---: | :---: | :---: |
| ![Ruby Console](docs/screenshots/ruby_console.png) | ![Extensions](docs/screenshots/extensions.png) | ![Workbench](docs/screenshots/workbench.png) |

---

## 🚀 Key Highlights & Features

1. **Native Win32 Shell**
   - `CreateWindowExW` / `RegisterClassExW` message loop, native menu bar, keyboard accelerators, context menu, common file/folder dialogs, DPI awareness, resizable tool panels, dark/light theme, multiple document tabs, persistent settings, and dark title bar where Windows supports it.
2. **GPU Viewport (`wgpu` / D3D12 & Vulkan)**
   - Perspective/orthographic cameras, orbit/pan/zoom, grid and axes, shaded materials, wireframe, hidden line, X-ray, shadows (shadow map with PCF), section plane clipping, CPU picking, frustum culling, offscreen high-resolution rendering, and live swapchain rendering.
3. **Mesh Geometry Kernel & SketchUp-Style Modeling**
   - Polygon mesh with face/edge topology, validation report, connected components, weld/repair, flat normals, ear-clipping triangulation, box/cylinder/cone/sphere/torus/pyramid/rectangle primitives, push/pull extrusion, face inset, ray casting, and transforms.
   - Tools: Select, Eraser, Rectangle, Push/Pull, Move, Orbit, Pan; materials, tags, scenes, groups, component definitions/instances, and undo/redo.
4. **Document & Interchange Formats**
   - Versioned `.sc3d` JSON project files.
   - Wavefront `.obj` read/write and ASCII `.stl` write, implemented in Rust and covered by tests.
5. **Embedded Ruby Subset & Extension Manager**
   - Native tree-walk interpreter with sandboxing, Ruby console, script editor, sample scripts (`extensions/scripted_pyramid.rb`), and a compatibility report.
   - `.rb` scripts and `.rbz` packages (built-in ZIP reader + deflate, safe path extraction, SHA-256 fingerprints, permission gate). Native DLLs are inventoried for inspection only and never loaded.
6. **Ghidra Workbench (Optional)**
   - Native PE parser (headers, sections, imports, exports, dependencies, hash), safe analysis copy creation, Ghidra/Java detection, GUI launch, headless commands, history, and exported Markdown/JSON reports.
7. **Per-User Installer / Uninstaller**
   - `SketchCraft3D_Setup_x64.exe` embeds the app, installs per-user, registers an uninstall entry, creates shortcuts, and copies itself as `Uninstall.exe`.

---

## ⚠️ Current Limitations (Stated Honestly)

- **Official SketchUp C SDK bridge:** proprietary SDK not bundled; SKP read/write is disabled.
- **OpenCascade B-Rep bridge:** detection and FFI boundary documented, no C++ bridge linked (no B-Rep booleans/fillets/STEP).
- **Full Ruby runtime:** embedded subset only (no external Ruby, gems, `require`, classes, hashes, or string interpolation).
- **Ghidra headless end-to-end:** plumbing and PE inspection are tested, but Ghidra was not installed on the build machine.
- **Native/WASM plugins, crash isolation, cryptographic signing:** not loaded/implemented.
- **Boolean mesh operations & surface intersection:** absent rather than faked.
- **MSVC build:** workspace targets `x86_64-pc-windows-msvc` when Visual Studio Build Tools are installed; local release binaries were built with Rust GNU + MinGW.

---

## 🛠️ Local Development & Build Instructions

Requirements: Windows 10/11 x64, Rust stable (`cargo`, `rustc`), Windows SDK import libraries (or MinGW toolchain).

```powershell
git clone https://github.com/rcwpt/sketchcraft3d.git
cd sketchcraft3d

# Build application and installer
cargo build --release -p ca-app
cargo build --release -p ca-setup   # expects dist\CraftAnything3D.exe

# Or use the convenience script
pwsh -File build.ps1
```

### Run & Self-Test

```powershell
.\dist\CraftAnything3D.exe                                    # normal interactive app
.\dist\CraftAnything3D.exe --selftest out.txt                 # automated end-to-end self-test
.\dist\CraftAnything3D.exe --screenshot out.png --width 1440 --height 900 --panel main
```

Screenshots accept `--panel main|workbench|ruby|extensions` and `--theme dark|light`. Settings and helper files are stored under `%APPDATA%\SketchCraft3D` (override with `SC3D_DATA_DIR`).

---

## ⌨️ Keyboard & Mouse Shortcuts

| Context | Shortcuts |
| :--- | :--- |
| **File** | `Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`, `Ctrl+W` |
| **Edit** | `Ctrl+Z`, `Ctrl+Y`, `Delete` |
| **Tools** | `Space` (Select), `E` (Eraser), `R` (Rectangle), `P` (Push/Pull), `M` (Move), `O` (Orbit), `H` (Pan) |
| **View** | `F` (Zoom extents), `Alt+W` (Wireframe), `Alt+H` (Hidden line), `Alt+X` (X-ray), `Alt+S` (Shadows) |
| **Panels** | `Alt+R` (Ruby console), `Alt+D` (Developer workbench), `[` / `]` (Section plane) |
| **Mouse** | Left: active tool · Middle drag: orbit · `Shift`+Middle drag: pan · Wheel: zoom · Right click: context menu · Double-click: fit view |

---

## 📂 Repository Layout

```text
Cargo.toml, Cargo.lock, build.ps1
crates/
  app            native Win32 shell, panels, tools, orchestration, self-test
  win32          Win32/GDI wrappers
  renderer       wgpu renderer (D3D12/Vulkan)
  viewport       camera and screenshot helpers
  geometry       math, mesh, topology, primitives, ops
  document       document model and project persistence (.sc3d)
  formats        OBJ/STL interchange
  ghidra_bridge  PE inspection, Ghidra/Java detection, headless/GUI launch
  extensions     RB/RBZ manager, ZIP reader, permissions
  ruby_runtime   embedded Ruby-subset interpreter
  ruby_api       SketchUp-style API layer and compatibility report
  sketchup_sdk   SDK detection and FFI boundary
  cad_bridge     OpenCascade detection and FFI boundary
  setup          installer/uninstaller
native/          reserved for C/C++ FFI bridges (see docs/ARCHITECTURE.md)
docs/            architecture, compatibility, test evidence, screenshots
packaging/       packaging notes and scripts
extensions/      sample Ruby extensions
```

---

## 👤 Author & Credits

- **Developer**: [rcwpt](https://github.com/rcwpt)
- **Instagram**: [@c.wijaya.t](https://www.instagram.com/c.wijaya.t)
- **Watermark**: *Created with love by rcwpt*

Feel free to connect or send a DM on Instagram if you find this project helpful!

---

## ⚖️ Disclaimer

The application source code in this repository is provided under the MIT license. Ghidra, Java, OpenCascade, and the SketchUp SDK are **not** redistributed here; install them yourself under their respective licenses.
