//! The dry garden's edge: weathered cedar boards set on edge round the gravel, and the stakes
//! that hold them (`tools/blender/edging.py`; why a board, and its sizes, in
//! `docs/research/2026-12-15-garden-edge.md`).
//!
//! The garden's long sides follow the river, so they curve, and a straight 2 m board would stand
//! off the gravel by centimeters at its middle. A board 30 mm thick bends that far easily, so
//! each is bent to its run here: the boards load as plain meshes, and once they have, every
//! placement gets its own copy with the vertices carried along the run's curve. Each board also
//! sits a few millimeters higher or lower than its neighbors, slopes a little end to end and
//! leans a little, as boards do once the ground has settled under them.

use bevy::{mesh::VertexAttributeValues, prelude::*};

use crate::bed::Rng;
use crate::scenery::{GARDEN_U, GARDEN_V, garden_xz};

/// The boards' lengths (m), in the order of `BOARDS` in tools/blender/edging.py.
const BOARDS: [f32; 8] = [1.6, 1.9, 1.3, 2.2, 1.5, 1.75, 1.4, 2.0];
const THICK: f32 = 0.03;
/// The stakes' side (m).
const STAKE: f32 = 0.034;
/// How far the boards' inner faces stand inside the gravel's edge, hiding it.
const INSET: f32 = 0.006;

/// One side of the garden: the center line of its boards, sampled every centimeter, with the
/// distance along it.
struct Run {
    pts: Vec<Vec2>,
    dist: Vec<f32>,
    /// Which side of the line is out of the garden: -1, the right, always.
    out: f32,
}

impl Run {
    fn new(line: impl Fn(f32) -> Vec2, len: f32, outward: Vec2) -> Self {
        let n = (len / 0.01).ceil().max(2.0) as usize;
        let mut pts: Vec<Vec2> = (0..=n).map(|i| line(len * i as f32 / n as f32)).collect();
        // The board's frame (along, up, -out) must be a rotation, which puts the outside on the
        // right of the direction of travel: walk the line the other way if it is on the left.
        let mid = pts[n / 2 + 1] - pts[n / 2];
        if mid.perp().dot(outward) > 0.0 {
            pts.reverse();
        }
        let mut dist = vec![0.0];
        for w in pts.windows(2) {
            dist.push(dist.last().unwrap() + w[0].distance(w[1]));
        }
        Run {
            pts,
            dist,
            out: -1.0,
        }
    }

    fn len(&self) -> f32 {
        *self.dist.last().unwrap()
    }

    /// The point `s` along the run, and the unit tangent there.
    fn at(&self, s: f32) -> (Vec2, Vec2) {
        let s = s.clamp(0.0, self.len());
        let i = self
            .dist
            .partition_point(|&d| d <= s)
            .clamp(1, self.pts.len() - 1)
            - 1;
        let f = (s - self.dist[i]) / (self.dist[i + 1] - self.dist[i]).max(1e-6);
        let tangent = |j: usize| {
            let (a, b) = (j.saturating_sub(1), (j + 1).min(self.pts.len() - 1));
            (self.pts[b] - self.pts[a]).normalize()
        };
        (
            self.pts[i].lerp(self.pts[i + 1], f),
            tangent(i).lerp(tangent(i + 1), f).normalize(),
        )
    }

    /// The horizontal unit normal pointing out of the garden at `s`.
    fn outward(&self, s: f32) -> Vec2 {
        self.at(s).1.perp() * self.out
    }
}

/// One board on its run.
struct Place {
    board: usize,
    run: usize,
    /// Where it starts along the run, and how much it is stretched to fill its share.
    start: f32,
    stretch: f32,
    /// Its settling: height (m), slope end to end (m/m) and lean out of the garden (rad).
    lift: f32,
    slope: f32,
    lean: f32,
}

/// The boards waiting for their meshes to load.
#[derive(Resource)]
pub struct PendingEdge {
    boards: Vec<Handle<Gltf>>,
    runs: Vec<Run>,
    places: Vec<Place>,
    gravel: f32,
}

/// Lays out the edge round the gravel, whose surface is at `gravel`, and spawns the stakes;
/// `bend` spawns the boards once their meshes are in.
pub fn spawn(commands: &mut Commands, assets: &AssetServer, gravel: f32) {
    let half = THICK / 2.0;
    // The center lines, in garden (u, v): the long sides run past the corners by a board's
    // thickness and the short ends butt against them, as a carpenter would set them.
    let (lo, hi) = (INSET - half, GARDEN_V - INSET + half);
    let (left, right) = (INSET - half, GARDEN_U - INSET + half);
    let (u0, u1) = (INSET - THICK, GARDEN_U - INSET + THICK);
    let (v0, v1) = (INSET, GARDEN_V - INSET);
    let across = |u: f32, v: f32, du: f32, dv: f32| garden_xz(u + du, v + dv) - garden_xz(u, v);
    let runs = vec![
        Run::new(
            |s| garden_xz(u0 + s, lo),
            u1 - u0,
            across(GARDEN_U / 2.0, 0.0, 0.0, -1.0),
        ),
        Run::new(
            |s| garden_xz(u0 + s, hi),
            u1 - u0,
            across(GARDEN_U / 2.0, GARDEN_V, 0.0, 1.0),
        ),
        Run::new(
            |s| garden_xz(left, v0 + s),
            v1 - v0,
            across(0.0, GARDEN_V / 2.0, -1.0, 0.0),
        ),
        Run::new(
            |s| garden_xz(right, v0 + s),
            v1 - v0,
            across(GARDEN_U, GARDEN_V / 2.0, 1.0, 0.0),
        ),
    ];
    debug!(
        "garden edge: corners {:?}",
        [
            (0.0, 0.0),
            (GARDEN_U, 0.0),
            (GARDEN_U, GARDEN_V),
            (0.0, GARDEN_V)
        ]
        .map(|(u, v)| garden_xz(u, v))
    );
    let mut rng = Rng::new(733);
    let mut places = Vec::new();
    for (r, run) in runs.iter().enumerate() {
        // Enough boards to fill the run, picked so none is stretched or squeezed much.
        let count = (run.len() / 1.7).round().max(1.0) as usize;
        let mut best: (f32, Vec<usize>, Vec<f32>) = (f32::MAX, Vec::new(), Vec::new());
        for _ in 0..60 {
            let picks: Vec<usize> = (0..count)
                .map(|_| rng.next_u32() as usize % BOARDS.len())
                .collect();
            let gaps: Vec<f32> = (0..count).map(|_| rng.range(0.001, 0.004)).collect();
            let nominal: f32 = picks.iter().map(|&b| BOARDS[b]).sum();
            let stretch = (run.len() - gaps[1..].iter().sum::<f32>()) / nominal;
            let off = (stretch - 1.0).abs();
            if off < best.0 {
                best = (off, picks, gaps);
            }
        }
        let (_, picks, gaps) = best;
        let nominal: f32 = picks.iter().map(|&b| BOARDS[b]).sum();
        let stretch = (run.len() - gaps[1..].iter().sum::<f32>()) / nominal;
        let mut at = 0.0;
        for (i, &board) in picks.iter().enumerate() {
            if i > 0 {
                at += gaps[i];
                // A stake behind every second joint.
                if i % 2 == 1 {
                    spawn_stake(commands, assets, run, at - gaps[i] / 2.0, gravel, &mut rng);
                }
            }
            let len = BOARDS[board] * stretch;
            places.push(Place {
                board,
                run: r,
                start: at,
                stretch,
                lift: rng.range(-0.005, 0.004),
                slope: rng.range(-0.006, 0.006) / len,
                lean: rng.range(-0.02, 0.02),
            });
            at += len;
        }
    }
    commands.insert_resource(PendingEdge {
        boards: (0..BOARDS.len())
            .map(|b| assets.load(format!("models/edging/board_{b}.glb")))
            .collect(),
        runs,
        places,
        gravel,
    });
}

fn spawn_stake(
    commands: &mut Commands,
    assets: &AssetServer,
    run: &Run,
    s: f32,
    gravel: f32,
    rng: &mut Rng,
) {
    let (p, t) = run.at(s);
    let n = run.outward(s);
    let at = p + n * (THICK / 2.0 + STAKE / 2.0 + 0.0015);
    // The model's +x along the run, its -z out of the garden.
    let basis = Mat3::from_cols(Vec3::new(t.x, 0.0, t.y), Vec3::Y, -Vec3::new(n.x, 0.0, n.y));
    let turn = Quat::from_rotation_y(rng.range(-0.08, 0.08));
    commands.spawn((
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset("models/edging/stake.glb"))),
        Transform::from_xyz(at.x, gravel + rng.range(-0.006, 0.004), at.y)
            .with_rotation(Quat::from_mat3(&basis) * turn),
        Name::new("garden edge stake"),
    ));
}

/// Spawns the boards, each bent along its run, once their models have loaded.
#[allow(clippy::too_many_arguments)]
pub fn bend(
    mut commands: Commands,
    pending: Option<Res<PendingEdge>>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<bevy::gltf::GltfMesh>>,
    gltf_materials: Res<Assets<bevy::gltf::GltfMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(pending) = pending else {
        return;
    };
    if pending
        .boards
        .iter()
        .any(|h| assets.load_state(h).is_failed())
    {
        warn!("garden edge: a board failed to load; the gravel has no edge");
        commands.remove_resource::<PendingEdge>();
        return;
    }
    // Each board's mesh and material, once its model and everything in it is in.
    let parts: Option<Vec<(Mesh, StandardMaterial)>> = pending
        .boards
        .iter()
        .map(|h| {
            if !assets.is_loaded_with_dependencies(h) {
                return None;
            }
            let gltf = gltfs.get(h)?;
            let prim = gltf_meshes.get(gltf.meshes.first()?)?.primitives.first()?;
            let material = gltf_materials.get(gltf.materials.first()?)?;
            Some((
                meshes.get(&prim.mesh)?.clone(),
                bevy::pbr::gltf::standard_material_from_gltf_material(material),
            ))
        })
        .collect();
    let Some(parts) = parts else {
        return;
    };
    let handles: Vec<Handle<StandardMaterial>> = parts
        .iter()
        .map(|(_, m)| materials.add(m.clone()))
        .collect();
    for place in &pending.places {
        let mut mesh = parts[place.board].0.clone();
        bend_mesh(&mut mesh, &pending.runs[place.run], place, pending.gravel);
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(handles[place.board].clone()),
            Name::new("garden edge board"),
        ));
    }
    info!("garden edge: {} boards", pending.places.len());
    commands.remove_resource::<PendingEdge>();
}

/// Carries a board's vertices from its own frame (x along it from its middle, y up from the
/// gravel line, -z out of the garden) onto its run, with its settling.
fn bend_mesh(mesh: &mut Mesh, run: &Run, place: &Place, gravel: f32) {
    let half = BOARDS[place.board] / 2.0;
    // Where a vertex at `x` along the board lands, and the run's frame there.
    let frame = |x: f32| {
        let s = place.start + (x + half) * place.stretch;
        let (p, t) = run.at(s);
        let n = run.outward(s);
        (p, Vec3::new(t.x, 0.0, t.y), Vec3::new(n.x, 0.0, n.y))
    };
    // A small turn about the board's length: out and up mix.
    let lean = |out: f32, up: f32| (out + place.lean * up, up - place.lean * out);
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let local: Vec<[f32; 3]> = pos.clone();
    let moved: Vec<[f32; 3]> = local
        .iter()
        .map(|&[x, y, z]| {
            let (p, _, n) = frame(x);
            let (out, up) = lean(-z, y);
            let h = gravel + up + place.lift + place.slope * x;
            (Vec3::new(p.x, h, p.y) + n * out).to_array()
        })
        .collect();
    let turn = |v: [f32; 3], x: f32| {
        let (_, t, n) = frame(x);
        let (out, up) = lean(-v[2], v[1]);
        (t * v[0] + Vec3::Y * up + n * out).normalize_or_zero()
    };
    if let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    {
        let turned: Vec<[f32; 3]> = normals
            .iter()
            .zip(&local)
            .map(|(&v, p)| turn(v, p[0]).to_array())
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, turned);
    }
    if let Some(VertexAttributeValues::Float32x4(tangents)) =
        mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
    {
        // The frame (along, up, out) is a rotation, so the handedness in w stands.
        let turned: Vec<[f32; 4]> = tangents
            .iter()
            .zip(&local)
            .map(|(&[a, b, c, w], p)| turn([a, b, c], p[0]).extend(w).to_array())
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, turned);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, moved);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes here match what tools/blender/edging.py built.
    #[test]
    fn the_sizes_match_the_models() {
        let path = crate::assets_dir().join("models/edging/stats.json");
        let text = std::fs::read_to_string(path).unwrap();
        // The numbers after `"key":`, up to the first `}` or `]` (no JSON crate in the build).
        let numbers = |key: &str| -> Vec<f32> {
            let at = text.find(&format!("\"{key}\":")).unwrap() + key.len() + 3;
            let end = at + text[at..].find(['}', ']']).unwrap();
            text[at..end]
                .split([',', '[', ' ', '\n', '\r'])
                .filter_map(|w| w.trim().parse().ok())
                .collect()
        };
        assert_eq!(numbers("thick")[0], THICK);
        assert_eq!(numbers("stake")[0], STAKE);
        let boards = numbers("boards");
        assert_eq!(boards, BOARDS.to_vec());
    }

    /// The frame a board is carried into is a rotation, not a mirror, on every run: (along, up,
    /// -out) is right-handed, so the boards' faces keep their winding.
    #[test]
    fn the_runs_keep_the_boards_right_handed() {
        let half = THICK / 2.0;
        for (line, len, out) in [
            (
                Box::new(move |s: f32| garden_xz(s, INSET - half)) as Box<dyn Fn(f32) -> Vec2>,
                GARDEN_U,
                garden_xz(2.0, -1.0) - garden_xz(2.0, 0.0),
            ),
            (
                Box::new(move |s: f32| garden_xz(s, GARDEN_V + half)),
                GARDEN_U,
                garden_xz(2.0, GARDEN_V + 1.0) - garden_xz(2.0, GARDEN_V),
            ),
            (
                Box::new(move |s: f32| garden_xz(-half, s)),
                GARDEN_V,
                garden_xz(-1.0, 1.0) - garden_xz(0.0, 1.0),
            ),
        ] {
            let run = Run::new(line, len, out);
            for k in 0..5 {
                let s = run.len() * k as f32 / 4.0;
                let (_, t) = run.at(s);
                let n = run.outward(s);
                assert!(n.dot(out.normalize()) > 0.5, "outward {n} vs {out}");
                let (t3, n3) = (Vec3::new(t.x, 0.0, t.y), Vec3::new(n.x, 0.0, n.y));
                let det = Mat3::from_cols(t3, Vec3::Y, -n3).determinant();
                assert!((det - 1.0).abs() < 1e-3, "det {det}");
            }
        }
    }
}
