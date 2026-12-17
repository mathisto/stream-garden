//! Moon viewing (tsukimi): a sand cone in the dry garden after Ginkakuji's kogetsudai, clumps of
//! susuki by the pond, and a place to sit and watch the moon rise over the water.
//!
//! Ginkakuji's kogetsudai ("platform facing the moon") is a flat-topped cone of white sand 180 cm
//! high, reshaped every four to six weeks, beside the ginshadan, the raked "sea of silver sand"
//! that throws moonlight into the hall (Japan's Ministry of Land, Infrastructure, Transport and
//! Tourism, multilingual descriptions R1-00461 and R1-00462). Ours is the same shape at the dry
//! garden's scale: built into the gravel's own height field, so it is the same gravel, under the
//! same light and texture. It is packed sand (`gravel::Field::core`), so it holds its steep sides,
//! but the rake cuts into it and drags off what it cuts, and a foot dents it; the gravel around it
//! is raked in rings that meet the stones' rings, as a gardener rakes round anything standing in
//! the bed. The panel's "Reshape the cone" builds it again, as Ginkakuji's gardeners do. `docs/research/2026-12-16-yozakura-and-tsukimi.md` has the sources.

use bevy::prelude::*;

use crate::bed::{Bed, smoothstep};
use crate::gravel::Field;
use crate::scenery::{GARDEN_U, GARDEN_V};

/// The cone: its center in garden coordinates (u along the river, v away from it), its radius at
/// the foot and at the top, and its height, m. About a sixth of Ginkakuji's, with its steep
/// packed sides and broad flat top.
pub const CONE_UV: Vec2 = Vec2::new(2.35, 1.86);
pub const CONE_FOOT: f32 = 0.40;
pub const CONE_TOP: f32 = 0.26;
pub const CONE_HEIGHT: f32 = 0.30;
/// Rounding at the foot and the top edge, m: a packed cone's edges are crisp, not sharp.
const FOOT_ROUND: f32 = 0.025;
const RIM_ROUND: f32 = 0.012;
/// The rake rings round the cone: as `tools/karesansui.py` rakes them round the stones.
const PITCH: f32 = 0.065;
const RINGS: f32 = 5.0;
const DEPTH: f32 = 0.012;
const LAYER: f32 = 0.024;
const EDGE: f32 = 0.07;
/// The stones' moss islands, (u, v, reach): their radius plus the moss's mean reach past it.
const ISLANDS: [(f32, f32, f32); 3] = [(1.3, 1.4, 0.47), (3.2, 0.95, 0.37), (3.75, 1.8, 0.32)];

/// The cone's height above the gravel's raked level at distance `r` from its axis, m.
pub fn cone_profile(r: f32) -> f32 {
    let slope = CONE_HEIGHT / (CONE_FOOT - CONE_TOP);
    // A straight side, its foot and top edge rounded by blending with the flat on each side.
    let side = (CONE_FOOT - r) * slope;
    let soft_min = |a: f32, b: f32, k: f32| {
        let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b + (a - b) * h - k * h * (1.0 - h)
    };
    let top = soft_min(side, CONE_HEIGHT, RIM_ROUND * slope);
    -soft_min(-top, 0.0, FOOT_ROUND * slope)
}

/// Raises the cone in the gravel's field and rakes rings round it.
pub fn raise_cone(field: &mut Field) {
    let (nu, nv) = (field.nu, field.nv);
    for j in 0..nv {
        for i in 0..nu {
            let uv = Vec2::new(i as f32 * field.du, j as f32 * field.dv);
            let r = uv.distance(CONE_UV);
            let c = j * nu + i;
            if r < CONE_FOOT + 0.01 {
                // The cone stands on the gravel's mean level, packed through.
                field.h[c] = LAYER + DEPTH * 0.55 + cone_profile(r);
                field.core[c] = field.h[c];
                continue;
            }
            let past = r - CONE_FOOT;
            if past > RINGS * PITCH || field.wall[c] {
                continue;
            }
            // Where a stone's rings are nearer, they win: the two sets meet on a line between.
            let island = ISLANDS
                .iter()
                .map(|&(su, sv, reach)| uv.distance(Vec2::new(su, sv)) - reach)
                .fold(f32::MAX, f32::min);
            if island < past {
                continue;
            }
            let ridge = (0.5 + 0.5 * (std::f32::consts::TAU * past / PITCH).cos()).powf(1.4);
            let edge = uv.x.min(uv.y).min(GARDEN_U - uv.x).min(GARDEN_V - uv.y);
            let smooth = (edge / EDGE).clamp(0.0, 1.0) * smoothstep(0.0, 0.03, past);
            field.h[c] = LAYER + DEPTH * (0.55 + (ridge - 0.55) * smooth);
        }
    }
}

/// Builds the cone again where it stood, packed, as the gardener does with fresh sand: the loose
/// sand raked off it stays where it lies. Returns the sand added, m^3.
pub fn reshape_cone(field: &mut Field) -> f32 {
    let (nu, nv) = (field.nu, field.nv);
    let reach = CONE_FOOT + 0.01;
    let (mut lo, mut hi) = ([usize::MAX; 2], [0usize; 2]);
    let mut added = 0.0;
    for j in 0..nv {
        for i in 0..nu {
            let uv = Vec2::new(i as f32 * field.du, j as f32 * field.dv);
            let r = uv.distance(CONE_UV);
            if r >= reach {
                continue;
            }
            let c = j * nu + i;
            let h = LAYER + DEPTH * 0.55 + cone_profile(r);
            added += h - field.h[c];
            field.h[c] = h;
            field.core[c] = h;
            (lo, hi) = ([lo[0].min(i), lo[1].min(j)], [hi[0].max(i), hi[1].max(j)]);
        }
    }
    if lo[0] <= hi[0] {
        // The loose sand piled against the new sides slides off them.
        let pad = 3;
        field.wake([
            lo[0].saturating_sub(pad),
            (hi[0] + pad).min(nu - 1),
            lo[1].saturating_sub(pad),
            (hi[1] + pad).min(nv - 1),
        ]);
    }
    added * field.du * field.dv
}

/// The moon-viewing seat: on the meadow downstream of the pond, on the line from the moon through
/// the pond's middle, as far back as puts the moon's reflection in the middle of the water when the
/// moon stands at its full-night height. A seated eye, about a meter over the ground, which is how
/// Katsura's moon-viewing platform is used: sitting at the water, the moon in the sky and on the
/// pond at once. Returns (eye, target).
pub fn moon_view(bed: &Bed) -> (Vec3, Vec3) {
    let Some((center, water)) = crate::pond::pond_center(bed) else {
        return crate::pond::pond_view(bed);
    };
    let noise = crate::trees::land_noise();
    let moon = crate::moon::direction(1.0);
    let az = moon.xz().normalize();
    let tan_e = moon.y / moon.xz().length();
    let left = Vec2::new(az.y, -az.x);
    let p = center.xz() + az * REFLECTION_AHEAD + left * REFLECTION_LEFT;
    // Walk back from the reflection until an eye at the reflection's height line sits at least
    // SEAT above the ground.
    let mut eye = Vec3::new(p.x, water + 1.0, p.y);
    for k in 20..120 {
        let d = k as f32 * 0.05;
        let xz = p - az * d;
        let y = water + d * tan_e;
        eye = Vec3::new(xz.x, y, xz.y);
        if y - crate::trees::ground_at(bed, &noise, xz.x, xz.y) >= SEAT {
            break;
        }
    }
    // Level, a little down: the moon about 17 degrees above the middle of the frame and its
    // reflection 13 below.
    let pitch = (-2.0f32).to_radians();
    let look = Vec3::new(az.x * pitch.cos(), pitch.sin(), az.y * pitch.cos());
    (eye, eye + look * 6.0)
}

/// Where the moon's reflection falls, m upstream of the pond's middle and to the left of the line
/// through it (toward the far shore): left enough that the moon itself clears the bamboo grove
/// behind the snow-viewing lantern. And how high a seated eye is.
const REFLECTION_AHEAD: f32 = 0.2;
const REFLECTION_LEFT: f32 = 0.55;
const SEAT: f32 = 0.9;

/// The susuki: clumps on the pond's shore that frame the moon and its reflection from the seat,
/// behind the rim stones and clear of the shrubs, lantern, basin and path. World (x, z), yaw,
/// scale and shape.
const CLUMPS: [(f32, f32, f32, f32, u64); 3] = [
    // In the right foreground of the moon-viewing seat, on the bank above the pond.
    (7.9, 7.8, 0.3, 0.95, 0),
    // The far shore under the moon, beyond its reflection, its plumes on the skyline.
    (2.6, 11.8, 1.7, 0.9, 1),
    // The upstream corner, right of the reflection, beyond the snow-viewing lantern.
    (3.75, 8.38, 4.0, 0.95, 2),
];

pub fn clumps(bed: &Bed) -> Vec<crate::susuki::Clump> {
    let noise = crate::trees::land_noise();
    CLUMPS
        .iter()
        .map(|&(x, z, yaw, scale, variant)| crate::susuki::Clump {
            at: Vec3::new(x, crate::trees::ground_at(bed, &noise, x, z) - 0.02, z),
            yaw,
            scale,
            variant,
        })
        .collect()
}

pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    sway: &mut Assets<crate::trees::SwayMaterial>,
    bed: &Bed,
) {
    crate::susuki::spawn_susuki(commands, meshes, images, sway, &clumps(bed));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn graded_bed() -> Bed {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        bed
    }

    /// The cone's profile: full height on its top, nothing past its foot, and steep sides that
    /// fall the whole way between.
    #[test]
    fn the_cone_is_a_cone() {
        assert!((cone_profile(0.0) - CONE_HEIGHT).abs() < 1e-3);
        assert!((cone_profile(CONE_TOP * 0.5) - CONE_HEIGHT).abs() < 1e-3);
        assert!(cone_profile(CONE_FOOT + 0.05).abs() < 1e-3);
        let mid = (CONE_FOOT + CONE_TOP) * 0.5;
        assert!((cone_profile(mid) - CONE_HEIGHT * 0.5).abs() < 0.02);
        let mut last = f32::MAX;
        for k in 0..100 {
            let h = cone_profile(k as f32 * 0.006);
            assert!(h <= last + 1e-6);
            last = h;
        }
        // Clear of the stones and their moss, and inside the bed.
        for (su, sv, reach) in ISLANDS {
            assert!(CONE_UV.distance(Vec2::new(su, sv)) > reach + CONE_FOOT + 0.1);
        }
        const { assert!(CONE_UV.x - CONE_FOOT > EDGE && CONE_UV.y + CONE_FOOT < GARDEN_V - EDGE) };
    }

    /// Each clump of susuki stands on dry ground behind the pond's rim stones, clear of the
    /// shrubs, trees, lantern, basin, pavilion, shishi-odoshi and path, and the seat is on land.
    #[test]
    fn the_susuki_stand_clear() {
        let bed = graded_bed();
        let (basin, _) = crate::pond::basin(&bed).unwrap();
        let mut things: Vec<(Vec2, f32, &str)> = Vec::new();
        for k in crate::scenery::karikomi_spots(&bed) {
            things.push((k.0.xz(), k.2, "shrub"));
        }
        for t in crate::trees::layout(&bed) {
            things.push((t.base.xz(), 0.3, "sakura"));
        }
        for s in crate::pond::path_stones(&bed) {
            things.push((s.0, s.1, "path stone"));
        }
        things.push((
            crate::pond::yukimi_spot(&bed).unwrap().xz(),
            0.35,
            "lantern",
        ));
        let basin_at = crate::pond::tsukubai_frame(&bed).unwrap().translation;
        things.push((basin_at.xz(), 0.4, "tsukubai"));
        things.push((
            crate::pond::azumaya_spot(&bed).unwrap().0.xz(),
            1.4,
            "azumaya",
        ));
        let shishi = crate::pond::shishi_frame(&bed).unwrap().0.translation;
        things.push((shishi.xz(), 0.4, "shishi-odoshi"));
        for c in clumps(&bed) {
            let rim = basin.edge_distance(c.at.x, c.at.z) - basin.margin * 0.55;
            assert!(rim > 0.2, "clump at {:?} is {rim:.2} m past the rim", c.at);
            for (p, r, what) in &things {
                let gap = p.distance(c.at.xz()) - r - 0.25 * c.scale;
                assert!(gap > 0.05, "clump at {:?} is on the {what} at {p:?}", c.at);
            }
        }
        let (eye, _) = moon_view(&bed);
        assert!(
            basin.edge_distance(eye.x, eye.z) > basin.margin,
            "the seat is in the pond"
        );
    }

    /// Writes the raked field round the cone as raw f32 heights (nu by nv, rows along v), for
    /// a hillshade check: `cargo test dump_cone -- --ignored`.
    /// No clump stands between another preset view and what it was framed for: nearer than its
    /// target (or 4.5 m) and within 40 degrees of its axis.
    #[test]
    fn the_susuki_keep_out_of_other_views() {
        let bed = graded_bed();
        for n in 1..=11 {
            let (eye, target) = crate::camera_preset(&bed, n);
            let look = (target - eye).normalize();
            let near = (0.9 * (target - eye).length()).min(4.5);
            for c in clumps(&bed) {
                let to = c.at + Vec3::Y * 0.7 * c.scale - eye;
                let off = look.angle_between(to.normalize()).to_degrees();
                assert!(
                    to.length() > near || off > 40.0,
                    "clump at {:?} is {:.1} m in front of camera {n}, {off:.0} degrees off its axis",
                    c.at,
                    to.length()
                );
            }
        }
    }

    #[test]
    #[ignore]
    fn dump_cone() {
        let mut f =
            Field::load(&crate::assets_dir().join("textures/karesansui_field.bin")).unwrap();
        raise_cone(&mut f);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../preview");
        std::fs::create_dir_all(&dir).unwrap();
        let bytes: Vec<u8> = f.h.iter().flat_map(|h| h.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("field_{}x{}.f32", f.nu, f.nv)), bytes).unwrap();
    }

    #[test]
    #[ignore]
    fn tsukimi_scan() {
        let bed = graded_bed();
        let shape = Bed::shape();
        let (basin, water) = crate::pond::basin(&bed).unwrap();
        println!("water {water:.3}");
        for (u, v) in [
            (0.0, 0.0),
            (basin.len, 0.0),
            (0.0, basin.depth),
            (basin.len, basin.depth),
        ] {
            println!(
                "basin corner u{u} v{v}: {:?}",
                crate::pond::world(&basin, u, v, water)
            );
        }
        println!("basin {:?}", basin);
        println!("yukimi {:?}", crate::pond::yukimi_spot(&bed));
        println!(
            "tsukubai {:?}",
            crate::pond::tsukubai_frame(&bed).map(|t| t.translation)
        );
        println!("azumaya {:?}", crate::pond::azumaya_spot(&bed));
        println!(
            "shishi {:?}",
            crate::pond::shishi_frame(&bed).map(|t| t.0.translation)
        );
        for s in crate::pond::path_stones(&bed) {
            println!("path stone {:?}", s);
        }
        for p in crate::trees::layout(&bed) {
            println!("tree {:?} toward {:?} scale {}", p.base, p.toward, p.scale);
        }
        for x in [0.0f32, 4.0, 6.0, 8.0, 10.0, 14.6, 17.0, 20.0, 24.0] {
            println!(
                "x {x}: center_z {:.2} half {:.2}",
                shape.center_z(x),
                shape.half_width(x)
            );
        }
        for n in [0.0, 1.0] {
            println!("moon {n}: {:?}", crate::moon::direction(n));
        }
        for n in 1..=12 {
            println!("cam {n}: {:?}", crate::camera_preset(&bed, n));
        }
        println!(
            "garden (0,0) {:?} (5,2.6) {:?}",
            crate::scenery::garden_xz(0.0, 0.0),
            crate::scenery::garden_xz(5.0, 2.6)
        );
        println!("lanterns {:?}", crate::scenery::lantern_flames(&bed));
        println!("bed {} x {}", bed.length(), bed.width());
        let (eye, target) = moon_view(&bed);
        let noise = crate::trees::land_noise();
        println!(
            "moon view eye {eye:?} target {target:?} ground {:.2}",
            crate::trees::ground_at(&bed, &noise, eye.x, eye.z)
        );
        println!(
            "karikomi {:?}",
            crate::scenery::karikomi_spots(&bed)
                .iter()
                .map(|k| (k.0.xz(), k.2, k.3))
                .collect::<Vec<_>>()
        );
        println!(
            "maples {:?}",
            crate::scenery::maple_spots(&bed)
                .iter()
                .map(|k| k.0.xz())
                .collect::<Vec<_>>()
        );
        println!("pine {:?}", crate::scenery::pine_spot(&bed));
        for g in crate::scenery::bamboo_groves(&bed) {
            println!("bamboo {:?}", g.1);
        }
        let water = crate::pond::pond_water(&bed).unwrap();
        // A grid of ground heights and pond coverage around the pond, for placing the clumps.
        for j in 0..12 {
            let z = 6.0 + j as f32 * 0.5;
            let row: Vec<String> = (0..14)
                .map(|i| {
                    let x = 2.5 + i as f32 * 0.5;
                    let w = if water.covers(x, z, 0.0) { "~" } else { " " };
                    format!("{w}{:.2}", crate::trees::ground_at(&bed, &noise, x, z))
                })
                .collect();
            println!("z {z:4.1}: {}", row.join(" "));
        }
    }
}
