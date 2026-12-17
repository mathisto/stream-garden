//! `--mesh-audit`: looks for meshes that are wound inside out, the fault that hid the koi's
//! colors for twelve passes. Once the scene has loaded, it checks every mesh on screen two ways
//! and prints the suspects, then exits.
//!
//! - **Enclosed volume.** For a closed mesh wound counterclockwise seen from outside, the signed
//!   volume (the sum of p0 · (p1 × p2) / 6 over its triangles) is positive. Negative means the
//!   faces point in. Open meshes (grass blades, a disc) enclose nothing, so a small volume either
//!   way says little, so only meshes with next to no open edges are judged on it.
//! - **Stored normals.** Where a mesh brings its own normals, each triangle's winding normal
//!   should agree with them. Normals computed from the winding always agree, so this catches only
//!   meshes whose normals were set by hand, like the lily pads.

use std::collections::HashMap;

use bevy::{
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};

pub struct Finding {
    pub volume: f32,
    /// Share of edges shared by exactly two triangles: near 1 for a closed mesh, which alone
    /// encloses a volume whose sign means anything.
    pub closed: f32,
    /// The volume of the mesh's bounding box, to judge the signed volume against.
    pub bounds: f32,
    /// Share of triangles whose winding disagrees with their stored normals.
    pub against_normals: f32,
    pub triangles: usize,
}

pub fn audit_mesh(mesh: &Mesh) -> Option<Finding> {
    // A mesh made for the render world alone has left the main world once drawn: it can't be
    // read here, and the caller reports it as unreadable.
    let Ok(VertexAttributeValues::Float32x3(p)) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let normals = match mesh.try_attribute(Mesh::ATTRIBUTE_NORMAL) {
        Ok(VertexAttributeValues::Float32x3(n)) => Some(n),
        _ => None,
    };
    let tris: Vec<[usize; 3]> = match mesh.try_indices() {
        Ok(Indices::U32(i)) => i
            .chunks_exact(3)
            .map(|c| [c[0] as usize, c[1] as usize, c[2] as usize])
            .collect(),
        Ok(Indices::U16(i)) => i
            .chunks_exact(3)
            .map(|c| [c[0] as usize, c[1] as usize, c[2] as usize])
            .collect(),
        Err(_) => (0..p.len() / 3)
            .map(|t| [3 * t, 3 * t + 1, 3 * t + 2])
            .collect(),
    };
    if tris.is_empty() {
        return None;
    }
    let v = |i: usize| Vec3::from(p[i]);
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for q in p {
        lo = lo.min(Vec3::from(*q));
        hi = hi.max(Vec3::from(*q));
    }
    let center = (lo + hi) * 0.5;
    let (mut volume, mut against) = (0.0f32, 0usize);
    for &[a, b, c] in &tris {
        let (pa, pb, pc) = (v(a) - center, v(b) - center, v(c) - center);
        volume += pa.dot(pb.cross(pc)) / 6.0;
        if let Some(n) = normals {
            let wound = (pb - pa).cross(pc - pa);
            let stored = Vec3::from(n[a]) + Vec3::from(n[b]) + Vec3::from(n[c]);
            if wound.dot(stored) < 0.0 {
                against += 1;
            }
        }
    }
    // Edges by quantized endpoint, so split vertices (seams, flat shading) still pair up.
    let key = |i: usize| {
        let q = (v(i) * 1e4).round();
        (q.x as i64, q.y as i64, q.z as i64)
    };
    let mut edges: HashMap<_, u32> = HashMap::new();
    for &[a, b, c] in &tris {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let (ki, kj) = (key(i), key(j));
            *edges
                .entry(if ki < kj { (ki, kj) } else { (kj, ki) })
                .or_default() += 1;
        }
    }
    let closed = edges.values().filter(|&&n| n == 2).count() as f32 / edges.len().max(1) as f32;
    let size = hi - lo;
    Some(Finding {
        volume,
        closed,
        bounds: size.x * size.y * size.z,
        against_normals: against as f32 / tris.len() as f32,
        triangles: tris.len(),
    })
}

/// A mesh's name for the report: its own `Name`, or its nearest named ancestor's.
fn label(e: Entity, names: &Query<&Name>, parents: &Query<&ChildOf>) -> String {
    let mut at = e;
    for _ in 0..8 {
        if let Ok(n) = names.get(at) {
            return n.to_string();
        }
        match parents.get(at) {
            Ok(p) => at = p.parent(),
            Err(_) => break,
        }
    }
    format!("{e}")
}

#[allow(clippy::too_many_arguments)]
pub fn mesh_audit(
    cli: Res<crate::Cli>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    shown: Query<(Entity, &Mesh3d, Option<&MeshMaterial3d<StandardMaterial>>)>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    if !cli.mesh_audit {
        return;
    }
    *frames += 1;
    if *frames != 300 {
        return;
    }
    // One line per mesh asset, under the first name that shows it.
    let mut seen: HashMap<AssetId<Mesh>, (String, usize, &str)> = HashMap::new();
    for (e, m, mat) in &shown {
        // Only a standard material says here whether it culls; custom ones (the sway, grass and
        // petal materials) are reported as unknown.
        let culled = match mat.and_then(|h| materials.get(&h.0)) {
            Some(m) => {
                if m.cull_mode.is_some() {
                    "back faces culled"
                } else {
                    "double-sided"
                }
            }
            None => "custom material",
        };
        let entry = seen
            .entry(m.0.id())
            .or_insert_with(|| (label(e, &names, &parents), 0, culled));
        entry.1 += 1;
    }
    let mut rows = Vec::new();
    let mut unreadable = Vec::new();
    for (id, (name, count, culled)) in &seen {
        match meshes.get(*id).and_then(audit_mesh) {
            Some(f) => rows.push((name.clone(), *count, *culled, f)),
            None => unreadable.push(format!("{name} ({culled})")),
        }
    }
    unreadable.sort();
    unreadable.dedup();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let mut suspects = 0;
    println!("mesh audit: {} meshes", rows.len());
    for (name, count, culled, f) in &rows {
        // Closed means next to no border at all: a big open grid like the ground has a border of
        // well under 1% of its edges, and an open surface's signed volume depends only on where
        // its bounding box's center falls.
        let inside_out = f.closed > 0.999 && f.volume < -0.05 * f.bounds;
        let flipped = f.against_normals > 0.5;
        if inside_out || flipped {
            suspects += 1;
            println!(
                "  SUSPECT {name} (x{count}, {culled}): {} triangles, {:.0}% of edges closed, signed volume {:.2e} of bounds {:.2e}, {:.0}% against stored normals",
                f.triangles,
                f.closed * 100.0,
                f.volume,
                f.bounds,
                f.against_normals * 100.0
            );
        }
    }
    let closed: Vec<&str> = rows
        .iter()
        .filter(|r| r.3.closed > 0.999)
        .map(|r| r.0.as_str())
        .collect();
    println!(
        "mesh audit: {} closed meshes judged by volume: {closed:?}",
        closed.len()
    );
    // What the scene draws, by name: each mesh's triangles times how many entities show it.
    let mut drawn: HashMap<&str, (usize, usize)> = HashMap::new();
    for (name, count, _, f) in &rows {
        let e = drawn.entry(name.as_str()).or_default();
        e.0 += f.triangles * count;
        e.1 += count;
    }
    let total: usize = drawn.values().map(|d| d.0).sum();
    let mut top: Vec<_> = drawn.into_iter().collect();
    top.sort_by_key(|(_, d)| std::cmp::Reverse(d.0));
    println!(
        "mesh audit: {:.2} M triangles drawn by CPU-readable meshes; the most:",
        total as f64 / 1e6
    );
    for (name, (tris, n)) in top.iter().take(12) {
        println!(
            "  {:>9} triangles  {:4.1}%  {name} ({n} drawn)",
            tris,
            *tris as f64 * 100.0 / total.max(1) as f64
        );
    }
    println!(
        "mesh audit: {suspects} suspects; not readable on the CPU (render world only, covered by unit tests): {unreadable:?}"
    );
    exit.write(AppExit::Success);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flipped(mut mesh: Mesh) -> Mesh {
        if let Some(Indices::U32(i)) = mesh.indices_mut() {
            for t in i.chunks_exact_mut(3) {
                t.swap(1, 2);
            }
        }
        mesh
    }

    #[test]
    fn finds_an_inside_out_sphere_and_passes_a_good_one() {
        let good = Sphere::new(1.0).mesh().ico(3).unwrap();
        let good = {
            let mut m = good;
            if let Some(Indices::U16(i)) = m.indices() {
                let v: Vec<u32> = i.iter().map(|&x| x as u32).collect();
                m.insert_indices(Indices::U32(v));
            }
            m
        };
        let f = audit_mesh(&good).unwrap();
        assert!(
            f.volume > 0.5 * 4.18 && f.against_normals < 0.01,
            "good sphere: {} {}",
            f.volume,
            f.against_normals
        );
        let bad = audit_mesh(&flipped(good)).unwrap();
        assert!(bad.volume < 0.0 && bad.against_normals > 0.99);
        assert!(f.closed > 0.999, "a sphere is closed: {}", f.closed);
    }

    #[test]
    fn lily_pads_face_up() {
        let mesh = crate::lily::pad_for_test();
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        let Some(Indices::U32(i)) = mesh.indices() else {
            panic!()
        };
        let up = i.chunks_exact(3).filter(|t| {
            let (a, b, c) = (
                Vec3::from(p[t[0] as usize]),
                Vec3::from(p[t[1] as usize]),
                Vec3::from(p[t[2] as usize]),
            );
            (b - a).cross(c - a).y > 0.0
        });
        assert_eq!(up.count(), i.len() / 3, "every pad triangle faces the sky");
    }

    #[test]
    fn koi_are_wound_outward() {
        let mesh = crate::koi_mesh::koi_mesh_for_test();
        let f = audit_mesh(&mesh).unwrap();
        assert!(f.volume > 0.0, "koi volume {}", f.volume);
    }
}
