//! Cut in panel coordinates, before placement, picking and door motion.
use boolmesh::{Vec3, prelude::*};
use std::{collections::HashMap, sync::Arc};
use dowel::{
    design::Part,
    geom::Frame,
    mesh::{self, Mesh, Vertex},
    panel::{Groove, Hole, Panel, Tri},
};

struct Prism {
    points: Vec<Vec3>,
    indices: Vec<usize>,
}

impl Prism {
    // Convex base, counterclockwise when viewed from the far end.
    fn new(mut points: Vec<Vec3>, delta: Vec3) -> Self {
        let n = points.len();
        for i in 0..n {
            points.push(points[i] + delta);
        }
        let mut indices = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            indices.extend([i, j, j + n, i, j + n, i + n]);
            if i > 0 && j != 0 {
                indices.extend([0, j, i, n, i + n, j + n]);
            }
        }
        Self { points, indices }
    }

    fn cylinder(start: Vec3, axis: Vec3, radius: f64, length: f64, sides: usize) -> Self {
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let ring = (0..sides)
            .map(|i| {
                let (s, c) = (std::f64::consts::TAU * i as f64 / sides as f64).sin_cos();
                start + radius * (c * u + s * v)
            })
            .collect();
        Self::new(ring, axis * length)
    }

    fn hole(h: &Hole) -> Self {
        let d = Vec3::from(h.dir).normalize();
        Self::cylinder(h.pos.into(), d, h.diameter / 2., h.depth, 24)
    }

    fn groove(g: &Groove) -> Self {
        let [a, b] = g.path.map(|[x, y]| Vec3::new(x, y, g.z[0]));
        let across = Vec3::Z.cross(b - a).normalize();
        let [l, r] = g.across.map(|x| across * x);
        Self::new(vec![a + l, b + l, b + r, a + r], Vec3::Z * (g.z[1] - g.z[0]))
    }
}

pub(crate) fn rail(lo: [f64; 3], hi: [f64; 3]) -> Vec<Tri> {
    let size = Vec3::from(hi) - Vec3::from(lo);
    let k = size.max_position();
    let mut start = Vec3::from(lo) + size * 0.5;
    start[k] = lo[k];
    let rod = Prism::cylinder(start, Vec3::AXES[k], size.min_element() * 0.5, size[k], 48);
    rod.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| std::array::from_fn(|i| rod.points[t[i]].as_vec3().to_array()))
        .collect()
}

fn cut(base: &Mesh, panel: &Panel) -> Result<Mesh, String> {
    let pos = base.vertices.iter().flat_map(|v| v.pos.map(f64::from)).collect::<Vec<_>>();
    let idx = base.indices.iter().map(|&i| i as usize).collect::<Vec<_>>();
    let uv = idx
        .iter()
        .map(|&i| {
            let [u, v] = base.vertices[i].uv;
            Vec3::new(u as f64, v as f64, 0.)
        })
        .collect::<Vec<_>>();
    let mut solid = Manifold::new_with_values(&pos, &idx, &uv)?;
    // Disjoint tools form a single manifold. Subtract overlapping cutters separately.
    let mut batches: Vec<Vec<(Vec3, Vec3, Prism)>> = Vec::new();
    for tool in panel.grooves.iter().map(Prism::groove).chain(panel.holes.iter().map(Prism::hole)) {
        let lo = tool.points.iter().copied().reduce(Vec3::min).unwrap();
        let hi = tool.points.iter().copied().reduce(Vec3::max).unwrap();
        let separate = |(a, b, _): &(Vec3, Vec3, Prism)| hi.cmplt(*a).any() || lo.cmpgt(*b).any();
        if let Some(batch) = batches.iter_mut().find(|batch| batch.iter().all(separate)) {
            batch.push((lo, hi, tool));
        } else {
            batches.push(vec![(lo, hi, tool)]);
        }
    }
    let mut m = Mesh::default();
    for batch in batches {
        let mut pos = Vec::new();
        let mut indices = Vec::new();
        let mut uv = Vec::new();
        for (_, _, tool) in batch {
            let offset = pos.len() / 3;
            indices.extend(tool.indices.iter().map(|&i| i + offset));
            pos.extend(tool.points.iter().flat_map(|p| p.to_array()));
            // The third component tags newly exposed surfaces for shading.
            uv.extend(tool.indices.iter().map(|&i| tool.points[i].truncate().extend(1.)));
        }
        // One failed batch must not hide the others.
        match Manifold::new_with_values(&pos, &indices, &uv).and_then(|cutter| compute_boolean(&solid, &cutter, OpType::Subtract)) {
            Ok(s) => solid = s,
            Err(err) => m.errors.push((0, format!("machining: {err}"))),
        }
        if solid.nf == 0 {
            break;
        }
    }
    for (i, h) in solid.hs.iter().enumerate() {
        let normal = solid.fns[i / 3];
        let pos = solid.ps[h.tail].as_vec3().to_array();
        // boolmesh already expands shared properties into one value per half-edge.
        // h.prop identifies shared data, not an index into the expanded array.
        let attr = solid.vals[i];
        m.vertices.push(Vertex {
            pos,
            normal: normal.as_vec3().to_array(),
            uv: attr.truncate().as_vec2().to_array(),
            machined: attr.z > 0.5,
            part: 0,
        });
        m.indices.push(i as u32);
        // Keep rims and corners, suppress triangulation and cylinder facets.
        if i < h.pair && normal.dot(solid.fns[h.pair / 3]) < 0.94 {
            m.lines.push((pos, solid.ps[h.head].as_vec3().to_array(), 0));
        }
    }
    Ok(m)
}

// Exact local inputs to mesh::build and cut. Keep full keys so hash collisions
// cannot alias different parts. Names, materials and placement don't affect geometry.
fn geometry_key(p: &Panel, show: Machining) -> Vec<u64> {
    use dowel::contour::Seg;
    let bits = |x: f64| if x == 0. { 0 } else { x.to_bits() };
    let holes = if show.holes { &p.holes[..] } else { &[] };
    let grooves = if show.grooves { &p.grooves[..] } else { &[] };
    let mut key = vec![bits(p.thickness), u64::from(p.along_y()), p.segs.len() as u64, holes.len() as u64, grooves.len() as u64];
    for &seg in &p.segs {
        match seg {
            Seg::Line { a, b } => {
                key.push(0);
                key.extend([a, b].into_iter().flatten().map(bits));
            }
            Seg::Arc { a, b, c, ccw } => {
                key.push(1 + u64::from(ccw));
                key.extend([a, b, c].into_iter().flatten().map(bits));
            }
            Seg::Circle { c, r } => key.extend([3, bits(c[0]), bits(c[1]), bits(r)]),
        }
    }
    for h in holes {
        key.extend(h.pos.map(bits));
        key.extend(h.dir.map(bits));
        key.extend([bits(h.diameter), bits(h.depth)]);
    }
    for g in grooves {
        key.extend(g.path.into_iter().flatten().map(bits));
        key.extend(g.across.map(bits));
        key.extend(g.z.map(bits));
    }
    key
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Machining {
    pub holes: bool,
    pub grooves: bool,
}

impl Machining {
    pub const ALL: Self = Self { holes: true, grooves: true };
    pub const NONE: Self = Self { holes: false, grooves: false };
}

fn local_mesh(p: &Part, show: Machining) -> Mesh {
    let mut local = p.clone();
    local.panel.frame = Some(Frame::IDENTITY);
    if !show.holes {
        local.panel.holes.clear();
    }
    if !show.grooves {
        local.panel.grooves.clear();
    }
    let mut base = mesh::build(std::slice::from_ref(&local), |_| false);
    if !base.errors.is_empty() || (local.panel.holes.is_empty() && local.panel.grooves.is_empty()) {
        return base;
    }
    // A malformed imported solid must not take down the window or hide the entire panel.
    match std::panic::catch_unwind(|| cut(&base, &local.panel)).unwrap_or_else(|_| Err("invalid solid".into())) {
        Ok(m) => m,
        Err(err) => {
            base.errors.push((0, format!("machining: {err}")));
            base
        }
    }
}

#[derive(Clone)]
struct Placement {
    local: Arc<Mesh>,
    frame: Frame,
    vertices: std::ops::Range<usize>,
    lines: std::ops::Range<usize>,
}

#[derive(Clone, Default)]
pub(crate) struct GeometryCache {
    // Last revision using each shape, including hidden instances.
    local: HashMap<Vec<u64>, (u64, Arc<Mesh>)>,
    placed: Vec<Option<Placement>>,
    world: Arc<Mesh>,
    revision: Option<u64>,
    #[cfg(test)]
    builds: usize,
}

impl GeometryCache {
    // All four views share the same world mesh for picking and GPU upload.
    #[cfg(test)]
    fn update(&mut self, parts: &[Part], revision: u64, skip: impl Fn(&Part) -> bool) -> &Arc<Mesh> {
        self.visible_mesh(parts, revision, skip, |_| Machining::ALL)
    }

    pub(crate) fn visible_mesh(&mut self, parts: &[Part], revision: u64, skip: impl Fn(&Part) -> bool, visibility: impl Fn(usize) -> Machining) -> &Arc<Mesh> {
        if self.revision == Some(revision) {
            return &self.world;
        }
        let mut placed = Vec::with_capacity(parts.len());
        let (mut nv, mut nl, mut ni) = (0, 0, 0);
        let mut changed = self.placed.len() != parts.len();
        for (i, p) in parts.iter().enumerate() {
            let show = visibility(i);
            // Keep the expensive full shape warm while displaying a simplified one.
            if show != Machining::ALL && let Some((seen, _)) = self.local.get_mut(&geometry_key(&p.panel, Machining::ALL)) {
                *seen = revision;
            }
            let key = geometry_key(&p.panel, show);
            let frame = p.panel.frame.filter(|_| !skip(p));
            // Retain already built hidden parts, but never build them just to cache them.
            let entry = self.local.entry(key).and_modify(|(seen, _)| *seen = revision);
            let next = frame.map(|frame| {
                let (_, mesh) = entry.or_insert_with(|| {
                    #[cfg(test)]
                    { self.builds += 1; }
                    (revision, Arc::new(local_mesh(p, show)))
                });
                let local = mesh.clone();
                let vertices = nv..nv + local.vertices.len();
                let lines = nl..nl + local.lines.len();
                nv = vertices.end;
                nl = lines.end;
                ni += local.indices.len();
                Placement { local, frame, vertices, lines }
            });
            changed |= self.world.kinds.get(i) != Some(&p.kind) || !same(self.placed.get(i).and_then(Option::as_ref), next.as_ref());
            placed.push(next);
        }
        self.local.retain(|_, (seen, _)| *seen == revision);
        self.revision = Some(revision);
        if changed {
            let mut out = Mesh {
                vertices: Vec::with_capacity(nv),
                indices: Vec::with_capacity(ni),
                lines: Vec::with_capacity(nl),
                kinds: parts.iter().map(|p| p.kind).collect(),
                ..Mesh::default()
            };
            for (i, slot) in placed.iter().enumerate() {
                let Some(place) = slot else { continue };
                let m = &place.local;
                let offset = place.vertices.start as u32;
                out.indices.extend(m.indices.iter().map(|j| j + offset));
                out.errors.extend(m.errors.iter().map(|(_, err)| (i, err.clone())));
                // Unchanged placements can move within the packed buffers after edits.
                if let Some(old) = self.placed.get(i).and_then(Option::as_ref).filter(|old| same(Some(old), Some(place))) {
                    out.vertices.extend_from_slice(&self.world.vertices[old.vertices.clone()]);
                    out.lines.extend_from_slice(&self.world.lines[old.lines.clone()]);
                    continue;
                }
                let frame = place.frame;
                let world = |v: [f32; 3]| frame.apply(v.map(f64::from)).map(|x| x as f32);
                out.vertices.extend(m.vertices.iter().map(|v| Vertex {
                    pos: world(v.pos),
                    normal: frame.dir(v.normal.map(f64::from)).map(|x| x as f32),
                    part: i as u32,
                    ..*v
                }));
                out.lines.extend(m.lines.iter().map(|&(a, b, _)| (world(a), world(b), i as u32)));
            }
            self.world = Arc::new(out);
            self.placed = placed;
        }
        &self.world
    }
}

fn same(a: Option<&Placement>, b: Option<&Placement>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.frame == b.frame && Arc::ptr_eq(&a.local, &b.local),
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dowel::design::{self, Project, Session};
    use serde_json::json;

    #[test]
    #[ignore = "set DOWEL_BENCH_PROJECT to a .dcraft file and run in release mode"]
    fn profile_machining() {
        let path = std::env::var_os("DOWEL_BENCH_PROJECT").unwrap();
        let project = Project::load(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut parts = design::build(&project).unwrap();
        let holes: usize = parts.iter().map(|p| p.panel.holes.len()).sum();
        let grooves: usize = parts.iter().map(|p| p.panel.grooves.len()).sum();
        eprintln!("{} parts, {holes} holes, {grooves} grooves", parts.len());
        let mut cache = GeometryCache::default();
        let mut rev = 0;
        let mut drilled: Vec<_> = parts.iter().enumerate().filter(|(_, p)| p.panel.frame.is_some() && !p.panel.holes.is_empty()).map(|(i, _)| i).collect();
        drilled.sort_by_key(|&i| parts[i].panel.holes.len());
        let edited = drilled.get(drilled.len() / 2).copied();
        if let Some(i) = edited {
            eprintln!("editing {} ({} holes)", parts[i].panel.name, parts[i].panel.holes.len());
        }
        for scenario in ["cold", "unchanged", "move", "diameter"] {
            if edited.is_none() && matches!(scenario, "move" | "diameter") {
                continue;
            }
            let mut times = Vec::new();
            for run in 0..22 {
                match scenario {
                    "cold" => cache = GeometryCache::default(),
                    "move" => parts[edited.unwrap()].panel.frame.as_mut().unwrap().origin[0] += 1.,
                    "diameter" => parts[edited.unwrap()].panel.holes[0].diameter += 0.001,
                    _ => {}
                }
                rev += 1;
                let before = cache.builds;
                let start = std::time::Instant::now();
                let m = cache.update(&parts, rev, |_| false);
                let elapsed = start.elapsed();
                assert!(m.errors.is_empty(), "{:?}", m.errors);
                if run > 0 {
                    times.push(elapsed);
                } else {
                    assert!(m.indices.as_chunks::<3>().0.iter().all(|t| t.iter().all(|&i| m.vertices[i as usize].machined == m.vertices[t[0] as usize].machined)));
                    eprintln!("{scenario}: {} triangles, {} vertices, {} lines", m.indices.len() / 3, m.vertices.len(), m.lines.len());
                }
                if run == 0 {
                    eprintln!("local builds: {}", cache.builds - before);
                }
            }
            times.sort();
            eprintln!("{scenario}: median {:?}, min {:?}, max {:?}", times[10], times[0], times[20]);
        }
    }

    fn drilled_panel() -> Vec<Part> {
        let mut s = Session::new(Project::new("test"));
        s.execute("material.add", &json!({"name":"board","thickness":16})).unwrap();
        s.execute(
            "panel.add",
            &json!({"material":"board","plane":"front","size":[400,600],"position":[0,0,0]}),
        )
        .unwrap();
        let mut parts = design::build(&s.project).unwrap();
        let p = &mut parts[0].panel;
        p.frame = Some(Frame::IDENTITY);
        p.grooves.push(Groove {
            name: "LED".into(),
            path: [[-10., 50.], [410., 50.]],
            across: [-6., 6.],
            z: [8., 16.],
        });
        p.holes = vec![
            Hole {
                pos: [50., 100., 16.],
                dir: [0., 0., -1.],
                diameter: 8.,
                depth: 16.,
            },
            Hole {
                pos: [70., 100., 16.],
                dir: [0., 0., -1.],
                diameter: 5.,
                depth: 10.,
            },
            Hole {
                pos: [0., 200., 8.],
                dir: [1., 0., 0.],
                diameter: 5.,
                depth: 30.,
            },
        ];
        parts
    }

    #[test]
    fn cache_reuses_shapes_and_repacks_changed_instances() {
        let mut parts = drilled_panel();
        parts.push(parts[0].clone());
        parts[1].panel.frame.as_mut().unwrap().origin[0] = 500.;
        let mut cache = GeometryCache::default();
        let initial = cache.update(&parts, 0, |_| false).clone();
        assert_eq!(cache.builds, 1);
        assert!(initial.vertices.iter().any(|v| v.part == 1 && v.pos[0] >= 500.));
        parts[1].panel.name = "copy".into();
        parts[1].panel.material = "new finish".into();
        assert!(Arc::ptr_eq(&initial, cache.update(&parts, 1, |_| false)));

        parts[0].panel.frame.as_mut().unwrap().origin[1] = 25.;
        let moved = cache.update(&parts, 2, |_| false);
        assert_eq!(moved.vertices[0].pos[1], initial.vertices[0].pos[1] + 25.);
        assert_eq!(cache.builds, 1);
        // Change the packed offsets of the unchanged second panel.
        parts[0].panel.holes.pop();
        cache.update(&parts, 3, |_| false);
        assert_eq!(cache.builds, 2);
        parts[0].panel.grooves[0].z[0] += 1.;
        cache.update(&parts, 4, |_| false);
        assert_eq!(cache.builds, 3);
        assert_eq!(cache.local.len(), 2);
        let fresh = GeometryCache::default().update(&parts, 0, |_| false).clone();
        assert_eq!(cache.world.vertices, fresh.vertices);
        assert_eq!(cache.world.indices, fresh.indices);
        assert_eq!(cache.world.lines, fresh.lines);
        let hidden = cache.update(&parts, 5, |_| true);
        assert!(hidden.vertices.is_empty());
        parts.swap(0, 1);
        cache.update(&parts, 6, |_| false);
        assert_eq!(cache.builds, 3);
        assert!(cache.world.vertices.iter().all(|v| (v.part == 0) == (v.pos[0] >= 500.)));
        cache.update(&[], 7, |_| false);
        assert!(cache.local.is_empty());
    }

    #[test]
    fn rotating_grain_updates_cached_face_uvs() {
        let mut parts = drilled_panel();
        parts[0].panel.texture = dowel::panel::Texture::Vertical;
        let mut cache = GeometryCache::default();
        let along_y = cache.update(&parts, 0, |_| false).clone();
        parts[0].panel.texture = dowel::panel::Texture::Horizontal;
        let along_x = cache.update(&parts, 1, |_| false);
        assert!(along_x.errors.is_empty());
        assert!(!Arc::ptr_eq(&along_y, along_x));
        assert!(along_x.vertices.iter().any(|v| {
            !v.machined && v.normal[2] > 0.9 && v.uv == [v.pos[0], v.pos[1]] && v.pos[0] != v.pos[1]
        }));
    }

    #[test]
    fn visibility_filters_tools_without_mutating_the_panel_or_losing_full_mesh() {
        let parts = drilled_panel();
        let mut cache = GeometryCache::default();
        let full = cache.update(&parts, 0, |_| false).clone();
        for (rev, show) in [Machining::NONE, Machining { holes: true, grooves: false }, Machining { holes: false, grooves: true }].into_iter().enumerate() {
            let m = cache.visible_mesh(&parts, rev as u64 + 1, |_| false, |_| show);
            assert!(m.errors.is_empty());
            let depth = |y| m.indices.as_chunks::<3>().0.iter()
                .filter_map(|t| super::super::hit([50.1, y, 20.], [0., 0., -1.], &t.map(|i| m.vertices[i as usize].pos)))
                .min_by(f32::total_cmp).unwrap_or(f32::INFINITY);
            assert_eq!(depth(100.).is_infinite(), show.holes);
            assert!((depth(50.) - if show.grooves { 12. } else { 4. }).abs() < 0.001);
            if show == Machining::NONE {
                assert_eq!(m.indices.len(), 36);
            }
        }
        let restored = cache.update(&parts, 4, |_| false);
        assert_eq!(restored.vertices, full.vertices);
        assert_eq!(cache.builds, 4);
        assert_eq!(parts[0].panel.holes.len(), 3);
        assert_eq!(parts[0].panel.grooves.len(), 1);
    }

    #[test]
    fn cut_depths_and_through_hole() {
        let parts = drilled_panel();
        let m = GeometryCache::default().update(&parts, 0, |_| false).clone();
        assert!(m.errors.is_empty(), "{:?}", m.errors);
        assert!(m.vertices.iter().any(|v| v.machined));
        for tri in m.indices.as_chunks::<3>().0 {
            let a = &m.vertices[tri[0] as usize];
            for &i in tri {
                let v = &m.vertices[i as usize];
                assert_eq!(v.machined, a.machined, "mixed shading on {tri:?}");
                let [x, y, z] = v.pos;
                if v.normal[2].abs() > 0.999 && (z == 0. || z == 16.) {
                    assert!(!v.machined);
                    assert!((v.uv[0] - x).abs() < 0.001 && (v.uv[1] - y).abs() < 0.001);
                }
            }
        }
        let distance = |o, d| {
            m.indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter_map(|t| super::super::hit(o, d, &t.map(|i| m.vertices[i as usize].pos)))
                .min_by(f32::total_cmp)
                .unwrap_or(f32::INFINITY)
        };
        let down = |x, y| distance([x, y, 20.], [0., 0., -1.]);
        assert!(down(50.1, 100.).is_infinite());
        assert!((down(70.1, 100.) - 14.).abs() < 0.001);
        assert!((down(50., 50.) - 12.).abs() < 0.001);
        assert!((down(50., 57.) - 4.).abs() < 0.001);
        assert!((distance([-1., 200., 8.], [1., 0., 0.]) - 31.).abs() < 0.001);
    }

    #[test]
    fn kitchen_fasteners() {
        let project = Project::load(include_str!("../../../../examples/kitchen/kitchen.dcraft")).unwrap();
        let parts = design::build(&project).unwrap();
        assert!(parts.iter().any(|p| !p.panel.holes.is_empty()));
        let m = GeometryCache::default().update(&parts, 0, |_| false).clone();
        assert!(m.errors.is_empty(), "{:?}", m.errors);
    }

    /// A let-in socket: a drilled panel with a round opening inside its contour is cut too.
    #[test]
    fn a_panel_with_an_opening_is_cut() {
        let mut parts = drilled_panel();
        parts[0].panel.segs.push(dowel::contour::Seg::Circle { c: [200., 400.], r: 60. });
        let m = GeometryCache::default().update(&parts, 0, |_| false).clone();
        assert!(m.errors.is_empty(), "{:?}", m.errors);
        let depth = |x, y| m.indices.as_chunks::<3>().0.iter()
            .filter_map(|t| super::super::hit([x, y, 20.], [0., 0., -1.], &t.map(|i| m.vertices[i as usize].pos)))
            .min_by(f32::total_cmp).unwrap_or(f32::INFINITY);
        assert!(depth(200.1, 400.2).is_infinite(), "the opening");
        assert!(depth(50.1, 100.).is_infinite(), "the hole");
        assert!((depth(300.1, 400.2) - 4.).abs() < 0.001, "the face");
    }

    #[test]
    fn rail_names_and_holders() {
        let mut f: design::Furniture = serde_json::from_value(json!({
            "id":1, "name":format!("{} Ø25", dowel::i18n::bazis("library.rail_words").split_whitespace().next().unwrap().to_uppercase()), "lo":[0,0,0], "hi":[700,25,25]
        }))
        .unwrap();
        assert!(super::super::is_rail(&f));
        f.name = "Bracket".into();
        assert!(!super::super::is_rail(&f));
        f.kind = "wardrobe_rail".into();
        assert!(super::super::is_rail(&f));
    }

    #[test]
    fn rail_follows_local_bounds() {
        let tris = rail([5., -10., 20.], [25., 10., 620.]);
        for &[x, y, z] in tris.iter().flatten() {
            assert!(((x - 15.).hypot(y) - 10.).abs() < 0.001);
            assert!(z == 20. || z == 620.);
        }
        assert!(!tris.is_empty());
    }
}
