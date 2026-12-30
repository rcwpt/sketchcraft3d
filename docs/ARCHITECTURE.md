# Architecture

## Shape of the system

SketchCraft 3D is a native Windows desktop application. The UI is drawn by the application itself with GDI into a Win32 window (plus native Win32 common controls, menus, dialogs and menu bar); it is not a web page in a wrapper. The 3D viewport is a child Win32 window (`SketchCraftViewport`) whose swapchain and rendering are owned by a Rust `wgpu` renderer on the Direct3D 12 backend (Vulkan accepted as fallback).

```text
Win32 message loop (SketchCraftMain)
 ├─ GDI custom-drawn chrome: toolbar, tabs, left tool palette, right dock panel, status bar
 ├─ Child HWND viewport → ca-renderer (wgpu) → surface present
 ├─ Native menu bar + accelerator table + context menu
 ├─ Common dialogs: GetOpenFileNameW / GetSaveFileNameW / SHBrowseForFolderW
 ├─ Workbench window → ca-ghidra-bridge (PE parser, process launch, reports)
 ├─ Ruby console + Script Editor → ca-ruby-runtime → ca-ruby-api → ca-document
 └─ Extension Manager → ca-extensions → ca-ruby-api
```

The core model (`ca-document`, `ca-geometry`, `ca-formats`) has no dependency on Win32, wgpu or the UI. `ca-viewport` holds only the camera mathematics. `ca-renderer` depends on `ca-geometry` and `ca-viewport`, and receives flattened `DrawItem` data, not the document type.

## Crates

| Crate | Responsibility | Notes |
|---|---|---|
| `ca-geometry` | `Vec3`, `Mat4`, polygon `Mesh`, topology, validation report, primitives, extrude, inset, repair, ray casting, triangulation | 14 unit tests |
| `ca-viewport` | Orbit/pan/zoom camera, perspective and orthographic projections, ray unprojection, `CameraState` persistence | 4 unit tests |
| `ca-document` | Objects (groups and component instances), definitions, materials, tags, scenes, metadata, JSON project format `sketchcraft3d` v1 | 3 unit tests |
| `ca-formats` | Wavefront OBJ export/import, ASCII STL export | 4 unit tests |
| `ca-renderer` | wgpu device/surface, pipelines, WGSL shaders, shadow map, offscreen readback, culling | D3D12 live surface exercised by the app self-test |
| `ca-win32` | Window classes, GDI `Canvas`, menus, dialogs, DPI, dark title bar, accelerators | Raw `windows-sys` calls |
| `ca-ghidra-bridge` | PE inspector, SHA-256, analysis copies, Java/Ghidra detection, `analyzeHeadless`/`ghidraRun` process driving, report writer | 4 unit tests |
| `ca-extensions` | Extension registry, loose `.rb` scan, RBZ ZIP reader (stored/deflate), safe extraction, fingerprint, permission gate, uninstall | 3 unit tests |
| `ca-ruby-runtime` | Lexer, parser, tree-walk interpreter for a Ruby subset: variables, control flow, methods, blocks, arrays, strings, host method dispatch | 6 unit tests |
| `ca-ruby-api` | SketchUp-style host over the document (`Sketchup`, `Geom`, model/entities/group/face), permission checks, compatibility report | 3 unit tests |
| `ca-sketchup-sdk` | Official SDK detection and documented FFI boundary behind the optional `skp-sdk` feature | 1 unit test |
| `ca-cad-bridge` | OpenCascade detection and documented FFI boundary | 1 unit test |
| `ca-app` | Win32 shell, panels, tools, commands, self-test, screenshots | 20-step end-to-end self-test |
| `ca-setup` | Installer/uninstaller with embedded application | tested install/uninstall |

Total library unit tests: 43, all passing.

## Graphics pipeline

- **Surface**: `wgpu::Instance` with `DX12 | VULKAN`, adapter requested with `HighPerformance`, device requested with downlevel defaults. Surface attaches to the child HWND through `raw-window-handle`; presentation via `Queue::present`. The swapchain format prefers non-sRGB `Bgra8Unorm` so GDI-drawn UI colors and viewport colors match directly.
- **Pass 1 - shadow map**: 2048² `Depth32Float` rendered from a directional light with an orthographic light view-projection. The shadow pass uses a globals bind group without the shadow texture (a texture cannot be sampled while being written in the same encoder).
- **Pass 2 - main pass**: sky-free solid background; opaque meshes; alpha-blended meshes (materials with opacity < 1 or X-ray mode, depth write off); polygon edge overlay; grid and axes lines. Section plane clipping is done in the fragment shader with a world-space plane.
- **Shading**: directional light + hemisphere ambient, optional 3×3 PCF shadow lookup, hidden-line override (near-white faces), selection accent mix (amber). Wireframe mode replaces triangle rendering with a line-list pipeline built from triangle edges.
- **Culling**: each item's local AABB is transformed to world space and tested against the four clip-space side planes before buffers are created.
- **Offscreen path**: `render_offscreen` renders to a texture with `COPY_SRC`, copies to a mapped buffer with 256-byte row alignment, and returns BGRA pixels used for screenshots and UI composition. The live path and offscreen path share all pipelines.
- **Picking**: CPU ray casting from the camera through the cursor, transformed into each object's local space, against the polygon mesh triangles (Möller–Trumbore).

## Modeling tools

- **Rectangle**: ray/ground intersection at y = 0, snapped to 0.1, creates a single quad face object.
- **Push/Pull**: picks a face, records a base mesh copy and extrudes the face along its normal by the vertical drag distance (orthographic or perspective world-per-pixel scale). A face on a closed shell is replaced by the moved cap; a free boundary face keeps a reversed bottom cap so the result is a closed solid. Edges of closed results are re-oriented outward by signed volume.
- **Move**: drags the selection on a horizontal plane through the picked point; undo snapshot is taken at drag start.
- **Eraser**: picks and deletes an object with undo.
- **Select**: single click, Shift/Ctrl toggle, double-click fits view to object or model.
- **Orbit/Pan**: tools, middle-button drag, Shift+middle drag, wheel zoom.

## Document and persistence

`Document` serialises to JSON with a `format`/`version` guard. Component instances reference a `ComponentDef`; one definition mesh is shared by all instances, and material fallback comes from the definition when an instance has no override. Scenes store camera state and hidden tag IDs. Undo/redo stores document snapshots per tab (up to 40 steps). Settings, Ghidra workspace, extension registry and sample scripts live under `%APPDATA%\SketchCraft3D` (or `SC3D_DATA_DIR`).

## FFI boundaries

Only two native boundaries are planned, both documented and inert in the default build:

1. **SketchUp C SDK** (`ca-sketchup-sdk`, feature `skp-sdk`): `extern "C"` declarations for `SUInitialize`, `SUTerminate`, `SUModelCreateFromFile`, `SUModelSaveToFile`, `SUModelRelease`, `SUModelGetEntities`, `SUString*`. Linkage is intended to be supplied by the SDK's `SketchUpAPI.lib`. Without the SDK the feature is off, SKP import/export is unavailable, and the UI says so.
2. **OpenCascade** (`ca-cad-bridge`, feature `occt`): a deliberately small C++ bridge would expose `brep_shape_from_mesh`, `brep_boolean`, `brep_tessellate`, `brep_release`. Polygon meshes and B-Rep shapes remain separate representations. No C++ sources are built in this repository yet.

All other native calls are direct `windows-sys` bindings from Rust; there are no C/C++ shims for the UI.

## Dependencies (evaluated, not auto-added)

- `windows-sys` 0.59 - raw Win32 bindings, minimal compile cost; chosen over the higher-level `windows` crate (which also needs import-library tooling on GNU).
- `wgpu` 30.0.2 + `pollster` 1.0 + `bytemuck` 1 + `raw-window-handle` 0.6 - mature GPU abstraction with a D3D12 backend and an offline-available dependency set. `winit` was not used: the app owns its Win32 window directly.
- `serde`/`serde_json` - project files, settings, workspace and extension registry. `rusqlite` was not available in the offline cache and is unnecessary at this scale; `zip` was replaced by a ~140-line ZIP central-directory reader over `flate2`.
- `png` - screenshot encoding.
- `sha2`/`hex` - fingerprints and hashes.
- `flate2` - RBZ deflate inflation.
- `chrono` - local timestamps in records and reports.
- Not added: `egui`/`iced` (the main UI must be native Win32), `rfd` (replaced by direct `GetOpenFileNameW`/`SHBrowseForFolderW`), `tokio` (a single worker thread with an `mpsc` channel is sufficient for headless Ghidra), `rayon` (scene sizes are small; no measurable need yet).

## Threading and performance

Rendering, UI and document edits run on the UI thread. Ghidra headless runs on a worker thread; a 250 ms window timer polls the result channel so the UI stays responsive and Ghidra memory is only used during an explicit headless run. The app caches GPU buffers per frame (created per item), compiles with thin LTO and size-limited dev info, and avoids background services. Ghidra and Java are only spawned on demand. Settings/registry writes are small JSON files.

## Deviations from the directive and why

- **MSVC vs GNU**: MSVC Build Tools are absent on this machine; the same workspace builds for `x86_64-pc-windows-msvc` when they are present. `dist/` binaries are GNU-linked.
- **DirectWrite/Direct2D**: GDI is used for UI text and shapes, which keeps the interface fully native and dependency-free; DirectWrite/Direct2D remain a reasonable future upgrade for text quality and per-monitor scaling.
- **SQLite (`rusqlite`)**: not in the offline crate cache; JSON metadata files are used instead.
- **Ruby**: no external Ruby runtime or `mlua` in the offline cache; a self-contained Ruby-subset interpreter written in Rust was implemented instead, with an explicit compatibility report.
- **Ghidra**: implemented as an external companion (launch + headless CLI + native PE analysis); it is not re-implemented in Rust.
