<p align="center"><img src="docs/images/logo.svg" width="128" alt="dowel-craft"></p>

<h1 align="center">dowel-craft</h1>

<p align="center">English · <a href="docs/ru/README.md">Русский</a></p>

<p align="center">
  <a href="https://github.com/shoman4eg/dowelcraft/actions/workflows/ci.yml"><img src="https://github.com/shoman4eg/dowelcraft/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/shoman4eg/dowelcraft/releases"><img src="https://img.shields.io/github/v/release/shoman4eg/dowelcraft?include_prereleases" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/shoman4eg/dowelcraft" alt="License"></a>
</p>

> ⚠️ **Early alpha.** The program is under active development: expect bugs, and the `.dcraft` project format may still change. Double-check sizes and drilling before sending anything to production.

dowel-craft designs cabinet furniture: wardrobes, kitchens, chests of drawers, vanities, shelving. From the model it computes the parts, sheet cutting, the bill of materials and the drawings. Bazis-Mebelshchik models (`.b3d`, `.fr3d`) can be opened and exported, and cutting projects are written in the BAZIS-Raskroy format.

Runs on Linux, macOS and Windows. It has a desktop window, a command line and an MCP server, so an AI assistant (Claude and others) can design furniture too.

![A kitchen is put together module by module, then cut into sheets](docs/images/assembly.gif)

> dowel-craft is an independent project, not affiliated with Bazis-Center. “Bazis-Mebelshchik” and “BAZIS-Raskroy” are mentioned only to describe file-format compatibility.

## Contents

- [Install](#install)
- [Features](#features)
- [Screenshots](#screenshots)
- [The window](#the-window)
- [Hotkeys](#hotkeys)
- [Command line](#command-line)
- [MCP: design with AI](#mcp-design-with-ai)
- [Files](#files)
- [Building from source](#building-from-source)
- [Code layout](#code-layout)
- [Releasing](#releasing)

## Install

**Homebrew** (macOS, Linux):

```sh
brew tap shoman4eg/tap
brew trust shoman4eg/tap
brew install dowel-craft
```

This installs `dowel-craft`; macOS does not block Homebrew installs, so no quarantine step is needed.

On macOS, `brew install --cask dowel-craft-app` also puts **Dowel Craft** with its icon into Applications and Launchpad. The app is not notarized yet; if macOS refuses to open it, run `xattr -dr com.apple.quarantine "/Applications/Dowel Craft.app"`.

**Or** download a build from [Releases](https://github.com/shoman4eg/dowelcraft/releases):

| System | Installer | Archive |
|---|---|---|
| Windows x86_64 | `dowel-craft-windows-x86_64.msi` | `dowel-craft-windows-x86_64.zip` |
| macOS Apple Silicon (M1 and newer) | `dowel-craft-macos-arm64.dmg` | `dowel-craft-macos-arm64.tar.gz` |
| macOS Intel | `dowel-craft-macos-x86_64.dmg` | `dowel-craft-macos-x86_64.tar.gz` |
| Linux x86_64 | — | `dowel-craft-linux-x86_64.tar.gz` |

- **Windows `.msi`:** installs into Program Files, adds Dowel Craft to the Start menu, opens `.dcraft` projects with a double click and puts `dowel-craft` on `PATH`.
- **macOS `.dmg`:** open it and drag Dowel Craft onto Applications.

The archives need no installing: unpack and run `dowel-craft`. It is one program:
- `dowel-craft` or `dowel-craft project.dcraft` — the window;
- `dowel-craft cut …`, `dowel-craft spec …` and the other commands — the command line;
- `dowel-craft mcp` — the MCP server for AI.

On Windows the archive also has `dowel-craft.com`: in a terminal `dowel-craft` runs it, so command output shows up there.
The macOS archive also has `Dowel Craft.app`.

- **macOS:** builds are not signed, so the system blocks the first launch. Right-click the app → Open, or remove the quarantine flag: `xattr -dr com.apple.quarantine "/Applications/Dowel Craft.app"` (for an archive: `xattr -dr com.apple.quarantine dowel-craft-macos-*`).
- **Windows:** SmartScreen may warn about an unknown publisher — “More info” → “Run anyway”.
- **Linux:** needs the usual desktop libraries (Wayland or X11, Vulkan/OpenGL), present on any graphical system.

## Features

### Design
- **Cabinet templates:** floor cabinet, wall cabinet, L-shaped corner unit, countertop. The cabinet buttons open a “New cabinet” window: sizes, plinth (none, board, legs), doors, evenly spaced shelves, materials, with a front view of the result beside the form. Change the width later and every part is recalculated.
- **Cabinet options:** size, plinth (a board or adjustable legs), back panel (nailed on or in grooves: the sides, bottom and top get a groove 1 mm wider than the back panel, 8 mm deep, 16 mm from the back edge; width, depth and offset are adjustable), partitions, shelves per section, doors, drawers (front heights bottom to top, or “auto” — sharing the free height equally), carcass and front materials, edge banding.
- **Fill an opening with the mouse:** shelf, partition, door, drawers — click inside an opening in 3D (it turns to look from the front) and the part fits between its neighbours. Offsets are adjustable. A second door cannot be placed into an occupied opening.
- **Free panels** drawn by two corners in the front, left or top view (part corners attract the mouse): move, rotate, array copy, mirror, resize with handles. Contour: fillets, chamfers, cut-outs, grooves along an edge. LED strip grooves have their own form with a preview and insets from the ends.
- **Grooves** show on part drawings (with width × depth), in “Panels for production” and are kept in `.b3d` export; BAZIS-Raskroy XML does not get them yet.
- **Explode a template** — the cabinet becomes a set of panels you can edit one by one.
- **Groups (blocks):** group the selection, move and copy it as a whole.
- **Open doors and drawers** in 3D, all or only the selected ones: doors swing, drawers slide out; parts that hit something turn red.
- **Machining in 3D** shows blind and through holes and straight grooves at their specified depths. Fittings have a metallic finish. Rails without a 3D model appear as cylinders sized to their bounds.
- **Ruler:** measure between part corners and contour points in 3D and “4 windows”.
- **Dimensions in 3D:** two part corners and a place for the line (D); a dimension follows the parts and is saved in the project. “Cabinet dimensions” places the usual ones in one click.
- **Guide lines:** helper lines along X, Y or Z. Press Shift+G, click a part edge (in 3D from the front, left or top), move the mouse or type the offset (`-50` for the other side) and click; drag a line to move it; right click cancels. The “Guide lines” panel lists them: add by number, hide or show (eye), edit, remove. They are drawn across the whole window. Right click on a part adds one at its edge. Dragged parts, size handles and the ruler snap to them. They are saved in the project.
- **Selection:** click (click the same spot again to take the part behind it), Ctrl+click, a Shift+drag frame, “Select the same material”; **mass replacement** of a material or edge banding in the whole project or in the selection.
- **Formulas in fields:** `600-4`, `(W-T)/2` (W, H, D, P, T — cabinet width, height, depth, plinth, thickness).
- **Undo and redo** for every change; an invalid change (a shelf above the cabinet, etc.) is rejected and the reason is shown at the bottom of the window.
- **Several projects** in tabs, with a reminder about unsaved changes — when closing a tab and when closing the window.

### Fasteners and hardware
- **Fasteners** with drilling on both parts of every joint: confirmat screws, cam locks (Minifix), dowels, shelf supports, “Minifix + dowel”. The cam cup can face inside or outside the carcass.
- **32 mm system:** spacing between fastener points is a multiple of 32 mm, centred on the joint; shelf supports get spare holes (2 below and 2 above, 32 mm apart) so a shelf can be moved.
- **Fastener scheme editor:** your own drilling schemes — face and edge holes with a section of the joint, offsets, spacing, article, price, composite fasteners.
- **Hinges and drawer runners** come with doors and drawers, with their own drilling.
- **Bazis hardware models** (`.fr3d`: baskets, hinges, handles, sockets) — a folder library with previews; their holes are drilled into the panels they touch; round socket openings are cut right through, and any model can be let into its panel with one button.
- **Automatic hinges and handles:** select a door and a side panel (or a front) and press “Place” — a `.fr3d` hinge or handle is put where it belongs and drilled into both parts; doubtful cases are refused with a reason.
- **Drilling scheme** on the part drawings, with hole coordinates.

### Viewing
- **3D** with orbit, pan and zoom; display modes: solid, hidden lines thin, wireframe, transparent (x-ray), textured.
- **“4 windows”:** front, left, top and 3D at once; any window can be maximized.
- **Front, left and top views** right in 3D (keys 1–3, or “4 windows”): a selected panel gets size handles, the cabinets' width and height are written in the front view.
- **Material textures:** an image library with search, Baltlaminat decor lookup by article number, adjustable texture tile size, turning by 90° (T).
- **Model structure:** the product tree, hiding parts and groups, dragging parts and groups from one group to another.
- **Grid** in 3D, with an adjustable step.

### Output
- **Parts:** a table with cut sizes, material and edge banding.
- **Sheet cutting:** tries many layouts — fewest sheets first, then the largest single offcut. Sheet size, kerf and edge trim per material.
- **Documents:**
  - cutting maps and “Panels for production” (printable HTML, PDF);
  - a BAZIS-Raskroy project (XML, the same as Mebelshchik writes it);
  - an OBJ 3D model for visualisation (Blender, 3ds Max, SketchUp Pro): parts as named objects, hardware meshes, materials with textures in a .mtl, mm;
  - programs for CNC machines: Homag/Weeke (MPR), Biesse (BPP, CIX), IMA (FMC), HolzHer (HOP), TpaCAD (TCN) and DXF — face and end drilling from both sides, grooves, shaped contours and cutouts, with a list of what is not in them (experimental: checked against sample files, not on a machine);
  - specification and cost estimate (CSV for Excel): boards in m², edge banding in m, hardware in pcs; with prices (per m² or per sheet, per metre, per piece) — sums, the total cost and the weight of the product (from the weight of 1 m² of each board);
  - assembly and part drawings (A4, HTML or PDF);
  - a model for Bazis-Mebelshchik (`.b3d`).
  - every one of them, made from a sample kitchen: [examples/kitchen](examples/kitchen).
- **Model check:** overlapping parts, fasteners missing a panel, hardware without a panel, parts larger than a sheet.

### Bazis compatibility
- Open `.b3d` and `.fr3d` models for viewing, cutting and documents; “Make editable” turns a model into your own project. A board glued on a face (a double worktop) becomes a part of its own, “1a”; cutouts, grooves and pockets of the panels are read.
- Export your project to `.b3d`.
- Run BAZIS-Script scripts (`.js`) that build and change the model; script dialogs are shown. Details (in Russian): [docs/scripts.md](docs/scripts.md).

### Other
- Interface scale 75–200% (Edit → Settings).
- Saving never leaves a half-written file: the project is written beside the old one and replaces it only when complete.
- Autosave keeps recovery copies of unsaved projects separately from project files; after a crash they can be recovered, saved as a copy or removed. The interval and the on/off switch are in Edit → Settings. Before replacing materials, exploding modules and other bulk operations, local backups are created; File → Local backups… restores them.
- English and Russian: the window (Edit → Settings → Language; English by default), and the command line and MCP server with `--lang ru` or `DOWEL_LANG=ru` (messages, part names, cutting maps, drawings, CSV).
- Every hotkey is configurable. A panel pulled out into a window comes back with “View → Put the panels back”.
- “Project dependencies” collects the used `.fr3d` models beside the project, so its folder can be moved to another computer, and shows missing ones.
- An AI assistant can edit the project right in the open window (Linux and macOS).

## Screenshots

| | |
|---|---|
| ![Turning the 3D view](docs/images/rotate.gif) **3D** with Baltlaminat decor textures: drag to turn | ![Display modes](docs/images/views.gif) **Display modes:** textures, solid, hidden lines, wireframe, X-ray, 4 windows |
| ![X-ray](docs/images/xray.png) **X-ray:** shelves, fasteners and part axes are visible | ![4 windows](docs/images/quad.png) **4 windows:** front, left, top and 3D |
| ![Wireframe](docs/images/wire.png) **Wireframe** | ![Front view](docs/images/front.png) **3D from the front:** placing shelves, doors and drawers |
| ![Parts](docs/images/parts.png) **Parts:** cut sizes, material, edge banding | ![Cutting](docs/images/cut.png) **Sheet cutting** with usable offcuts |

## The window

```
dowel-craft [project.dcraft | model.b3d]
```

- **Top** — a button bar (new, open, save, undo, export, analyze) and the menus.
- **Left** — “Tools” (what to create and how to modify it), “Project” (materials and edge banding), “Hardware” (the model library).
- **Centre** — “3D” (with the “4 windows” button), “Front”, “Parts”, “Cutting”.
- **Right** — “Model structure” and the “Properties” of the selection.
- **Bottom** — a hint on what to do next, and errors.

First piece of furniture: “Project” → “New material” → “Tools” → floor cabinet → its sizes in “Properties” → shelves and doors by clicking into an opening → “Cutting” and “File → Export”. The full guide is [docs/help.en.md](docs/help.en.md) (also in the program under “Help”).

## Hotkeys

Defaults (change them in “Edit → Settings…”):

| Keys | Action |
|---|---|
| 1, 2, 3, 4 | 3D camera: front, left, top, axonometric |
| 5 | zoom to fit |
| Ctrl+1, 3, 4 | tab: 3D, parts, cutting |
| Alt+1…5 | 3D display: solid, hidden thin, wireframe, transparent, textured |
| Ctrl+S | save |
| Ctrl+Z / Ctrl+Y | undo / redo |
| Shift + drag | selection frame (Ctrl+Shift — add to the selection) |
| M | ruler: click two points (snaps to part vertices) |
| D | dimension: two part corners, then the place of the line (Space — another side, Shift — straight) |
| T | turn the texture of the selected panels by 90° |
| Alt while rotating | snap the view to the axes: front, back, sides, top, bottom |
| G | move the selection: the mouse, or X, Y, Z for an axis and a number; click or Enter — put down, Esc — cancel |
| Shift+G | a guide line: click a part edge, move or type the offset, click (right click — cancel) |
| O | open or close the selected doors and drawers, all if none is selected (what hits turns red) |
| Del | delete the selection |
| F7 | grid |
| Esc | leave the tool or clear the selection |

Mouse in 3D: left button orbits (or drags the selected part), right button pans, the wheel zooms (out only until the model is a tenth of the window), Ctrl+click adds to the selection.

## Command line

A model is a Bazis `.b3d` file or your own `.dcraft` project.

| Command | What it does |
|---|---|
| `dowel-craft spec <model> [-o out.csv]` | parts specification |
| `dowel-craft cut <model> [-o maps.html] [--sheet 2800x2070] [--kerf 4] [--trim 10]` | cutting: maps and “Panels for production” |
| `dowel-craft smeta <model> [-o smeta.csv] [--coef 1.2]` | board, edge banding and hardware usage, like the Bazis estimate, with prices, sums and weight |
| `dowel-craft raskroy <model> [-o project.xml] [--sheet 2800x2070]` | a BAZIS-Raskroy project |
| `dowel-craft cnc <model> [-o folder] [--format mpr,bpp,…] [--banded]` | programs for CNC machines (all formats by default) and `parts.csv`; `--banded` — parts come to the machine already edge-banded |
| `dowel-craft drawings <model> [-o drawings.html\|.pdf]` | assembly and part drawings |
| `dowel-craft check <model>` | model check |
| `dowel-craft dump <file.b3d> [depth]` | the Bazis model tree (for debugging) |
| `dowel-craft import <file.b3d> [-o project.dcraft]` | Bazis model → your project |
| `dowel-craft b3d <project.dcraft> [-o model.b3d]` | your project → Bazis model |
| `dowel-craft obj <model> [-o model.obj]` | 3D model for visualisation (OBJ + MTL) |
| `dowel-craft script <project.dcraft> <script.js>` | run a Bazis script on the project |
| `dowel-craft design <project.dcraft> <command> ['{json}']` | a project command; the file is created if missing |

`--sheet` is the sheet size in mm, `--kerf` the saw kerf, `--trim` the edge trim, `--coef` the usage factor. For a `.dcraft` project they come from the materials unless given.

Output is in English; add `--lang ru` (or set `DOWEL_LANG=ru`) for Russian messages, part names and documents.

A whole project from the command line:

```sh
dowel-craft design wardrobe.dcraft material.add '{"name":"Chipboard White 16","thickness":16,"sheet":[2750,1830]}'
dowel-craft design wardrobe.dcraft edge.add '{"name":"PVC 0.4","thickness":0.4,"width":19}'
dowel-craft design wardrobe.dcraft cabinet.add '{"width":1200,"height":2200,"depth":600,"material":"Chipboard White 16","edge":"PVC 0.4","plinth":80,"doors":2}'
dowel-craft design wardrobe.dcraft shelf.add '{"cabinet":1,"height":700}'
dowel-craft cut wardrobe.dcraft
```

`dowel-craft design --help` lists every command with its parameters (materials, edge banding, cabinets, drawers, corner units, countertops, panels, blocks, fasteners, undo).

## MCP: design with AI

`dowel-craft mcp` runs an MCP server (JSON-RPC over stdio). Claude Code picks it up automatically in this repository through `.mcp.json`.

Elsewhere, with Claude Code:

```sh
claude mcp add dowel-craft -- dowel-craft mcp
```

Other MCP clients take the same in their settings:

```json
{
  "mcpServers": {
    "dowel-craft": { "type": "stdio", "command": "dowel-craft", "args": ["mcp"] }
  }
}
```

After a Homebrew install or the Windows installer `dowel-craft` is on `PATH`; with a downloaded archive, use the full path to the file.

Upgrading from 0.3 or older: the separate `dowel-craft-mcp` is gone. Re-add the server: `claude mcp remove dowel-craft`, then the command above.

Tools:
- `project_new`, `project_open`, `project_import`, `project_save`;
- `command` — any project command (like `dowel-craft design`);
- `run_script` — a BAZIS-Script script on the project;
- `parts`, `smeta`, `cut`, `export` (maps, Raskroy XML, CSV, drawings, `.b3d`);
- `render_front`, `render_iso` — front view and 3D pictures (PNG);
- `window_connect`, `window_disconnect` — work on the project open in the window: changes show up at once and Ctrl+Z in the window undoes them.

Example prompt: “build a kitchen: a 600 base unit with three drawers, an 800 sink unit with two doors, wall units above them and a countertop; show the view and the cutting”.

## Files

| Extension | What it is |
|---|---|
| `.dcraft` | your project (JSON): materials, edge banding, cabinets, panels, fasteners |
| `.b3d` | a Bazis-Mebelshchik model: open, export |
| `.fr3d` | a Bazis fragment (hardware): library, insert into the project |
| `.js` | a BAZIS-Script script |
| `.xml` | a BAZIS-Raskroy project (export) |

Window settings (language, hotkeys, grid, library folders, recent files) live in `~/.config/dowel-craft/` (Linux, macOS) or `%APPDATA%\dowel-craft\` (Windows).

## Building from source

Requires Rust 1.95 or newer ([rustup.rs](https://rustup.rs)).

```sh
cargo build --release
```

The program appears as `target/release/dowel-craft`.

On Linux the window needs the `libxkbcommon` and `libwayland` headers (Debian/Ubuntu: `sudo apt install libxkbcommon-dev libwayland-dev`).

Checks:

```sh
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Some tests compare results with Bazis sample files kept in local `reference/` and `example/` folders. They are not in the repository; without them those tests are skipped.

## Code layout

- `crates/dowel` — all the logic:
  - `b3d.rs` — reading and writing `.b3d`; `contour.rs` — contours; `panel.rs` — parts and edge banding;
  - `design/` — your project: cabinets, filling openings, commands, undo, analysis;
  - `fasteners.rs` — fasteners and drilling;
  - `nest.rs` — sheet cutting; `report.rs` — maps and tables; `raskroy.rs` — Raskroy XML; `cnc/` — programs for CNC machines, a file per format;
  - `drawing.rs`, `pdf.rs` — drawings and PDF; `export.rs` — `.b3d` export;
  - `job.rs` — “open → cut → documents” for the CLI and the window;
  - `live.rs` — the MCP link to the open window;
  - `i18n.rs` and `lang/` — the interface language: code is English, `lang/ru.tsv` holds the Russian (english<TAB>russian), `lang/bazis.tsv` the Russian names Bazis needs (formula letters, XML values). A test fails if Cyrillic gets into code.
- `crates/script` — the BAZIS-Script runtime (Boa engine).
- `crates/craft-ui` — panel docking and icon buttons, copied from craft-libs.
- `apps/gui` — the `dowel-craft` program: the window (egui 0.38, 3D on wgpu); commands and `mcp` are handed to:
  - `apps/cli` — the command line;
  - `apps/mcp` — the MCP server.
- `apps/console` — `dowel-craft.com` for Windows terminals.
- `docs/` — user guide, the BAZIS-Raskroy XML format (`formats/raskroy-xml.md`), scripts.

## Releasing

GitHub Actions does the builds:
- **CI** (`.github/workflows/ci.yml`) — on every push to `main` and every PR: clippy and tests on Linux, builds on macOS and Windows.
- **Release** (`.github/workflows/release.yml`) — on a `v*` tag: builds for Linux, macOS (Apple Silicon and Intel), Windows, archives in a GitHub Release, and the Homebrew formula and cask in [shoman4eg/homebrew-tap](https://github.com/shoman4eg/homebrew-tap) (needs the `HOMEBREW_TAP_TOKEN` secret).

```sh
git tag v0.4.0
git push origin v0.4.0
```

## License

MIT, see [LICENSE](LICENSE). Third-party code is listed in [NOTICE.md](NOTICE.md).
