pub(crate) mod relief;
use crate::*;
use glam::{DVec2, Mat3, Mat4, Vec2, Vec3, Vec4};
use std::collections::{BTreeMap, HashMap};

// Cage positions and adjusted direct normals are mutually exclusive.
#[derive(Clone, Copy, Default)]
pub enum FaceData {
    #[default]
    None,
    Cage([Vec3; 3]),
    Relief([Vec3; 3]),
}

#[derive(Clone, Copy, Default)]
pub struct Face {
    pub direct: bool,
    pub index: u32,
    pub attributes: Attributes,
    pub p: [Vec3; 3],
    pub n: [Vec3; 3],
    pub uv: [Vec2; 3],
    pub tangent: [Vec4; 3],
    pub aux: FaceData,
    // UV chart and closed shell are independent. An exit can cross a UV seam.
    pub group: u32,
    pub component: u32,
}
// MikkTSpace writes into the final Low faces in place.
pub struct Mesh<'a> {
    pub faces: &'a mut [(usize, Face)],
}
impl bevy_mikktspace::Geometry for Mesh<'_> {
    fn num_faces(&self) -> usize {
        self.faces.len()
    }
    fn num_vertices_of_face(&self, _: usize) -> usize {
        3
    }
    fn position(&self, i: usize, j: usize) -> [f32; 3] {
        self.faces[i].1.p[j].to_array()
    }
    fn normal(&self, i: usize, j: usize) -> [f32; 3] {
        self.faces[i].1.n[j].to_array()
    }
    fn tex_coord(&self, i: usize, j: usize) -> [f32; 2] {
        self.faces[i].1.uv[j].to_array()
    }
    fn set_tangent(&mut self, t: Option<bevy_mikktspace::TangentSpace>, i: usize, j: usize) {
        if let Some(t) = t {
            self.faces[i].1.tangent[j] = t.tangent_encoded().into()
        }
    }
}
// Keep High geometry indexed. Only Low needs texture coordinates,
// tangent frames and cage storage. Indices are validated at parse time.
#[derive(Clone, Copy, Default)]
pub struct Attributes {
    pub id: [u8; 3],
    pub opacity: f32,
}

#[derive(Default)]
pub struct Triangle {
    pub attributes: Attributes,
    pub n: [Vec3; 3],
    indices: [u32; 3],
    pub group: u32,
}
pub struct IndexedMesh {
    colors: Vec<Vec3>,
    pub faces: Vec<Triangle>,
    pub adjusted: Vec<[Vec3; 3]>,
    vertices: Vec<Vec3>,
    uvs: Vec<[Vec2; 3]>,
}
impl IndexedMesh {
    pub fn vertex_color(&self, index: usize, b: Vec2) -> Vec3 {
        let [a, x, y] = self.faces[index].indices.map(|i| self.colors[i as usize]);
        a + (x - a) * b.x + (y - a) * b.y
    }
    pub fn points(&self, f: &Triangle) -> [Vec3; 3] {
        f.indices.map(|i| self.vertices[i as usize])
    }
    fn reverse(&mut self) {
        for f in &mut self.faces {
            f.indices.swap(1, 2);
            f.n.swap(1, 2);
        }
        for uv in &mut self.uvs {
            uv.swap(1, 2);
        }
    }
    fn bounds(&self) -> (Vec3, Vec3) {
        self.faces.iter().flat_map(|f| self.points(f)).fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(v), hi.max(v)),
        )
    }
}
fn numbers<const N: usize>(s: &str) -> Option<[f32; N]> {
    let mut it = s.split_whitespace();
    let mut a = [0.; N];
    for v in &mut a {
        *v = it.next()?.parse::<f32>().ok().filter(|x| x.is_finite())?
    }
    it.next().is_none().then_some(a)
}
fn idx(s: &str, n: usize) -> Option<usize> {
    let i = s.parse::<isize>().ok()?;
    let j = if i < 0 {
        n.checked_add_signed(i)?
    } else {
        (i as usize).checked_sub(1)?
    };
    (j < n).then_some(j)
}
pub type Palette = BTreeMap<String, [u8; 3]>;
fn label(palette: &mut Palette, pair: &Pair, kind: &str, name: &str) -> Result<[u8; 3]> {
    if name.is_empty()
        || name.len() > 256
        || kind == "group" && name.split_whitespace().count() != 1
    {
        return Err(reject(
            "ID_BINDING",
            format!(
                "{} needs a single named OBJ {kind} on each source face",
                pair.id
            ),
        ));
    }
    let key = format!("{}/{kind}/{name}", pair.id);
    Ok(*palette.entry(key).or_insert_with_key(|s| {
        let hash = Sha256::digest(s.as_bytes());
        [hash[0], hash[1], hash[2]]
    }))
}

fn parse(
    bytes: &[u8],
    role: &str,
    pair: &Pair,
    m: Mat4,
    params: &Params,
    palette: &mut Palette,
) -> Result<IndexedMesh> {
    let src = std::str::from_utf8(bytes).map_err(|_| reject("OBJ_FORMAT", "Expected UTF-8 OBJ"))?;
    let normal = m.inverse().transpose();
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let mut ns = Vec::new();
    let mut faces = Vec::new();
    let mut uvs = Vec::new();
    let sign = m.determinant().signum();
    let mut material = None;
    let source = role
        == if params.mode.resolve(pair.mode)? == PairMode::Lod0 {
            "low"
        } else {
            "high"
        };
    let id_kind = (source && params.maps.contains(&Map::Id))
        .then_some(params.id_source.unwrap_or(IdSource::Material));
    let id = id_kind == Some(IdSource::Material);
    let mut colors = Vec::new();
    let mut object = "";
    let mut group_name = "";
    let opacity = source && params.maps.contains(&Map::Opacity) && !params.projection_mask();
    for (line, s) in src.lines().enumerate() {
        let s = s.split('#').next().unwrap().trim();
        if s.is_empty() {
            continue;
        }
        let (tag, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
        let bad = || {
            reject(
                "OBJ_FORMAT",
                format!("{} {role} line {}", pair.id, line + 1),
            )
        };
        match tag {
            "v" => {
                let xyz = if let Some([x, y, z, r, g, b]) = numbers::<6>(rest) {
                    if [r, g, b].iter().any(|v| !(0.0..=1.).contains(v)) {
                        return Err(reject(
                            "VERTEX_COLOR",
                            format!(
                                "{} {role} line {} expects linear vertex RGB in [0,1]",
                                pair.id,
                                line + 1
                            ),
                        ));
                    }
                    if id_kind == Some(IdSource::VertexColor) {
                        colors.push(Vec3::new(r, g, b));
                    }
                    [x, y, z]
                } else {
                    if id_kind == Some(IdSource::VertexColor) {
                        return Err(reject(
                            "VERTEX_COLOR",
                            format!("{} {role} line {} needs v x y z r g b", pair.id, line + 1),
                        ));
                    }
                    numbers::<3>(rest).ok_or_else(bad)?
                };
                let p = m.transform_point3(Vec3::from(xyz));
                if !p.is_finite() || p.abs().max_element() > 1e6 {
                    return Err(bad());
                }
                pos.push(p)
            }
            "vt" => uv.push(Vec2::from(numbers::<2>(rest).ok_or_else(bad)?)),
            "vn" => {
                let n = Vec3::from(numbers::<3>(rest).ok_or_else(bad)?);
                if (n.length() - 1.).abs() > 0.01 {
                    return Err(reject("NORMAL", "Expected unit normals"));
                }
                ns.push(
                    normal
                        .transform_vector3(n)
                        .try_normalize()
                        .ok_or_else(bad)?,
                )
            }
            "usemtl" => material = Some(rest.trim()),
            "o" => object = rest.trim(),
            "g" => group_name = rest.trim(),
            "s" | "mtllib" => (),
            "f" => {
                if role != "cage"
                    && match material {
                        Some(t) => !pair.materials.iter().any(|s| s == t),
                        None => {
                            pair.materials.len() > 1 || (id || opacity) && pair.materials.is_empty()
                        }
                    }
                {
                    return Err(reject("MATERIAL", "Unknown or ambiguous OBJ material"));
                }
                let mut tri = Triangle::default();
                match id_kind {
                    Some(IdSource::Pair) => {
                        tri.attributes.id = label(palette, pair, "pair", &pair.id)?
                    }
                    Some(IdSource::Mesh) => {
                        tri.attributes.id = label(palette, pair, "mesh", object)?
                    }
                    Some(IdSource::Group) => {
                        tri.attributes.id = label(palette, pair, "group", group_name)?
                    }
                    _ => {}
                }
                if id || opacity {
                    let slot = material.unwrap_or(&pair.materials[0]);
                    let data = pair.source_attributes.get(slot);
                    let missing = |code, key: &str| {
                        reject(
                            code,
                            format!(
                                "Pair {} {role} line {} needs {key} for material {slot}",
                                pair.id,
                                line + 1
                            ),
                        )
                        .at("pairs.source_attributes")
                    };
                    if id {
                        tri.attributes.id = data
                            .and_then(|a| a.id)
                            .ok_or_else(|| missing("MISSING_ID", "id"))?;
                    }
                    if opacity {
                        tri.attributes.opacity = data
                            .and_then(|a| a.opacity)
                            .ok_or_else(|| missing("MISSING_OPACITY", "opacity"))?;
                    }
                }
                let mut uv_tri = [Vec2::ZERO; 3];
                let mut corners = rest.split_whitespace();
                for (j, uv_corner) in uv_tri.iter_mut().enumerate() {
                    let mut c = corners.next().ok_or_else(bad)?.split('/');
                    let i = idx(c.next().ok_or_else(bad)?, pos.len()).ok_or_else(bad)?;
                    tri.indices[j] = u32::try_from(i).map_err(|_| bad())?;
                    match c.next() {
                        Some(s) if !s.is_empty() => {
                            *uv_corner = uv[idx(s, uv.len()).ok_or_else(bad)?]
                        }
                        _ if role == "low" => {
                            return Err(reject("UV_MISSING", "Low needs face-indexed UVs"));
                        }
                        _ => (),
                    }
                    if let Some(s) = c.next() {
                        tri.n[j] = ns[idx(s, ns.len()).ok_or_else(bad)?]
                    }
                    if c.next().is_some() {
                        return Err(bad());
                    }
                }
                if corners.next().is_some() {
                    return Err(reject("TRIANGLES_ONLY", "Triangulate before export"));
                }
                let [a, b, c] = tri.indices.map(|i| pos[i as usize]);
                let f = (b - a).cross(c - a).try_normalize().ok_or_else(bad)? * sign;
                for n in &mut tri.n {
                    if *n == Vec3::ZERO {
                        *n = f
                    }
                    if n.dot(f) <= 0. {
                        return Err(reject("WINDING", "Normals oppose or graze the face"));
                    }
                }
                if faces.len() >= u32::MAX as usize {
                    return Err(bad());
                }
                if role == "low" {
                    uvs.push(uv_tri);
                }
                faces.push(tri)
            }
            _ => return Err(bad()),
        }
    }
    if faces.is_empty() {
        return Err(reject("EMPTY_MESH", role));
    }
    Ok(IndexedMesh {
        colors,
        faces,
        vertices: pos,
        adjusted: Vec::new(),
        uvs,
    })
}
struct Groups(Vec<usize>);
impl Groups {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i]
        }
        i
    }
    fn join(&mut self, i: usize, j: usize) {
        let a = self.root(i);
        let b = self.root(j);
        self.0[a] = b
    }
}
fn group(mesh: &mut IndexedMesh, low: bool, closed: bool) -> Result<()> {
    let mut edges = HashMap::with_capacity(mesh.faces.len() * 3 / 2 + 1);
    let mut groups = Groups((0..mesh.faces.len()).collect());
    for (i, f) in mesh.faces.iter().enumerate() {
        for j in 0..3 {
            let k = (j + 1) % 3;
            let (a, b) = (f.indices[j], f.indices[k]);
            let key = ((a.min(b) as u64) << 32) | a.max(b) as u64;
            let v = edges.entry(key).or_insert((i as u32, j as u8, false));
            let (other, corner) = (v.0 as usize, v.1 as usize);
            if other == i {
                continue;
            }
            let prev = &mesh.faces[other];
            if v.2 || prev.indices[corner] != b {
                return Err(reject("WINDING", "Inconsistent or nonmanifold edge"));
            }
            v.2 = true;
            if !low
                || (mesh.uvs[other][corner] == mesh.uvs[i][k]
                    && mesh.uvs[other][(corner + 1) % 3] == mesh.uvs[i][j])
            {
                groups.join(other, i)
            }
        }
    }
    if closed && edges.values().any(|v| !v.2) {
        return Err(reject(
            "OPEN_SHELL",
            "Thickness requires closed source geometry",
        ));
    }
    drop(edges);
    let mut volumes = HashMap::new();
    for (i, f) in mesh.faces.iter_mut().enumerate() {
        f.group = groups.root(i) as u32;
        if closed {
            let [a, b, c] = f.indices.map(|i| mesh.vertices[i as usize].as_dvec3());
            *volumes.entry(f.group).or_insert(0.) += a.dot(b.cross(c));
        }
    }
    if volumes.values().any(|&v| v <= 0.) {
        return Err(reject("WINDING", "Closed shell must face out"));
    }
    Ok(())
}
fn overlap(a: [DVec2; 3], b: [DVec2; 3]) -> bool {
    for (p, q) in [(a, b), (b, a)] {
        let sign = (p[1] - p[0]).perp_dot(p[2] - p[0]).signum();
        for j in 0..3 {
            let edge = p[(j + 1) % 3] - p[j];
            if q.iter().all(|v| sign * edge.perp_dot(*v - p[j]) <= 0.) {
                return false;
            }
        }
    }
    true
}
fn close(a: [DVec2; 3], b: [DVec2; 3], dist: f64) -> bool {
    for (p, q) in [(a, b), (b, a)] {
        for j in 0..3 {
            let e = p[(j + 1) % 3] - p[j];
            for v in q {
                let d = v - p[j];
                if (d - e * (e.dot(d) / e.length_squared()).clamp(0., 1.)).length() + 1e-6 < dist {
                    return true;
                }
            }
        }
    }
    false
}
fn audit(faces: &[(usize, Face)], params: &Params) -> Result<()> {
    let size = DVec2::from_array(params.resolution_px.map(f64::from));
    let pad = params.padding_px as f64;
    let mut boxes = vec![];
    for (pair, f) in faces {
        let pts = f.uv.map(|v| v.as_dvec2() * size);
        let [a, b, c] = pts;
        if (b - a).perp_dot(c - a) == 0. {
            return Err(reject("UV_DEGENERATE", "Collapsed UV triangle"));
        }
        let min = a.min(b).min(c);
        let max = a.max(b).max(c);
        if min.min_element() < 0. || (size - max).min_element() < 0. {
            return Err(reject("UV_BOUNDS", "UV outside [0,1]"));
        }
        if min.min_element() + 1e-6 < pad || (size - max).min_element() + 1e-6 < pad {
            return Err(reject("UV_PADDING", "Insufficient border"));
        }
        boxes.push((min, max, (*pair, f.group), pts));
    }
    boxes.sort_unstable_by(|a, b| a.0.x.total_cmp(&b.0.x));
    for (i, &(min, max, id, p)) in boxes.iter().enumerate() {
        for &(u, v, other, q) in &boxes[i + 1..] {
            if u.x > max.x + 2. * pad {
                break;
            }
            if u.y > max.y + 2. * pad || v.y < min.y - 2. * pad {
                continue;
            }
            if overlap(p, q) {
                return Err(reject("UV_OVERLAP", "Overlapping Low UV triangles"));
            }
            if id != other && pad > 0. && close(p, q, 2. * pad) {
                return Err(reject("UV_PADDING", "Separate charts by twice the padding"));
            }
        }
    }
    Ok(())
}

pub struct Scene {
    pub palette: Palette,
    pub pair_modes: BTreeMap<String, PairMode>,
    pub inputs: BTreeMap<PathBuf, String>,
    pub ids: Vec<String>,
    pub sources: Vec<IndexedMesh>,
    // One matrix per pair only for normal_os. A shared atlas can contain
    // multiple independent object frames.
    pub normal_to_object: Vec<Mat3>,
    pub sets: BTreeMap<String, Vec<(usize, Face)>>,
}
impl Scene {
    // Position describes the placed receiver. A shared range keeps gradients
    // continuous between texture sets and independent of High or cage extent.
    pub fn position_bounds(&self, params: &Params) -> Option<[[f32; 3]; 2]> {
        if !params.maps.contains(&Map::Position) {
            return None;
        }
        let (lo, hi) = self.sets.values().flatten().flat_map(|(_, f)| f.p).fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p), hi.max(p)),
        );
        Some([lo.to_array(), hi.to_array()])
    }
}

pub fn load(asset: &Path, params: &Params, cancel: &AtomicBool) -> Result<Scene> {
    let asset = asset.canonicalize().map_err(input_error)?;
    let root = asset
        .parent()
        .ok_or_else(|| invalid("INPUT_PATH", "Expected an asset file"))?;
    let bytes = fs::read(&asset).map_err(input_error)?;
    let mut inputs = BTreeMap::from([(asset.clone(), sha(&bytes))]);
    let a = provider::parse(root, &bytes, &mut inputs, params.mode)?;
    if a.schema_version != 1
        || a.unit != "m"
        || a.handedness != "RH"
        || a.forward != "+Z"
        || a.up != "+Y"
        || a.pairs.is_empty()
    {
        return Err(invalid(
            "INVALID_ASSET",
            "Expected v1 meter RH +Y up +Z forward and at least one pair",
        ));
    }
    let mut scene = Scene {
        palette: BTreeMap::new(),
        pair_modes: BTreeMap::new(),
        inputs,
        ids: vec![],
        sources: vec![],
        normal_to_object: vec![],
        sets: BTreeMap::new(),
    };
    for (i, p) in a.pairs.iter().enumerate() {
        cancelled(cancel)?;
        if !portable(&p.id)
            || !portable(&p.set)
            || scene.ids.contains(&p.id)
            || scene
                .sets
                .keys()
                .any(|k| k != &p.set && k.eq_ignore_ascii_case(&p.set))
            || p.materials.iter().any(|s| s.trim().is_empty())
            || p.uv_channel.trim().is_empty()
            || p.cage.is_none() && p.cage_sha256.is_some()
        {
            return Err(invalid(
                "PAIR",
                "Invalid ID, set collision, UV name, cage or material list",
            ));
        }
        let mode = params.mode.resolve(p.mode)?;
        if params.mode == BakeMode::Mixed {
            scene.pair_modes.insert(p.id.clone(), mode);
        }
        for (slot, data) in &p.source_attributes {
            if !p.materials.contains(slot)
                || data.opacity.is_some_and(|v| !(0.0..=1.0).contains(&v))
            {
                return Err(invalid(
                    "SOURCE_ATTRIBUTES",
                    "Use a declared material slot and linear opacity in [0,1]",
                )
                .at("pairs.source_attributes"));
            }
        }
        let m = p
            .transform
            .map(|v| Mat4::from_cols_array_2d(&v).transpose())
            .unwrap_or(Mat4::IDENTITY);
        if !m.is_finite() || !m.inverse().is_finite() || m.row(3) != Vec4::W {
            return Err(reject("TRANSFORM", "Expected invertible affine transform"));
        }
        let mut read = |name: &str, role: &str, digest: &Option<String>| -> Result<IndexedMesh> {
            let path = Path::new(name);
            if !path.components().all(|c| {
                matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            }) || !name.to_ascii_lowercase().ends_with(".obj")
            {
                return Err(invalid(
                    "INPUT_PATH",
                    "Expected a relative OBJ below the manifest",
                ));
            }
            let file = root.join(path).canonicalize().map_err(input_error)?;
            if !file.starts_with(root) {
                return Err(invalid("INPUT_PATH", "Input escapes manifest directory"));
            }
            let bytes = fs::read(&file).map_err(input_error)?;
            let hash = sha(&bytes);
            if digest.as_ref().is_some_and(|v| *v != hash)
                || scene
                    .inputs
                    .insert(file, hash.clone())
                    .is_some_and(|v| v != hash)
            {
                return Err(reject("INPUT_DRIFT", name));
            }
            let obj = parse(&bytes, role, p, m, params, &mut scene.palette)?;
            if role == "low" {
                let verified = match &p.uv_proof {
                    None => p.uv_channel == "uv0",
                    Some(proof) => {
                        proof.channel == p.uv_channel
                            && hash == proof.low_sha256
                            && obj
                                .uvs
                                .iter()
                                .flat_map(|uv| uv.map(|v| v.to_array()))
                                .eq(proof.corners.iter().copied())
                    }
                };
                if !verified {
                    return Err(reject(
                        "UV_PROOF",
                        "Selected UVs must match every stored corner and Low digest",
                    ));
                }
            }
            Ok(obj)
        };
        match mode {
            PairMode::HighToLow if p.high.is_none() => {
                return Err(
                    invalid("MISSING_HIGH", "Supply High or request mode lod0").at("pairs.high")
                );
            }
            PairMode::Lod0
                if p.high.is_some()
                    || p.high_sha256.is_some()
                    || p.cage.is_some()
                    || p.cage_sha256.is_some() =>
            {
                return Err(
                    invalid("LOD0_INPUT", "LOD0 accepts Low only, without High or cage")
                        .at("pairs"),
                );
            }
            _ => {}
        }
        let mut high = p
            .high
            .as_ref()
            .map(|name| read(name, "high", &p.high_sha256))
            .transpose()?;
        let mut low = read(&p.low, "low", &p.low_sha256)?;
        let mut cage = p
            .cage
            .as_ref()
            .map(|name| read(name, "cage", &p.cage_sha256))
            .transpose()?;
        if m.determinant() < 0. {
            if let Some(h) = &mut high {
                h.reverse()
            }
            low.reverse();
            if let Some(c) = &mut cage {
                c.reverse();
            }
        }
        let mut reach = params.front_m.max(params.rear_m);
        if let Some(c) = &cage {
            if c.vertices.len() != low.vertices.len() || c.faces.len() != low.faces.len() {
                return Err(reject("CAGE_TOPOLOGY", "Cage and Low counts differ"));
            }
            for (l, f) in low.faces.iter().zip(&c.faces) {
                if l.indices != f.indices {
                    return Err(reject("CAGE_TOPOLOGY", "Cage and Low face indices differ"));
                }
                let a = c.points(f);
                let b = low.points(l);
                for j in 0..3 {
                    if (a[j] - b[j]).dot(l.n[j]) <= 0. {
                        return Err(reject("CAGE_DIRECTION", "Cage must be outside Low"));
                    }
                    reach = reach.max(a[j].distance(b[j]));
                }
            }
        }
        group(&mut low, true, false)?;
        if let Some(h) = &high {
            let (lo, hi) = low.bounds();
            let (a, b) = h.bounds();
            if (a - hi).max_element() > reach || (lo - b).max_element() > reach {
                return Err(reject("BOUNDS", "High outside projection bounds"));
            }
        }
        if params.maps.contains(&Map::NormalOs) {
            // Loading applies M^-T to normals. Undo that with M^T, omitting translation.
            scene.normal_to_object.push(Mat3::from_mat4(m).transpose());
        }
        scene.ids.push(p.id.clone());
        let faces = scene.sets.entry(p.set.clone()).or_default();
        let start = faces.len();
        faces.extend(low.faces.iter().enumerate().map(|(j, f)| {
            let face = Face {
                direct: mode == PairMode::Lod0,
                index: j as u32,
                attributes: f.attributes,
                p: low.points(f),
                n: f.n,
                uv: low.uvs[j],
                group: f.group,
                component: 0,
                aux: cage
                    .as_ref()
                    .map_or(FaceData::None, |c| FaceData::Cage(c.points(&c.faces[j]))),
                tangent: [Vec4::ZERO; 3],
            };
            (i, face)
        }));
        // The raster has its UV charts. Move the indexed LOD0 directly into
        // the source hierarchy, with shell connectivity independent of UVs.
        let mut source = high.unwrap_or(low);
        source.uvs = Vec::new();
        let thickness = params.maps.contains(&Map::Thickness) && !params.hemisphere();
        // The Low chart pass already checked manifold edges. Only exit
        // rays need a second grouping independent of UV connectivity.
        if mode == PairMode::HighToLow || thickness {
            group(&mut source, false, thickness).map_err(|mut e| {
                e.message = format!("Pair {}: {}", p.id, e.message);
                e
            })?;
        }
        if mode == PairMode::Lod0 && thickness {
            for ((_, face), tri) in faces[start..].iter_mut().zip(&source.faces) {
                face.component = tri.group;
            }
        }
        scene.sources.push(source);
    }
    if params.mode == BakeMode::Mixed
        && (!scene.pair_modes.values().any(|m| *m == PairMode::Lod0)
            || !scene.pair_modes.values().any(|m| *m == PairMode::HighToLow))
    {
        return Err(invalid(
            "PAIR_MODE",
            "Mixed jobs need both high_to_low and lod0 pairs",
        )
        .at("pairs.mode"));
    }
    let mut colors = BTreeSet::new();
    for rgb in scene.palette.values() {
        if *rgb == [0; 3] || !colors.insert(*rgb) {
            return Err(reject(
                "ID_COLLISION",
                "Generated RGB is reserved or ambiguous. Rename the source or provide material IDs",
            ));
        }
    }
    for faces in scene.sets.values() {
        audit(faces, params)?
    }
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bvh::{Mode, Tree};

    #[test]
    fn local_ao_bounds_keep_real_occluders() {
        // Sloped banks around several troughs. Compare every candidate
        // with the primary traversal, which bypasses all AO cone tests.
        let mut mesh = IndexedMesh {
            colors: vec![],
            vertices: vec![],
            faces: vec![],
            uvs: vec![],
            adjusted: vec![],
        };
        const SIDE: u32 = 20;
        for z in 0..=SIDE {
            for x in 0..=SIDE {
                let slope = (x as f32 * 0.8).sin() * 0.45 + (z as f32 * 0.6).sin() * 0.19;
                // Leave a flat strip farther than the AO radius from the banks.
                let y = slope * ((12. - x as f32) / 3.).clamp(0., 1.);
                mesh.vertices.push(Vec3::new(x as f32, y, -(z as f32)));
            }
        }
        for z in 0..SIDE {
            for x in 0..SIDE {
                let i = z * (SIDE + 1) + x;
                for indices in [[i, i + 1, i + SIDE + 2], [i, i + SIDE + 2, i + SIDE + 1]] {
                    mesh.faces.push(Triangle {
                        indices,
                        n: [Vec3::Y; 3],
                        ..Default::default()
                    });
                }
            }
        }
        let reach = 5.;
        let tree = Tree::new(&mesh, Some(reach));
        let mut hits = 0;
        let mut tighter = 0;
        for z in 0..SIDE {
            for x in 0..SIDE {
                let p = Vec3::new(x as f32 + 0.37, 2., -(z as f32 + 0.63));
                let h = tree.trace(p, -Vec3::Y, 0., 4., Mode::Primary).unwrap();
                let cone = tree.local_cone(h);
                let fraction = cone.occluding_fraction(h.normal);
                if fraction < tree.cone().occluding_fraction(h.normal) {
                    tighter += 1;
                }
                for k in 0..48 {
                    let (s, c) = (k as f32 * 2.4).sin_cos();
                    let d = Vec3::new(c, (k as f32 + 0.5) / 64., s).normalize();
                    let exact = tree
                        .trace(h.point, d, BIAS, reach, Mode::Primary)
                        .filter(|v| !v.back)
                        .map_or(reach, |v| v.distance);
                    assert_eq!(tree.distance(h.point, d, BIAS, reach), exact);
                    if exact < reach {
                        hits += 1;
                        assert!(!cone.clear(d));
                        assert!(d.dot(h.normal).powi(2) <= fraction);
                    }
                }
            }
        }
        assert!(hits > 100 && tighter > 0, "hits {hits}, tighter {tighter}");
    }
}
