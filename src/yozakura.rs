//! Yozakura: a few of the sakura lit from below after dark, as Kyoto lights its cherries for the
//! spring night viewings (Maruyama Park's weeping cherry under LED floodlights and bonfire
//! baskets; Daigo-ji, Hirano Shrine, Nijo Castle).
//!
//! It follows how a lightly foliaged, flowering tree is uplit (Kichler's and CAST's guides): a
//! small fixture close to the trunk, aimed up through the limbs into the crown, a medium beam,
//! and one more from a second side where the tree is seen from two. The heart of the crown and
//! the undersides of the blossom take the light; the crown's edges, its top and the ground around
//! it are left to the night, so the tree glows against the dark. The light is warm white, about 3000 K (the color Panasonic tested against 5000 K for its
//! cherry-avenue light-ups), so the blossom goes pale gold-pink against the blue night and stays
//! cooler than the candles in the stone lanterns.
//!
//! The fixtures are real objects: a dark bronze bullet on a ground stake with a glare cowl, half
//! hidden in the grass. The lights come up with the evening, as the light-ups start at dusk, and
//! stay on through the night. They cast no shadows: the crown's own bent normals already give the
//! glow its falloff, and a spot shadow map would redraw the whole tree and the meadow for each
//! fixture. `docs/research/2026-12-16-yozakura-and-tsukimi.md` has the sources and the costs.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::bed::{Bed, smoothstep};

/// Which trees are lit (indices into `trees::layout`), and for each fixture: the side of the
/// trunk it stands on (turns about the trunk from the side facing the water), its distance from
/// the trunk, m, and its share of the tree's light.
struct Lit {
    tree: usize,
    fixtures: &'static [(f32, f32, f32)],
}

const LIT: [Lit; 4] = [
    // The lone tree past the bridge, seen from the dry garden and from downstream: the feature,
    // lit from two sides as Maruyama's weeping cherry is.
    Lit {
        tree: 8,
        fixtures: &[(0.05, 0.45, 0.6), (0.42, 0.55, 0.4)],
    },
    // A pair across the channel at the head of the alley, which the river's views look up to.
    Lit {
        tree: 6,
        fixtures: &[(0.0, 0.4, 1.0)],
    },
    Lit {
        tree: 7,
        fixtures: &[(-0.08, 0.4, 1.0)],
    },
    // The tree between the pond and the river, lit from the pond side so the pond sees it glow.
    Lit {
        tree: 4,
        fixtures: &[(0.5, 0.45, 1.0)],
    },
];

/// A lit tree's light, lumens, at full dark. The garden is lit day-for-night (`moon.rs`): the
/// candles burn at 10,000 lm against a real candle's 12, so the fixtures are scaled the same way
/// from the 150 to 250 lm a tree this size gets in a residential guide, and set by eye against
/// the candles and the moon: at 320,000 the lowest limbs clipped to white under the night grade,
/// and 180,000 keeps the blossom's pink in them.
const TREE_LUMENS: f32 = 180_000.0;
/// The most a tree's light may light a white card 3 m off, about the middle of its crown,
/// stops over middle gray (`highlight.rs`). At night's exposure 180,000 lumens put that card at
/// +7.7 and the nearest blossom clipped to white in patches. Held to +6.4 (a first try) the
/// blossom nearest each fixture, a meter or two off, still streaked white at camera 4; at about
/// +5.9 it keeps more of its pink. At dusk the light sits far under this and is untouched, and
/// in winter, when the exposure closes a stop over the snow, the crowns stay as bright on screen.
const TREE_CEILING: f32 = 6.0;
const TREE_CARD_M: f32 = 3.0;
/// The beam: full inside the inner angle, falling to nothing at the outer one (half-angles).
const BEAM: (f32, f32) = (0.32, 0.72);
/// How far the light reaches, m: past the top of the crown and no further, so it touches few
/// clusters.
const RANGE: f32 = 5.5;
/// Warm white, about 3000 K.
const WARM: Color = Color::srgb(1.0, 0.76, 0.52);
/// The lens's glow at full output, seen only from inside the beam: locked to the display at
/// +4.5 stops over middle gray (`highlight.rs`), as bright as a candle's core by day. It was an
/// emissive of 30 000, 17 stops over at any exposure, a white disc with a bloom round it.
const LENS: crate::highlight::Emitter = crate::highlight::Emitter {
    stops: 4.5,
    weight: 0.0,
    ceiling: 5.5,
};

#[derive(Component)]
pub struct Uplight {
    share: f32,
}

#[derive(Resource)]
pub struct LensMaterial(Handle<StandardMaterial>);

/// Where the crown's heart is, in the model's own frame (meters, before the tree's scale): the
/// middle of the blossom mass of each variant, from the bounds in `assets/models/sakura_*/stats.json`.
const CROWN: [Vec3; 2] = [Vec3::new(0.9, 3.4, 1.2), Vec3::new(-0.2, 3.8, 0.0)];

/// Each fixture: where it stands on the ground, where it aims, and its share of the light.
pub fn fixtures(bed: &Bed) -> Vec<(Vec3, Vec3, f32)> {
    let noise = crate::trees::land_noise();
    let trees = crate::trees::layout(bed);
    let mut out = Vec::new();
    for lit in &LIT {
        let Some(p) = trees.get(lit.tree) else {
            continue;
        };
        let crown = p.base + p.rotation() * (CROWN[p.variant] * p.scale);
        let toward = Vec3::new(p.toward.x, 0.0, p.toward.y);
        for &(turn, dist, share) in lit.fixtures {
            let dir = Quat::from_rotation_y(turn * std::f32::consts::TAU) * toward;
            let xz = p.base.xz() + dir.xz() * dist;
            let y = crate::trees::ground_at(bed, &noise, xz.x, xz.y);
            out.push((Vec3::new(xz.x, y, xz.y), crown, share));
        }
    }
    out
}

pub fn spawn_uplights(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
) {
    let bronze = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.09, 0.07),
        metallic: 0.7,
        perceptual_roughness: 0.5,
        ..default()
    });
    let lens = materials.add(StandardMaterial {
        base_color: Color::srgb(0.9, 0.85, 0.75),
        emissive: LinearRgba::BLACK,
        perceptual_roughness: 0.2,
        ..default()
    });
    // A bullet uplight: a 7 cm body, a cowl past the lens against glare, a knuckle and a stake.
    let body = meshes.add(Cylinder::new(0.034, 0.11));
    let cowl = meshes.add(Extrusion::new(Annulus::new(0.031, 0.036), 0.06));
    let glass = meshes.add(Circle::new(0.03));
    let knuckle = meshes.add(Sphere::new(0.016));
    let stake = meshes.add(Cylinder::new(0.007, 0.16));
    for (at, aim, share) in fixtures(bed) {
        // The head sits a hand above the ground, tilted toward the crown.
        let head = at + Vec3::Y * 0.09;
        let axis = (aim - head).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Y, axis);
        commands.spawn((
            Mesh3d(stake.clone()),
            MeshMaterial3d(bronze.clone()),
            Transform::from_translation(at),
            NotShadowCaster,
            crate::reflect::unreflected(),
            Name::new("uplight stake"),
        ));
        commands
            .spawn((
                Transform::from_translation(head).with_rotation(turn),
                Visibility::default(),
                Name::new("sakura uplight"),
            ))
            .with_children(|f| {
                f.spawn((
                    Mesh3d(knuckle.clone()),
                    MeshMaterial3d(bronze.clone()),
                    Transform::from_xyz(0.0, -0.01, 0.0),
                    NotShadowCaster,
                    // Too small to see in the pond: kept out of the mirror's draw.
                    crate::reflect::unreflected(),
                ));
                f.spawn((
                    Mesh3d(body.clone()),
                    MeshMaterial3d(bronze.clone()),
                    Transform::from_xyz(0.0, 0.055, 0.0),
                    NotShadowCaster,
                    // Too small to see in the pond: kept out of the mirror's draw.
                    crate::reflect::unreflected(),
                ));
                // Extrusions run along +Z; stand the cowl along the barrel.
                f.spawn((
                    Mesh3d(cowl.clone()),
                    MeshMaterial3d(bronze.clone()),
                    Transform::from_xyz(0.0, 0.14, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                    // Too small to see in the pond: kept out of the mirror's draw.
                    crate::reflect::unreflected(),
                ));
                f.spawn((
                    Mesh3d(glass.clone()),
                    MeshMaterial3d(lens.clone()),
                    Transform::from_xyz(0.0, 0.111, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                    // Too small to see in the pond: kept out of the mirror's draw.
                    crate::reflect::unreflected(),
                ));
                // The light leaves the lens along the barrel; a spot shines down its -Z.
                f.spawn((
                    SpotLight {
                        color: WARM,
                        intensity: 0.0,
                        range: RANGE,
                        radius: 0.03,
                        shadow_maps_enabled: false,
                        inner_angle: BEAM.0,
                        outer_angle: BEAM.1,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.12, 0.0).looking_to(Vec3::Y, Vec3::Z),
                    Uplight { share },
                    Name::new("sakura uplight beam"),
                ));
            });
    }
    commands.insert_resource(LensMaterial(lens));
}

/// The light-ups start as the sun goes and run through the night.
pub fn evening(dusk: f32) -> f32 {
    smoothstep(0.55, 0.95, dusk)
}

pub fn light_sakura(
    settings: Res<crate::panel::Settings>,
    lens: Option<Res<LensMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut lights: Query<(&Uplight, &mut SpotLight)>,
    exposure: Query<&bevy::camera::Exposure, With<crate::MainCamera>>,
    mut last: Local<Option<(f32, f32)>>,
) {
    let on = evening(settings.dusk);
    let ev = crate::highlight::camera_ev(&exposure);
    if *last == Some((on, ev)) {
        return;
    }
    *last = Some((on, ev));
    for (u, mut light) in &mut lights {
        light.intensity = crate::highlight::capped_lumens(
            TREE_LUMENS * u.share * on,
            TREE_CARD_M,
            TREE_CEILING,
            ev,
        );
    }
    if let Some(mut m) = lens.and_then(|l| materials.get_mut(&l.0)) {
        m.emissive = WARM.to_linear() * (LENS.display(ev) * on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fixture stands clear of its trunk and aims up into the crown.
    #[test]
    fn fixtures_aim_into_the_crowns() {
        let bed = crate::tsukimi::tests::graded_bed();
        let all = fixtures(&bed);
        assert_eq!(
            all.len(),
            LIT.iter().map(|l| l.fixtures.len()).sum::<usize>()
        );
        for (at, aim, share) in all {
            let up = aim - at;
            assert!(up.y > 0.8, "crown only {:.2} m above the fixture", up.y);
            let tilt = up.normalize().y.acos().to_degrees();
            assert!(tilt < 55.0, "fixture tilted {tilt:.0} degrees");
            assert!(share > 0.0 && share <= 1.0);
        }
    }
}
