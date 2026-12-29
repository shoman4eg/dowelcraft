//! dowel-craft MCP server: JSON-RPC 2.0 over stdio, one message per line.
//! An AI agent designs furniture with the same commands as the window and the CLI (`Session::execute`).

use std::io::{BufRead, Write};
use std::path::PathBuf;

use dowel::design::{self, Kind, Project, Session};
use dowel::job::{self, Job};
use dowel::nest::Params;
use dowel::i18n::t;
use dowel::panel;
use serde_json::{Value, json};

const PROTOCOL: &str = "2025-06-18";

/// Serve MCP over stdin/stdout until the client goes away.
pub fn serve() {
    let mut server = Server::default();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => server.handle(&msg),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})),
        };
        if let Some(r) = reply {
            // Write error — the client is gone, exit.
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}

struct Server {
    session: Option<Session>,
    /// An open Bazis model (read-only) or a set of parts built from a project.
    job: Job,
    path: Option<PathBuf>,
    /// Connected to an open window: commands go to its tab, reads come from its copy.
    live: Option<dowel::live::Client>,
}

impl Default for Server {
    fn default() -> Self {
        let p = Project::new(&dowel::i18n::t("New project"));
        Server {
            job: Job::from_project(p.clone()),
            session: Some(Session::new(p)),
            path: None,
            live: None,
        }
    }
}

/// Tool response: MCP content and an error flag.
type ToolResult = Result<Vec<Value>, String>;

fn text(s: impl Into<String>) -> Vec<Value> {
    vec![json!({"type": "text", "text": s.into()})]
}

fn tools() -> Value {
    let commands: String = design::COMMANDS.iter().map(|(n, h)| format!("\n- {n}: {h}")).collect();
    json!([
        {"name": "window_connect", "description": "Connect to the open dowel-craft window: from then on command, run_script and project_save change the project in the window's active tab (the user sees it at once, Ctrl+Z in the window undoes it), and parts, cut, render_*, export read it. project_new/open/import are unavailable until window_disconnect.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "window_disconnect", "description": "Disconnect from the window and work with your own copy of the project again.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "project_new", "description": "Create an empty furniture project.",
         "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}},
        {"name": "project_open", "description": "Open your .dcraft project (editable) or a Bazis model .b3d/.fr3d (read-only).",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
        {"name": "project_import", "description": "Open a Bazis .b3d model as your own project: its boards become free parts you can edit (panel.set, panel.remove) and add cabinets to.",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
        {"name": "project_save", "description": "Save the project to .dcraft. Without path — to the file it was opened from.",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}}},
        {"name": "command", "description": format!(
            "Run a command on the project. Sizes in mm. Cabinet axes: X right, Y up, Z towards the front. \
             A change after which the product cannot be built is refused with an explanation. Commands:{commands}"),
         "inputSchema": {"type": "object", "properties": {
             "command": {"type": "string"}, "params": {"type": "object"}}, "required": ["command"]}},
        {"name": "parts", "description": "The parts list: No., name, material, cut length×width×thickness, edge banding.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "smeta", "description": "Material usage: boards (m²), edge banding (m) and hardware from Bazis models (pcs), like the Bazis estimate.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "cut", "description": "Nest the parts on sheets. Totals per material: sheets, % used, parts that did not fit.",
         "inputSchema": {"type": "object", "properties": {
             "sheet": {"type": "array", "items": {"type": "number"}, "description": "default sheet [length, width]"},
             "kerf": {"type": "number"}, "trim": {"type": "number"}}}},
        {"name": "export", "description": "Save a document: cards_html (cutting maps and “Panels for production”), raskroy_xml (a BAZIS-Raskroy project), spec_csv, smeta_csv, b3d (a Bazis-Mebelshchik model from your project), drawings_html (assembly and part drawings with holes), obj (a 3D model for visualisation, with a .mtl next to it), cnc (programs for CNC machines; path is a new or empty folder, formats — which machines, all by default, banded — parts come to the machine already edge-banded, false by default).",
         "inputSchema": {"type": "object", "properties": {
             "kind": {"type": "string", "enum": ["cards_html", "raskroy_xml", "spec_csv", "smeta_csv", "b3d", "drawings_html", "obj", "cnc"]},
             "path": {"type": "string"},
             "formats": {"type": "array", "items": {"type": "string", "enum": dowel::cnc::FORMATS.map(|f| f.ext)}},
             "banded": {"type": "boolean"}}, "required": ["kind", "path"]}},
        {"name": "render_iso", "description": "A 3D picture (PNG, axonometric from front-right-top) of the project or a Bazis model.",
         "inputSchema": {"type": "object", "properties": {
             "width": {"type": "integer", "description": "picture width, pixels (900 by default)"},
             "doors": {"type": "boolean", "description": "draw doors and fronts (yes by default)"}}}},
        {"name": "run_script", "description": "Run a Bazis script (BAZIS-Script, JavaScript) on the open project: Model, AddFrontPanel/AddHorizPanel/AddVertPanel, objects3d, panelOperations, fs (only in the script's folder). Changes are checked and applied as one undo step; on an error the model is unchanged.",
         "inputSchema": {"type": "object", "properties": {
             "source": {"type": "string", "description": "the script text"},
             "path": {"type": "string", "description": "or a path to a .js file; its folder is the sandbox for the script's files"}}}},
        {"name": "render_front", "description": "A front view picture (PNG) of the project or a Bazis model: carcass beige, doors light blue and translucent, back panel grey.",
         "inputSchema": {"type": "object", "properties": {
             "width": {"type": "integer", "description": "picture width, pixels (800 by default)"},
             "doors": {"type": "boolean", "description": "draw doors (yes by default)"}}}},
    ])
}

impl Server {
    fn handle(&mut self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        // Notifications (no id) need no response.
        let id = id?;
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "dowel-craft", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Cabinet furniture design and sheet cutting. First add a material (material.add) and an edge banding (edge.add), \
                                 then a cabinet (cabinet.add), shelves and partitions. Check the result with render_front, parts, cut."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                Ok(match self.call(name, &args) {
                    Ok(content) => json!({"content": content}),
                    // Messages from the project come in English; translated here if Russian is on.
                    Err(e) => json!({"content": text(t(&e)), "isError": true}),
                })
            }
            _ => Err(json!({"code": -32601, "message": format!("unknown method {method}")})),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        })
    }

    fn refresh(&mut self) {
        if let Some(s) = &self.session {
            self.job = Job::from_project(s.project.clone());
        }
    }

    /// Working with a window: commands and saving go there, reads come from its copy of the project.
    fn call_live(&mut self, name: &str, a: &Value) -> Option<ToolResult> {
        let live = self.live.as_mut()?;
        let r = match name {
            "project_new" | "project_open" | "project_import" => Err(t("connected to the window: window_disconnect first (or open the file in the window)")),
            "command" => match a.get("command").and_then(Value::as_str) {
                Some(cmd) => live.call(cmd, a.get("params").unwrap_or(&json!({}))).map(|out| text(if out.is_null() { "ok".into() } else { serde_json::to_string_pretty(&out).unwrap_or_default() })),
                None => Err(t("the “command” parameter is required")),
            },
            "project_save" => live.call("save", &json!({ "path": a.get("path") })).map(|p| text(t(format!("Saved: {}", p.as_str().unwrap_or_default())))),
            "window_connect" | "window_disconnect" => return None,
            _ => {
                // Reads and scripts run on a fresh copy of the window's project.
                match live.call("project.get", &json!({})).and_then(|v| Project::load(&v.to_string()).map(|p| (v, p))) {
                    Err(e) => Err(e),
                    Ok((base, p)) => {
                        self.session = Some(Session::new(p));
                        self.refresh();
                        let r = self.call_local(name, a);
                        // The script result goes to the window if it still has the same project we started from (`base`).
                        match (name, &r, &self.session, &mut self.live) {
                            ("run_script", Ok(_), Some(s), Some(live)) => live.call("project.replace", &json!({ "project": s.project.save(), "base": base })).and(r),
                            _ => r,
                        }
                    }
                }
            }
        };
        // The window was closed — keep working with our own copy.
        if let Err(e) = &r
            && e.starts_with("window link")
        {
            self.live = None;
            return Some(Err(format!("{}. {}", t(e), t("Disconnected from the window, working on our own copy of the project from now on."))));
        }
        Some(r)
    }

    fn call(&mut self, name: &str, a: &Value) -> ToolResult {
        if let Some(r) = self.call_live(name, a) {
            return r;
        }
        self.call_local(name, a)
    }

    fn call_local(&mut self, name: &str, a: &Value) -> ToolResult {
        let str_arg = |k: &str| a.get(k).and_then(Value::as_str).ok_or_else(|| t(format!("the “{k}” parameter is required")));
        match name {
            "window_connect" => {
                let mut c = dowel::live::Client::connect(&dowel::live::socket_path())?;
                let info = c.call("window.info", &json!({}))?;
                self.live = Some(c);
                Ok(text(format!(
                    "Connected to the window: tab “{}”{}{}. Commands go to it.",
                    info["name"].as_str().unwrap_or_default(),
                    info["path"].as_str().map(|p| format!(", file {p}")).unwrap_or_default(),
                    if info["editable"].as_bool() == Some(false) { " (a read-only Bazis model — it cannot be changed)" } else { "" }
                )))
            }
            "window_disconnect" => {
                self.live = None;
                Ok(text(t("Disconnected from the window.")))
            }
            "project_new" => {
                let p = Project::new(str_arg("name")?);
                self.session = Some(Session::new(p));
                self.path = None;
                self.refresh();
                Ok(text(t("An empty project is created. Add a material, an edge banding and a cabinet with commands.")))
            }
            "project_open" => {
                let path = PathBuf::from(str_arg("path")?);
                let job = Job::open(&path)?;
                self.session = job.project.clone().map(Session::new);
                let msg = format!(
                    "Opened {}: parts {}{}",
                    path.display(),
                    job.panels.len(),
                    if self.session.is_some() { "" } else { " (a Bazis model, read-only)" }
                ) + &job.warning().map(|w| format!("\n{w}")).unwrap_or_default();
                self.job = job;
                self.path = Some(path);
                Ok(text(msg))
            }
            "project_import" => {
                let path = PathBuf::from(str_arg("path")?);
                let job = Job::open(&path)?;
                let p = job.import();
                let msg = t(format!("Imported parts: {}, materials: {}. Save it with project_save and a .dcraft path.", p.panels().len(), p.materials.len())) + &job.warning().map(|w| format!("\n{w}")).unwrap_or_default();
                self.session = Some(Session::new(p));
                self.path = None;
                self.refresh();
                Ok(text(msg))
            }
            "project_save" => {
                let s = self.session.as_ref().ok_or_else(|| t("a Bazis model is open — nothing to save"))?;
                let path = match a.get("path").and_then(Value::as_str) {
                    Some(p) => PathBuf::from(p),
                    None => self.path.clone().filter(|p| dowel::design::is_project_file(p)).ok_or_else(|| t("give a path"))?,
                };
                dowel::write(&path, s.project.save_for(&path)).map_err(|e| format!("{}: {e}", path.display()))?;
                self.path = Some(path.clone());
                Ok(text(t(format!("Saved: {}", path.display()))))
            }
            "command" => {
                let s = self.session.as_mut().ok_or_else(|| t("a Bazis model is open — it is read-only; create a project with project_new"))?;
                let out = s.execute(str_arg("command")?, a.get("params").unwrap_or(&json!({})))?;
                self.refresh();
                Ok(text(if out.is_null() { "ok".into() } else { serde_json::to_string_pretty(&out).unwrap_or_default() }))
            }
            "parts" => {
                let mut t = String::from("No. | name | material | length × width × thickness | edge banding L1/L2/W1/W2\n");
                for (i, p) in self.job.panels.iter().enumerate() {
                    let (l, w) = p.cut_size();
                    let e = job::label(&self.job, i).edges.map(|b| if b { "+" } else { "-" }).join("");
                    t += &format!("{} | {} | {} | {:.1} × {:.1} × {} | {}\n", self.job.number(i), p.name, panel::material_name(&p.material), l, w, p.thickness, e);
                }
                Ok(text(t))
            }
            "smeta" => {
                let rows = self.job.estimate(1.2);
                let mut out: String = rows
                    .iter()
                    .map(|r| {
                        let price = if r.price > 0.0 { format!(" × {} = {}", r.price, dowel::report::money_shown(r.qty * r.price)) } else { String::new() };
                        format!("{} — {} {}{price}\n", panel::material_name(&r.material), r.qty, r.unit)
                    })
                    .collect();
                let (cost, weight) = dowel::report::totals(&rows);
                out += &t(format!("Total: {}, weight {} kg", dowel::report::money_shown(cost), dowel::report::money_shown(weight)));
                Ok(text(out))
            }
            "cut" => {
                let p = self.params(a);
                let cuts = job::cut(&self.job, |m| self.job.params(m, p));
                let mut t = String::new();
                for c in &cuts {
                    let usage: Vec<String> = c.layout.sheets.iter().map(|s| format!("{:.0}%", s.usage(&c.params) * 100.0)).collect();
                    t += &format!("{} (sheet {}×{}): sheets {}, usage {}\n", panel::material_name(&c.material), c.params.sheet.0, c.params.sheet.1, c.layout.sheets.len(), usage.join(", "));
                    for &id in &c.layout.too_big {
                        t += &format!("  does not fit: No. {} “{}”\n", self.job.number(id), self.job.panels[id].name);
                    }
                }
                Ok(text(if t.is_empty() { "No parts.".into() } else { t }))
            }
            "export" => {
                let path = PathBuf::from(str_arg("path")?);
                let job = &self.job;
                let p = self.params(a);
                let bytes = match str_arg("kind")? {
                    "cards_html" => {
                        let cuts = job::cut(job, |m| job.params(m, p));
                        job::document(job, &cuts).into_bytes()
                    }
                    "raskroy_xml" => dowel::raskroy::project_xml(&job.name, &job.panels, |m| job.sheet(m, p.sheet)),
                    "spec_csv" => dowel::report::spec_csv(&panel::spec(&job.panels)).into_bytes(),
                    "smeta_csv" => dowel::report::materials_csv(&job.estimate(1.2)).into_bytes(),
                    "drawings_html" => dowel::report::document_html(&job.name, &dowel::drawing::drawings(&job::parts(job)?, &job.name), "").into_bytes(),
                    "b3d" => dowel::export::b3d(job.project.as_ref().ok_or_else(|| t("b3d is written from your own project: open or import one"))?)?,
                    // A folder: a program per part side for each machine format.
                    "cnc" => {
                        let names: Vec<&str> = a.get("formats").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                        let formats = dowel::cnc::formats(&names).map_err(t)?;
                        let saved = dowel::cnc::save(job, &formats, a.get("banded").and_then(Value::as_bool).unwrap_or(false), &path)?;
                        let mut out = t(format!("parts {}, programs {} → {}", saved.parts, saved.programs, path.display()));
                        if !saved.notes.is_empty() {
                            out += &format!("\n{}\n{}", t("not in the programs:"), saved.notes.join("\n"));
                        }
                        return Ok(text(out));
                    }
                    "obj" => {
                        dowel::obj::save(&path, &job::parts(job)?, job.project.as_ref(), &job.name)?;
                        return Ok(text(t(format!("Saved: {}", path.display()))));
                    }
                    k => return Err(t(format!("unknown document kind “{k}”"))),
                };
                dowel::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                Ok(text(t(format!("Saved: {}", path.display()))))
            }
            "run_script" => {
                let s = self.session.as_mut().ok_or_else(|| t("a Bazis model is open — project_import first"))?;
                let (source, dir) = match (a.get("source").and_then(Value::as_str), a.get("path").and_then(Value::as_str)) {
                    (Some(src), _) => (src.to_string(), std::env::temp_dir().join("dowel-craft-mcp-script")),
                    (None, Some(p)) => {
                        let p = PathBuf::from(p);
                        (script::read_script(&p)?, p.parent().map(PathBuf::from).unwrap_or_default())
                    }
                    _ => return Err(t("source or path is required")),
                };
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let r = script::run(s, &source, script::Options { sandbox: dir.clone(), script_dir: dir, ..Default::default() });
                self.refresh();
                let mut t = r.log.join("\n");
                t += &format!("\nchanges: {}, dialogs: {}", r.changes, r.forms.len());
                match r.error {
                    Some(e) => Err(format!("{t}\n{}", dowel::i18n::t(format!("Error: {e} (the model is unchanged)")))),
                    None => Ok(text(t)),
                }
            }
            "render_front" => {
                let parts = job::parts(&self.job)?;
                let width = a.get("width").and_then(Value::as_u64).unwrap_or(800).clamp(100, 4000) as u32;
                let doors = a.get("doors").and_then(Value::as_bool).unwrap_or(true);
                let png = render_front(&parts, width, doors)?;
                Ok(vec![json!({"type": "image", "data": base64(&png), "mimeType": "image/png"})])
            }
            "render_iso" => {
                let parts = job::parts(&self.job)?;
                let width = a.get("width").and_then(Value::as_u64).unwrap_or(900).clamp(100, 4000) as u32;
                let doors = a.get("doors").and_then(Value::as_bool).unwrap_or(true);
                let png = render_iso(&parts, width, doors)?;
                Ok(vec![json!({"type": "image", "data": base64(&png), "mimeType": "image/png"})])
            }
            _ => Err(t(format!("unknown tool “{name}”"))),
        }
    }

    fn params(&self, a: &Value) -> Params {
        let sheet = a.get("sheet").and_then(Value::as_array).and_then(|v| Some((v.first()?.as_f64()?, v.get(1)?.as_f64()?)));
        Params {
            sheet: sheet.unwrap_or((2800.0, 2070.0)),
            kerf: a.get("kerf").and_then(Value::as_f64).unwrap_or(4.0),
            trim: a.get("trim").and_then(Value::as_f64).unwrap_or(10.0),
        }
    }
}

fn render_front(parts: &[design::Part], width: u32, doors: bool) -> Result<Vec<u8>, String> {
    use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let rects = design::front_view(parts, doors);
    let (lo, hi) = design::bounds(&rects).ok_or_else(|| t("the project has no parts"))?;
    let pad = 20.0;
    let k = (width as f64 - 2.0 * pad) / (hi[0] - lo[0]);
    let height = ((hi[1] - lo[1]) * k + 2.0 * pad).ceil().clamp(50.0, 8000.0) as u32;
    let mut pm = Pixmap::new(width, height).ok_or_else(|| t("cannot create the picture"))?;
    pm.fill(Color::from_rgba8(250, 250, 250, 255));
    let stroke = Stroke { width: 1.0, ..Default::default() };
    let mut edge = Paint::default();
    edge.set_color_rgba8(60, 60, 60, 255);
    for r in &rects {
        let x = (pad + (r.x - lo[0]) * k) as f32;
        let y = (height as f64 - pad - (r.y + r.h - lo[1]) * k) as f32;
        let (w, h) = ((r.w * k) as f32, (r.h * k) as f32);
        let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w.max(1.0), h.max(1.0)) else { continue };
        let path = PathBuilder::from_rect(rect);
        let mut fill = Paint::default();
        match r.kind {
            Kind::Door | Kind::Drawer => fill.set_color_rgba8(170, 200, 230, 150),
            Kind::Back => fill.set_color_rgba8(225, 225, 225, 255),
            Kind::Body => fill.set_color_rgba8(236, 220, 190, 255),
        }
        pm.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);
        pm.stroke_path(&path, &edge, &stroke, Transform::identity(), None);
    }
    pm.encode_png().map_err(|e| e.to_string())
}

fn render_iso(parts: &[design::Part], width: u32, doors: bool) -> Result<Vec<u8>, String> {
    use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let faces = design::iso_view(parts, doors);
    if faces.is_empty() {
        return Err(t("no parts"));
    }
    let (lo, hi) = faces.iter().flat_map(|f| f.pts).fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
    });
    let pad = 20.0;
    let k = (width as f64 - 2.0 * pad) / (hi[0] - lo[0]);
    let height = ((hi[1] - lo[1]) * k + 2.0 * pad).ceil().clamp(50.0, 8000.0) as u32;
    let mut pm = Pixmap::new(width, height).ok_or_else(|| t("cannot create the picture"))?;
    pm.fill(Color::from_rgba8(250, 250, 250, 255));
    let mut edge = Paint::default();
    edge.set_color_rgba8(70, 70, 70, 255);
    let stroke = Stroke { width: 0.8, ..Default::default() };
    for f in &faces {
        let mut pb = PathBuilder::new();
        for (i, p) in f.pts.iter().enumerate() {
            let (x, y) = ((pad + (p[0] - lo[0]) * k) as f32, (height as f64 - pad - (p[1] - lo[1]) * k) as f32);
            if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
        }
        pb.close();
        let Some(path) = pb.finish() else { continue };
        let (r, g, b, a) = match f.kind {
            Kind::Door | Kind::Drawer => (170.0, 200.0, 230.0, 230),
            Kind::Back => (215.0, 215.0, 215.0, 255),
            Kind::Body => (236.0, 220.0, 190.0, 255),
        };
        let c = |v: f64| (v * f.light).min(255.0) as u8;
        let mut fill = Paint::default();
        fill.set_color_rgba8(c(r), c(g), c(b), a);
        pm.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);
        pm.stroke_path(&path, &edge, &stroke, Transform::identity(), None);
    }
    pm.encode_png().map_err(|e| e.to_string())
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Window connection: commands go to the window, reads come from its project, project_new is forbidden.
    /// The window is mimicked by a thread that responds like `apps/gui/src/live.rs`.
    #[test]
    fn window_mode_forwards_commands() {
        use interprocess::local_socket::{ListenerOptions, prelude::*};
        use std::io::{BufRead, BufReader};
        let dir = std::env::temp_dir().join(format!("dowel-craft-mcp-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join(format!("w-{}.sock", std::process::id()));
        let listener = ListenerOptions::new().name(dowel::live::name(&sock).unwrap()).create_sync().unwrap();
        let window = std::thread::spawn(move || {
            let mut s = Session::new(Project::new("Window"));
            let conn = listener.accept().unwrap();
            let mut out = &conn;
            let mut seen = Vec::new();
            for line in BufReader::new(&conn).lines() {
                let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
                let cmd = v["command"].as_str().unwrap().to_string();
                let r = match cmd.as_str() {
                    "window.info" => Ok(json!({"name": "Window", "path": null, "editable": true})),
                    _ => s.execute(&cmd, &v["params"]),
                };
                seen.push(cmd);
                let msg = match r { Ok(v) => json!({"ok": v}), Err(e) => json!({"error": e}) };
                writeln!(out, "{msg}").unwrap();
            }
            (seen, s.project.materials.len())
        });
        let mut server = Server { live: Some(dowel::live::Client::connect(&sock).unwrap()), ..Default::default() };
        server.call("command", &json!({"command": "material.add", "params": {"name": "Chipboard 16", "thickness": 16}})).unwrap();
        assert!(server.call("project_new", &json!({"name": "x"})).is_err());
        // Reads come from the window's project: the material is there, no parts.
        let parts = server.call("parts", &json!({})).unwrap();
        assert!(parts[0]["text"].as_str().unwrap().starts_with("No."));
        assert_eq!(server.session.as_ref().unwrap().project.materials.len(), 1);
        server.call("window_disconnect", &json!({})).unwrap();
        let (seen, materials) = window.join().unwrap();
        assert_eq!(seen, ["material.add", "project.get"]);
        assert_eq!(materials, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
