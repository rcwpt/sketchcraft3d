# SketchCraft 3D

A native Windows x64 desktop 3D modeling application written primarily in Rust, with a direct Win32 interface and a wgpu viewport (Direct3D 12, Vulkan fallback). It is built from the "Master Architecture Directive" as an early, working Phase 1–4 build with honest limits documented below. No browser, WebView, local web server or JavaScript UI framework is used.

## What works today

- **Native Win32 shell**: `CreateWindowExW` / `RegisterClassExW` message loop, native menu bar, keyboard accelerators, context menu, common file/folder dialogs, DPI awareness, resizable tool panels, dark/light theme, multiple document tabs, persistent settings, dark title bar where Windows supports it.
- **GPU viewport**: wgpu on Direct3D 12. Perspective/orthographic cameras, orbit/pan/zoom, grid and axes, shaded materials, wireframe, hidden line, X-ray, shadows (shadow map with PCF), section plane clipping, CPU picking, frustum culling, offscreen high-resolution rendering, live swapchain rendering.
- **Mesh geometry kernel**: polygon mesh with face/edge topology, validation report, connected components, weld/repair, flat normals, ear-clipping triangulation, box/cylinder/cone/sphere/torus/pyramid/rectangle primitives, push/pull extrusion, face inset, ray casting, transforms.
- **SketchUp-style modeling**: Select, Eraser, Rectangle, Push/Pull, Move, Orbit, Pan; primitive creation; materials; tags; scenes; groups and component definitions/instances; undo/redo.
- **Document**: versioned `.sc3d` JSON project files (groups, component definitions/instances, transforms, materials, tags, scenes, metadata).
- **Interchange**: Wavefront OBJ read/write and ASCII STL write, implemented in Rust and covered by tests.
- **Embedded Ruby subset + SketchUp-style API layer**: native tree-walk interpreter with sandboxing, Ruby console, script editor, sample scripts, and a compatibility report listing exactly what is and is not implemented.
- **Extension manager**: `.rb` scripts and `.rbz` packages (built-in ZIP reader + deflate, safe path extraction, fingerprints, permission gate, authorise-before-run). Native DLLs are inventoried for inspection only and never loaded. WASM extensions are not loaded.
- **Ghidra workbench**: native PE parser (headers, sections, imports, exports, dependencies, hash), safe analysis copy creation, Ghidra and Java detection, GUI launch, headless analysis/project commands, history, exported Markdown/JSON reports, script listing. Ghidra is optional and launched on demand; the core modeler works without it.
- **Installer/uninstaller**: `SketchCraft3D_Setup_x64.exe` embeds the app, installs per-user, registers an uninstall entry, creates shortcuts and copies itself as `Uninstall.exe`.

## Not implemented (stated honestly)

- **Official SketchUp C SDK bridge**: the SDK is proprietary and was not available in this environment. SKP read/write is disabled and reports that clearly. No SKP round-trip has been tested.
- **OpenCascade B-Rep bridge**: detection and FFI boundary are documented, but no C++ bridge is linked. Robust B-Rep booleans, fillets and STEP are not available.
- **Full Ruby runtime**: no external Ruby, gems, `require`, classes, hashes or string interpolation. The SketchUp compatibility layer covers a documented subset only; existing SketchUp extensions are not expected to run unmodified.
- **Ghidra headless verification against a real Ghidra installation**: the plumbing, PE inspection and launch/error paths are tested, but Ghidra is not installed on the build machine, so an end-to-end headless analysis was not executed here.
- **Native/WASM plugins, crash isolation, cryptographic signing**: not loaded/implemented; fingerprints are SHA-256 display values, not signatures.
- **Boolean mesh operations and surface intersection**: absent rather than faked.
- **MSVC build**: the workspace targets `x86_64-pc-windows-msvc` when built with Visual Studio Build Tools. The binaries in `dist/` were built with the installed Rust GNU toolchain + MinGW linker because MSVC Build Tools are not installed in this environment.

## Build

Requirements: Windows 10/11 x64, Rust stable (`cargo`, `rustc`), Windows SDK import libraries (or the MinGW toolchain). On a machine with Visual Studio Build Tools no extra steps are needed:

```powershell
cargo build --release -p ca-app
cargo build --release -p ca-setup   # expects dist\SketchCraft3D.exe, run after copying it there
```

Convenience script (also handles this machine's `C:\rsbuild\mingw64\bin` linker tools):

```powershell
pwsh -File build.ps1
```

Outputs:

- `dist\SketchCraft3D.exe` - native application
- `dist\SketchCraft3D_Setup_x64.exe` - installer/uninstaller

There is no web build step and no dev/start server. Run the executable directly. When offline, pass `--offline` to Cargo if the crate cache is already populated.

## Run and test

```powershell
.\dist\SketchCraft3D.exe            # normal interactive app
.\dist\SketchCraft3D.exe --selftest out.txt   # automated end-to-end self-test
.\dist\SketchCraft3D.exe --screenshot out.png --width 1440 --height 900 --panel main
```

Screenshots accept `--panel main|workbench|ruby|extensions`, `--theme dark|light`. The app stores settings, projects helpers, analysis copies, reports, extensions and scripts under `%APPDATA%\SketchCraft3D` (override with `SC3D_DATA_DIR`).

## Repository layout

```text
app/
  Cargo.toml, Cargo.lock, build.ps1
  crates/
    app          native Win32 shell, panels, tools, orchestration, self-test
    win32        Win32/GDI wrappers
    renderer     wgpu renderer (D3D12/Vulkan)
    viewport     camera and screenshots helpers
    geometry     math, mesh, topology, primitives, ops
    document     document model and project persistence
    formats      OBJ/STL interchange
    ghidra_bridge  PE inspection, Ghidra/Java detection, headless/GUI launch
    extensions   RB/RBZ manager, ZIP reader, permissions
    ruby_runtime embedded Ruby-subset interpreter
    ruby_api     SketchUp-style API layer and compatibility report
    sketchup_sdk SDK detection and FFI boundary
    cad_bridge   OpenCascade detection and FFI boundary
    setup        installer/uninstaller
  native/        reserved for C/C++ FFI bridges (see docs/ARCHITECTURE.md)
  docs/          architecture, compatibility, test evidence, screenshots
  dist/          built executables
  packaging/     packaging notes and scripts
  resources/, plugins/, extensions/, tools/ghidra/, tests/, benchmarks/
```

## Keyboard and mouse

File: Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S, Ctrl+W. Edit: Ctrl+Z, Ctrl+Y, Delete. Tools: Space (Select), E (Eraser), R (Rectangle), P (Push/Pull), M (Move), O (Orbit), H (Pan). View: F (Zoom extents), Alt+W (Wireframe), Alt+H (Hidden line), Alt+X (X-ray), Alt+S (Shadows). Alt+R (Ruby console), Alt+D (Developer workbench). `[` and `]` move the section plane. Mouse: left uses the active tool, middle drag orbits, Shift+middle drag pans, wheel zooms, right click opens the context menu, double-click fits the view.

## Licence and third-party SDKs

The application code in this workspace is provided as the project source. Ghidra, Java, OpenCascade and the SketchUp SDK are not redistributed here; install them yourself under their own licences.
