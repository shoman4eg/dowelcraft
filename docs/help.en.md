# How to use dowel-craft

dowel-craft designs cabinet furniture: wardrobes, kitchens, chests of drawers, shelving. From the model it computes the parts, the sheet cutting, the specification and the drawings. Bazis-Mebelshchik files (.b3d, .fr3d) can be opened and saved.

## The window

- **Top** — the icon bar (new, open, save, undo, export, analysis) and the menus “File”, “Edit”, “View”, “Insert”, “Modify”, “Tools”, “Help”.
- **Left** — the “Tools” palette (what you can create and how to change it), “Project” (materials and edge banding), “Hardware” (model library by folders).
- **Centre** — “3D”, with the “4 windows” button: front, left, top and 3D at once (each with transparency and other modes; the corner button maximizes a window), “Parts” (table), “Cutting” (sheet maps).
- **Right** — “Model structure” (what the item consists of) and “Properties” of the selection.
- **Bottom** — a hint about what to do next. Hover an icon and the same line tells what it does.

## Your first furniture in 5 steps

1. **Material.** “Project” → the “➕ New material” button: name (for example “Chipboard 16”), thickness, sheet size → “Add material”. Modules cannot be created without a material. Add edge banding there too.
2. **Cabinet.** “Tools” → “Modules” → the floor cabinet icon opens the **“New cabinet”** window: width, height, depth, plinth (none, a board or legs) and its height, the number of doors and shelves (spaced evenly), materials of the body, doors and back, edge banding. The front view of the result is on the right. “Create” puts it to the right of the others, already selected; everything can be changed later on the right in “Properties”.
3. **Shelves and partitions.** The shelf (or partition) icon in “Panels and fronts into an opening” → 3D turns to look from the front, the future shelf and its size follow the mouse → click inside an opening. The shelf goes between the nearest parts. Gaps are set below the palette. Esc exits the tool.
4. **Doors and drawers** — the same: the door or drawers icon → click into an opening. Hinges, runners and their drilling are added automatically.
5. **Result.** “Parts” — the list with sizes and banding; “Cutting” — sheet maps. “File → Export” — cutting maps (HTML, PDF), BAZIS-Cutting project (XML), specification and estimate (CSV), drawings, .b3d model, an OBJ 3D model for visualisation (Blender, 3ds Max, SketchUp Pro; a .mtl material file is written next to it, sizes in mm).
   **Programs for CNC machines.** “File → Export → Programs for CNC machines…”: tick the machines (Homag/Weeke, Biesse, IMA, HolzHer, TpaCAD, DXF), press “Save…” and choose a folder: a new folder with the programs appears in it. The rules are those of BAZIS-CNC. A program is named by the part number and its face: `12_1` is part 12 with its front face up, `12_2` — with the back one; a file is written for a face that has work. Equal parts under one number share it, the quantity is in `parts.csv`. The part lies with its longer side along X; sizes and holes are counted from the blank without edge banding. If parts come to the machine with their banding on, tick “Parts come to the machine already edge-banded”: they are counted from the finished part. Through holes, ends and the contour go with the front face, or with the back one if the front has no work. What is not in the programs (grooves and contours in CIX and FMC, arcs, cutouts, holes at an angle, marks up to 2 mm, cups deeper than the part) is in the last column of `parts.csv`. The middle line of a groove is written, its width comes from the tool and is given there too. **This is experimental:** the programs are checked against sample files, not on a machine. Look at a program on the machine's screen first and start with one test part.
6. **Cost and weight.** Set a material's “price” — **per m² or per sheet**, whichever is handier (the switch beside it; switching converts the number by the sheet area, the estimate counts the same) and “weight” (kg per 1 m² — a sheet's weight divided by its area), an edge banding's price per metre and a fastener's “Price per piece” in the “Fasteners” tool. The total “Cost … weight … kg” shows under the project name; details are in the estimate (CSV): “Price”, “Sum”, “Weight” columns and a “Total” line.

## Mouse and keys

- **3D:** left drag rotates, right drag pans, the wheel zooms (out until the model is a tenth of the window). Click a part to select it; **click the same spot again** to take the part behind it (and so on round) — that is how you get a shelf behind a door or the back panel; Ctrl+click adds to the selection. **Drag a selected part** to move it along X, Y or Z (whichever the mouse follows) in whole mm; the offset is shown in the corner.
- **Front, left, top** (keys 1–3 or “4 windows”): a selected free panel has orange handles — drag them to resize, edges snap to neighbours and guide lines; the front view writes the cabinets' width and height. There is no separate “Front view” any more: all of it is in 3D.
- **Open doors and drawers** (the button above 3D next to “Doors and fronts” or **O**): doors swing on their hinges (~95°), drawers slide out with their boxes. If something hits — e.g. a door against a deeper neighbouring cabinet — both parts turn red. The project is not changed; press again to close. The hinge side comes from hinge models; a double door opens outwards, otherwise the left. While the fronts are open, clicks do not select parts. Fronts facing forward open; hitting is judged by part bounding boxes (with a small margin).
- **Drilling in 3D:** every hole is a red cylinder of its diameter and depth (a confirmat — ⌀8 through the side and ⌀5 into the edge, a hinge cup — ⌀35). Cabinet legs are a ⌀60 plate, a ⌀32 post and a ⌀50 foot on the floor.
- **Ruler** (the button in “Checks and scripts” or **M**): click the first point, then the second — the length and the differences along the axes (ΔX, ΔY, ΔZ) appear, also in the status line. Points snap to part vertices (corners, contour points, cut-outs) closer than 10 pixels; in 3D only vertices can be measured between. Take as many measurements as you like — they all stay on screen while the ruler is on; Esc or M leaves and clears them.
- **Guide lines** (the button in “Checks and scripts” or **G**): helper lines across the whole model. It works in 3D looking from the front, left or top (the view buttons and “4 views”). Hover a part edge — it lights up; **a click catches a line on it**: horizontal from a horizontal edge, vertical from a vertical one. The line then follows the mouse (up-down or left-right), with the offset from the edge “Δ” shown. **Type a number** and it stands that many mm from the edge towards the mouse, `-50` — the other way; Backspace erases. A second click or Enter places it and the tool turns off: G again for the next one. With nothing typed the line snaps to part edges closer than 10 pixels. A panel pulled out into a window comes back with **“View → Put the panels back”**, which lays everything out as at start. All lines are in the **“Guide lines”** panel (on the right under “Model structure”, or “View → Guide lines…”): a new line by number along X, Y or Z; each line has an **eye** (hide: not drawn and nothing snaps to it, but it stays in the project), its position as a number and × (remove); “Hide all”, “Show all”, “Remove all guide lines” (with a confirmation). Right click on a part → “Guide line at the edge” places one at the left, right, bottom, top, back or front edge of the selection. While the tool is on, a placed line can be dragged with the mouse; a **right click** or Esc cancels; dropped onto another line, it merges with it. Size handles (3D from the front, left or top and “4 views”) snap to guide lines. Lines are dashed across the whole window where they are seen edge-on: 3D looking from the front, left or top; a turned 3D view hides them. Guide lines are saved in the project, hidden ones too.
- **Frame:** Shift+drag on empty space (3D and “4 windows”) selects the parts entirely inside the frame; Ctrl+Shift adds to the selection.
- **Right click** on a part — menu: delete, group into block, explode, “Select the same material”, clear selection.
- **Replace a material or edge banding:** “Project” → the “…” button in the corner of a material (edge banding) → “Replace with” (“Delete” is there too). With a selection — only in the selected objects, otherwise in the whole project: cabinets, doors, back panels, countertops, free panels. Doors and drawers placed into an opening are separate objects: select them too. If the new material has another thickness, cabinets recalculate themselves while free panels change thickness in place — run “Model analysis”.
- **1, 2, 3, 4** set the 3D camera: front, left, top, axonometric; **5** zooms to fit. **Ctrl+1…4** switch the tab: 3D, front, parts, cutting. **Alt+1…5** switch the 3D display: solid, hidden thin, wireframe, transparent, textured. All hotkeys are changed in “Edit → Settings…”: click a combination and press a new one. **Del** deletes the selection. **Esc** exits a tool or clears the selection. **Ctrl+Z / Ctrl+Y** undo / redo. **Ctrl+S** saves. **Enter** applies move, rotate, etc.
- Number fields accept expressions: `600-4`, `(800-36)/2`. Cabinet fields also accept its sizes by letter: **W** width, **H** height, **D** depth, **P** plinth, **T** material thickness; e.g. a middle partition is `(W-T)/2` (Russian letters Ш, В, Г, Ц, Т are aliases). A free panel has **L** (length), **W**, **T**. The formula becomes a number at once. Drag a field left or right to change it.

## Grooves

- **Back panel in grooves.** Cabinet properties → “Back panel in grooves” (shown when the cabinet has a back panel). The sides, bottom and top get a groove 1 mm wider than the back panel, 8 mm deep, 16 mm from the back edge; the back panel goes 7 mm into each. Shelves and partitions stop in front of it. The offset, depth and groove width are adjustable (an empty width means “back panel + 1 mm”; in a wider groove the back panel sits in the middle).
- **Plinth on legs.** Cabinet properties → “Plinth on legs” (shown when the plinth is above 0). Instead of the plinth board, adjustable legs as tall as the plinth stand under the bottom, 50 mm in from the edges: 4, or 6 on a cabinet wider than 1000 mm. The side panels stand on the legs. The legs show in 3D and go to the estimate; clicking a leg picks its cabinet. A clip-on plinth strip is not built yet; corner units have no legs.
- **A groove on a free panel.** Panel properties → “Contour” → “Groove”: set the width, depth, offset from the edge and the face, then click a straight edge — the groove runs along it, the whole length. Below is the list of grooves with a “delete” button.
- Grooves show on drawings and in “Panels for production” and are kept in `.b3d`. BAZIS-Raskroy XML does not get them yet.

## Projects, textures, grid

- **Several projects.** Each project is a tab under the menu. “+” or “New” opens a new tab, so does opening a file. “*” after the name means unsaved changes; closing the tab or the whole window asks about each unsaved project: save, don't save, or cancel (the window stays open).
- **Autosave.** Unsaved projects are periodically copied to a separate application settings folder; project files themselves are not changed. The interval and the on/off switch are in “Edit → Settings…”. After an unexpected exit, the next launch shows “Recover unsaved projects”: a copy can be recovered as a separate unsaved project, saved to a chosen file, or deleted.
- **Local backups.** Before replacing materials, exploding cabinets and other bulk operations, a copy of the previous state is created automatically. Open recent copies with “File → Local backups…”, restore one as a separate project, or save it to a file.
- **Hinges and handles by themselves.** Select an overlay door and the side (top, bottom) panel at its edge with Ctrl and press “Place” on a hinge in “Hardware”: the program finds the cup and the mounting plate in the model, puts the right number of hinges and drills both parts. With one front selected “Place” puts a handle: orientation, edge, offsets, “Auto” — opposite the hinges. If a hole would land wrong (an inset door, a cup through the door, too little room) it refuses and says why. Settings can be saved as a named scheme; to pass schemes on use “Edit → Settings → Placement schemes”. Placed hardware does not follow the door: place it again after changing the cabinet.
- **Material texture.** “Project” → “Choose…” at a material (or in the new material form): an image library by folders with previews and search. Add your folders with “+ Add folder…”. “by article” finds the Baltlaminat image by the material article. See it in the 3D “Textured” mode.
- **The grid** in 3D is infinite and its spacing grows when you zoom out. Toggle it with F7 or the grid icon at the bottom right; spacing and major lines — the gear or “Edit → Settings…”, which also has the program language (English by default) and the **interface scale** (75–200%: the whole window larger or smaller). New parts and cabinets get names in the chosen language.
- **Drawer front height “auto”:** the “auto” checkbox in a cabinet's drawer list, or `0` / `auto` in the “Drawers into an opening” heights (e.g. `140 auto auto`). Auto fronts share the free height (of the opening, or of a cabinet front without doors) equally in whole mm; the rounding remainder goes to the top one.
- **The 3D grid** lies on the floor and moves to a wall only when you look almost level with the floor (the Front and Left views); zooming out goes 10 → 20 → 50 → 100 mm.

## Model structure

- The item tree: cabinets (inside — “Carcass”, “Back panels”, “Doors”, “Drawers”), groups (blocks) and free panels. Click a part to select it, a group name to select the whole group.
- **The eye** on a row hides or shows a part or a whole group in 3D (hidden parts stay in the parts table and cutting). “Show hidden” brings everything back.
- **Moving between groups:** drag the row of a part, group or hardware onto another group's name and it moves there (it stays where it is in space). While dragging, a place at the bottom of the list takes it out to the top level. Cabinet parts don't move — explode the cabinet first. Ctrl+Z undoes it.
- **Group** puts the selection into a group that moves and copies as one. Right-click a group to rename or ungroup it.

## Cabinets and free panels

Cabinets, corner units and countertops are **templates**: change the width and all parts are recalculated. To edit one part of a template (cut-out, fillet, own size), select it and press “Explode” — the template becomes a set of free panels.

A free panel **is drawn by two corners**: the “Free panel” icon → 3D looks from the front, left or top → click the first corner, then the opposite one (part corners attract the mouse, otherwise whole millimetres). From the front it is a front panel, from the top a horizontal one, from the left a vertical one; its thickness is that of the material chosen below the palette. Right click or Esc cancels. A panel can be moved, rotated, copied as an array, mirrored. Its contour is edited in “Properties”: corner fillets and chamfers, cut-outs.

## Hardware and fasteners

- **Fasteners** (confirmats, cam locks, dowels, shelf supports, “Minifix + dowel” — a cam lock with a dowel next to it): the “Fasteners” icon → choose the type below the palette → select a cabinet (or several free panels with Ctrl) → “Apply to selection”. Holes with coordinates appear on both parts of every joint. For cam locks choose the cup side there: “inside” the carcass (top of the bottom, underside of the top) or “outside”; applying again changes fasteners already placed. Shelf supports always go under the shelf.
- **The 32 mm system** (on by default): spacing between fastener points is a multiple of 32 mm and the points are centred on the joint, as drilling heads need. Turn it off with “32 mm system” for the chosen fastener type.
- **Spare shelf-support holes:** a shelf support gets 2 holes below and 2 above the shelf, 32 mm apart, so the shelf can be moved. Set the number in “Spare holes” (shown when a shelf support is chosen). Holes that would leave the upright are skipped.
- **Your own fastener schemes:** the “Scheme editor…” button in the “Fasteners” tool. The catalogue with a search is on the left; on the right are the name, article, end offset, spacing, number of points and the holes: panel (A — face, B — edge), diameter, depth, direction and position. The joint section shows the holes for 16 mm panels, the selected one in white. A composite fastener is made of purchased parts and priced by them. “Save scheme” changes this project only; renaming your own scheme moves the fasteners in the model to the new name; a built-in one can only be copied under another name. A scheme in use cannot be deleted; a built-in one goes back to its defaults. Ctrl+Z undoes it.
- **Hardware models** (.fr3d — baskets, hinges, locks, sockets): the “Hardware” palette, folders as on disk. “Place” puts the model to the right of the modules; then move it in “Properties”. Its holes land in the panels it touches.
- **Project dependencies.** “File → Project dependencies…” lists external `.fr3d` models used by the project, where they are found, and missing files. “Collect used models into project” copies found models to the `hardware` folder beside `.dcraft` so the project folder can be moved to another computer. A missing model can be replaced with “Replace model…” if the new one has the same holes.
- Baltlaminat libraries and your own models are just folders with .fr3d files. Add folders with “+ Add folder…” in the “Hardware” palette; they are remembered.

## Checks

“Tools → Model analysis” (the magnifier icon) finds intersecting parts, fasteners off panels, hardware without a panel and parts larger than the sheet. Click a problem to select its parts.

## Bazis files

- **Open .b3d** — the model opens read-only (parts, cutting, export). To change it press the lock icon “Make editable”.
- **Export .b3d** — a model for Bazis-Mebelshchik.
- **Bazis scripts** (.js) — “Tools → Run a Bazis script”. Scripts that build and change the model work; script windows are shown.

## Edits by an AI assistant (MCP)

While the window is open, an AI assistant can connect to it (the `window_connect` tool of the dowel-craft MCP server) and edit the project in the active tab: changes appear at once, Ctrl+Z undoes them, “*” reminds you to save. No need to save and reopen the file. Works on Linux and macOS.

## If something does not work

- The reason of an error is shown in red at the bottom of the window.
- The program prints every action to the terminal it was started from (`[команда] …`, `[ошибка] …`) — these lines help to find the problem.
- A faded icon means a condition is missing: no material, nothing selected, etc. Hover it — the hint will say.
