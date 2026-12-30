# Compatibility & Interoperability Report

This report is generated from the code and the evidence gathered on the build machine (Windows x64, Intel UHD Graphics via Direct3D 12, Rust 1.99.1 GNU toolchain, no MSVC Build Tools, no Ghidra, no OpenCascade, no SketchUp SDK, Java 17 detected).

## Feature matrix

| Directive area | Status | Evidence / limit |
|---|---|---|
| Native Win32 window, menu bar, accelerators, dialogs, status bar, tabs, dockable resizable panels, DPI awareness, dark/light theme, persisted workspace | **Implemented** | Live window capture, self-test, source |
| Direct Win32 ownership (no winit, no Electron/Tauri/WebView/server) | **Implemented** | `ca-app` creates windows via `CreateWindowExW`; GPU surface attached to child HWND |
| wgpu viewport on D3D12 | **Implemented** | Self-test: live swapchain render on Intel UHD via Dx12 |
| Perspective/orthographic, orbit/pan/zoom, grid, axes, selection highlight, wireframe, hidden line, X-ray, shadows, section plane, picking, raycasting, frustum culling, screenshots | **Implemented** | Pipelines exercised by self-test; screenshots in `docs/screenshots` |
| GPU instancing | **Not implemented** | Component instances share a definition mesh but are drawn as separate draw calls (shared source data, no instance buffer) |
| Mesh kernel: vertices, edges, faces, polygons, normals, topology, validation, connected components, transforms, extrusion, inset/offset, repair, spatial ray query | **Implemented** | 14 geometry unit tests + self-test |
| Boolean operations, surface intersection | **Not implemented** | Absent; no fake implementation |
| OpenCascade B-Rep integration | **Not integrated** | Detection + FFI boundary only; OCCT not installed |
| Official SketchUp C SDK read/write and round-trip | **Not available** | SDK not installed. Interoperability report: **no SKP conversion has been run; no SKP compatibility is claimed.** |
| OBJ / STL interchange | **Implemented and tested** | `ca-formats` 4 tests; self-test exports 87,574 chars OBJ / 1,804 STL facets and re-imports 22 objects |
| SketchUp-style tools (Rectangle, Push/Pull, Move, Erase, Select, Orbit, Pan, primitives) | **Implemented** | Self-test creates a face, extrudes to a watertight solid (volume 2.707), moves 1.402, undo/redo restores |
| Groups, component definitions/instances, transforms, materials, tags, scenes, metadata | **Implemented** | `ca-document` tests; demo scene has 1 definition / 3 instances |
| Embedded Ruby runtime | **Partial** | Ruby subset interpreter with sandbox; not full Ruby (no gems, require, classes, hashes, metaprogramming) |
| SketchUp Ruby API compatibility | **Partial** | Documented subset only; compatibility report in-app |
| Optional bridge to an installed SketchUp application | **Not implemented** | No automation bridge |
| RBZ installation, script editor, console, history, dependency inspection | **Implemented** | RBZ ZIP test (stored + deflate), safe-path tests, self-test runs an authorised `.rb` extension |
| Plugin sandboxing / permission controls / fingerprints | **Partial** | Script-level sandbox and permissions + SHA-256 fingerprints; no OS-level crash isolation, no cryptographic signatures |
| Native SketchCraft plugins, WASM extensions | **Not implemented** | Native DLLs can be registered for inspection only; never loaded |
| Ghidra GUI launch, detection, configurable folder, Java detection | **Implemented** | Detection runs at startup; Java 17 found; Ghidra not present, so launch path returns a clear error |
| Ghidra project/headless analysis/script post-processing | **Implemented, unverified end-to-end** | Process plumbing and worker queue exist; no Ghidra installed to run a real headless analysis |
| PE inspection, imports/exports, dependencies, hashes, safe analysis copies, reports, history | **Implemented and tested** | `ca-ghidra-bridge` tests inspect the test executable; workbench screenshot shows `SketchCraft3D.exe` PE data |
| Installer/uninstaller | **Implemented; file install/uninstall verified** | Installed app passed 20/20 self-test; uninstall removed files/folder. Shortcut and registry writes were denied by this session's file/registry sandbox on this machine, so they are implemented but not runtime-verified here. |
| Multithreaded background import/export | **Not implemented** | Modeling and exports are synchronous; Ghidra headless is the only background worker |

## SKP interoperability report

- Official SketchUp C SDK: **not installed** (`SKP_SDK_DIR`, `SKETCHUP_SDK_DIR`, `tools/sketchup_sdk`, `C:\SDK\SketchUp`, `C:\SketchUpSDK` scanned).
- SKP read/write: **disabled**.
- Tests run against real SKP files: **none**.
- Files produced instead: `.sc3d` (native JSON), `.obj`, `.stl`.
- When the SDK is supplied, build with `--features skp-sdk` and the SDK library on the link path; the FFI surface is declared in `crates/sketchup_sdk`. A conversion report (`SkpAttempt`) exists to record entity/group/component/material/scene counts per file; it has not been exercised because no conversion can run without the SDK.

## Ruby / SketchUp API compatibility summary

Implemented (see the in-app Compatibility Report for the full list):

- Language: numbers, strings, booleans, nil, arrays, arithmetic, comparisons, `&&`/`||`/`!`, `if`/`elsif`/`else`/`unless`, statement modifiers, `while`, `break`, `next`, `def`/`return`/recursion, blocks (`do |x| ... end`, `{ |x| ... }`) on `Array#each/#map/#select`, `puts`/`print`/`p`/`raise`, common String/Array/Number helpers. Limits: 2,000,000 steps, call depth 96.
- API: `Sketchup.active_model`, `Sketchup.version`; `Model#entities, #title, #title=, #path, #save, #start_operation, #commit_operation, #abort_operation`; `Entities#add_group, #add_face, #to_a, #length, #clear!, #[]`; `Group#entities, #name, #name=, #transform!, #erase!, #hidden=, #layer=, #material=, #typename, #valid?`; `Geom::Transformation.translation/#scaling`; `Geom::Point3d.new`, `Geom::Vector3d.new`.
- Not implemented: `require`/`load`, gems, classes/modules, hashes, symbols, string interpolation, exceptions, lambdas, tools, UI, observers, view/renderer, materials/tags collections, component editing, face geometry queries, selection, Ruby-side file/network access.

The real SketchUp Ruby API belongs to the SketchUp runtime. This layer reimplements a small compatible subset on the SketchCraft document model. **Existing SketchUp extensions are not expected to run unmodified**, and the app never claims otherwise.

## Extension security

- `.rb` and `.rbz` inputs are installed **disabled**; running requires an explicit authorisation dialog that lists declared permissions, fingerprint, source and path.
- RBZ extraction rejects absolute paths, `..`, drive prefixes, >1024 entries and >64 MB expanded data; ZIP64 is rejected with a clear message.
- Scripts execute in the interpreter sandbox. `model_write` gates document edits; `file_write` gates `Model#save`. No network, process, file-system or native APIs exist in the interpreter.
- Permissions from a manifest are declarative; the runtime only interprets `model_write` and `file_write`, and never grants network access.
- Native DLLs registered for inspection are copied and hashed but never loaded. WASM is not loaded.
- Fingerprints are SHA-256 values formatted for display; they are **not** cryptographic signatures.

## Ghidra feature checklist

Implemented: launch GUI; detect installation; configure folder; detect Java (JAVA_HOME, PATH, standard JDK folders); read Ghidra version and compare Java requirements; reference/create project via `analyzeHeadless`; add EXE/DLL; PE headers, sections, imports, exports; dependency resolution against Windows system folders; function/disassembly/decompiler/call graph/xref inspection via launching Ghidra on the binary/project (not reimplemented natively); string search via Ghidra; headless analysis; structured Markdown/JSON reports; association with the queue record; installation/history/queue/report/script/dependency panels; safe analysis copy + hash.

Not verified here: any step that requires an actual Ghidra installation (GUI launch success, project creation, headless analysis, post-script execution, string search). The workbench reports these failures clearly instead of pretending.
