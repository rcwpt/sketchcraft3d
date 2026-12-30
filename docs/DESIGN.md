# Interface Design Notes

Reading this as: a native professional CAD/modeling workspace for desktop users who value dense, quiet tooling over marketing surfaces, in a "graphite workshop with amber drafting pencil" language, dial ENERGY 1 / RHYTHM 2 / MOTION 1.

## Why the interface looks the way it does

- **Dark default with a real light theme**: CAD tools are used for long sessions and coloured geometry needs a neutral backdrop. A warm-paper light theme is included because the directive requires Windows light/dark themes; both are tested by screenshots.
- **Graphite + amber palette**: neutral greys keep the model the focal point; amber is the single accent used for the active tool, selection edges, focus and primary buttons. It echoes a drafting pencil rather than a generic neon "tech" palette. Tag and axis colours are content colours (data), not decoration.
- **Segoe UI + Consolas**: Segoe UI is the native Windows UI face and renders crisply through GDI; Consolas is reserved for hashes, paths and script output where fixed-width matters.
- **Custom-drawn toolbar and panels rather than a webview**: the directive demands a genuine Win32 interface. Drawing with GDI gives one visual language across toolbar, panels and secondary windows, with native menus and dialogs doing what Win32 does best.
- **Layout**: toolbar for file/edit/view actions; left palette for tools and creation (with text labels, not icon-only memorisation); right panel with tabs for the model's structure (Outliner, Material, Tags, Scenes, Info); native menu bar for everything else; status bar for live hints, counts and GPU frame time. Splitters resize both side panels and persist.
- **Row height and hit targets**: 30–38 px logical rows, 32 px toolbar targets, 30 px action buttons.
- **Secondary windows**: a dedicated Developer Workbench (left navigation + content pages), Ruby Console with a large mono output pane, Script Editor with a native multiline EDIT control, Extension Manager with list + detail + permission-first actions, and a scrollable Compatibility Report. They are separate native top-level windows so the modeling viewport stays uncluttered.
- **Colour usage in 3D**: amber marks selection only; object colours come from the material palette. Hidden line switches the viewport to paper white with dark edges; wireframe uses object colours.
- **Icons**: simple GDI geometric glyphs drawn in code (page, folder, floppy, cube, funnel, eye, etc.) chosen for meaning, not imported from an icon library. The Ruby glyph is a red "Rb" circle because Ruby is the language being scripted.
- **Motion**: hover and active states only. Nothing animates or loops; there is nothing to pause.
- **Accessibility**: every control is reachable with Tab/accelerators or a documented shortcut; native menus and dialogs carry standard keyboard behaviour; focus is visible in EDIT controls and the active tool is marked by both colour and a bar; text colours target WCAG AA contrast against their surfaces in both themes.
- **Honesty in copy**: the About box, Compatibility Report and this documentation state what is missing (SKP, OpenCascade, full Ruby, verified Ghidra analysis) instead of implying completeness. The status bar reports measured frame time, not a hard-coded FPS claim.
