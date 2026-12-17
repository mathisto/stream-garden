//! Relief mapping on the near trees' bark and the azumaya's thatch, from measured height maps
//! (`tools/relief_maps.py`): Bevy's own steep-parallax march with a binary search
//! (`ParallaxMappingMethod::Relief`), so the furrows shift with the eye and ridges hide what is
//! behind them. This is step 1 of docs/research/2026-12-14-surface-depth.md, to measure how much
//! of the flat look a stock march fixes. It adds no self-shadowing and leaves the outline and the
//! depth buffer as they are. The panel's "Surface relief" box (`Settings::relief`) and
//! `--no-relief` turn it off.

use bevy::{
    gltf::GltfMaterialName,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    pbr::ParallaxMappingMethod,
    prelude::*,
};
use std::collections::HashSet;

use crate::trees::SwayMaterial;

/// A surface to relief-map.
struct Surface {
    /// The glTF material's name.
    material: &'static str,
    /// A piece of the model's path: several models share one material name, and the far trees
    /// keep theirs flat.
    model: &'static str,
    /// The depth map (white deep), under `assets/`.
    map: &'static str,
    /// Meters of surface one UV unit covers (`tools/relief_maps.py` prints them).
    meters_per_uv: f32,
    /// Depth from the highest ridge to the deepest furrow, meters.
    relief: f32,
}

/// Bark relief is a guess from photographs of the trees, to be judged in shots: old cherry bark
/// has shallow horizontal lenticels and coarse cracks near the base; the maples' smooth gray bark
/// almost none; a black pine's plates stand 2 to 4 cm proud.
const SURFACES: [Surface; 6] = [
    Surface {
        material: "SakuraBark",
        model: "sakura_a/",
        map: "textures/relief_sakura_bark.png",
        meters_per_uv: 1.6,
        relief: 0.015,
    },
    Surface {
        material: "SakuraBark",
        model: "sakura_b/",
        map: "textures/relief_sakura_bark.png",
        meters_per_uv: 1.6,
        relief: 0.015,
    },
    Surface {
        material: "SakuraBark",
        model: "maple_a/",
        map: "textures/relief_hackberry_bark.png",
        meters_per_uv: 1.89,
        relief: 0.006,
    },
    Surface {
        material: "SakuraBark",
        model: "maple_b/",
        map: "textures/relief_hackberry_bark.png",
        meters_per_uv: 1.89,
        relief: 0.006,
    },
    Surface {
        material: "PineBark",
        model: "pine/",
        map: "textures/relief_pine_bark.png",
        meters_per_uv: 1.0,
        relief: 0.03,
    },
    Surface {
        material: "Thatch",
        model: "azumaya/",
        map: "textures/relief_thatch.png",
        meters_per_uv: THATCH_METERS_PER_UV,
        relief: 0.04,
    },
];

/// The roof atlas's scale, measured by `tools/relief_maps.py` on `azumaya.glb`.
const THATCH_METERS_PER_UV: f32 = 6.77;

/// Steep-parallax layers at grazing angles (Bevy blends toward fewer facing the surface).
const LAYERS: f32 = 24.0;

/// A material relief mapping was given to.
struct Applied {
    id: AssetId<StandardMaterial>,
    /// Its base color texture, which identifies its swaying copies.
    color: Option<AssetId<Image>>,
    depth: Handle<Image>,
    /// Its depth scale at a gain of 1.
    scale: f32,
}

/// Every material relief mapping was given to.
#[derive(Resource, Default)]
pub struct Relief {
    applied: Vec<Applied>,
    seen: HashSet<AssetId<StandardMaterial>>,
    /// The switch and the depth gain as last applied.
    was: Option<(bool, f32)>,
}

fn depth_settings(s: &mut ImageLoaderSettings) {
    s.is_srgb = false;
    s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
}

fn set(m: &mut StandardMaterial, depth: Option<&Handle<Image>>, scale: f32) {
    m.depth_map = depth.cloned();
    m.parallax_depth_scale = scale;
    m.parallax_mapping_method = ParallaxMappingMethod::Relief { max_steps: 5 };
    m.max_parallax_layer_count = LAYERS;
}

/// Gives each surface in `SURFACES` its depth map once its scene has spawned, before
/// `trees::sway_trees` copies the bark into its swaying material; and switches every one of them,
/// swaying copies included, when the panel turns relief on or off or changes its depth.
pub fn apply_relief(
    assets: Res<AssetServer>,
    settings: Res<crate::panel::Settings>,
    mut relief: ResMut<Relief>,
    found: Query<(
        &GltfMaterialName,
        &MeshMaterial3d<StandardMaterial>,
        &GlobalTransform,
    )>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mut sway_mats: ResMut<Assets<SwayMaterial>>,
) {
    let now = (settings.relief, settings.relief_gain);
    let (was_on, was_gain) = *relief.was.get_or_insert(now);
    for (name, mat, at) in &found {
        let id = mat.0.id();
        if relief.seen.contains(&id) {
            continue;
        }
        let Some(path) = assets.get_path(id) else {
            continue;
        };
        let path = path.to_string().replace('\\', "/");
        relief.seen.insert(id);
        let Some(s) = SURFACES
            .iter()
            .find(|s| s.material == name.0 && path.contains(s.model))
        else {
            continue;
        };
        let Some(mut m) = std_mats.get_mut(id) else {
            relief.seen.remove(&id);
            continue;
        };
        let depth = assets
            .load_builder()
            .with_settings(depth_settings)
            .load::<Image>(s.map);
        let scale = s.relief / s.meters_per_uv;
        let color = m.base_color_texture.as_ref().map(|h| h.id());
        set(&mut m, was_on.then_some(&depth), scale * was_gain);
        info!(
            "relief: {} of {} near {:.1}, depth scale {scale:.4}",
            s.material,
            s.model.trim_end_matches('/'),
            at.translation()
        );
        relief.applied.push(Applied {
            id,
            color,
            depth,
            scale,
        });
    }
    if now == (was_on, was_gain) {
        return;
    }
    relief.was = Some(now);
    let (on, gain) = now;
    for Applied {
        id,
        color,
        depth,
        scale,
    } in &relief.applied
    {
        if let Some(mut m) = std_mats.get_mut(*id) {
            set(&mut m, on.then_some(depth), *scale * gain);
        }
        // The swaying copies carry no link back; their base color texture identifies them.
        let copies: Vec<_> = sway_mats
            .iter()
            .filter(|(_, sm)| {
                color.is_some() && sm.base.base_color_texture.as_ref().map(|h| h.id()) == *color
            })
            .map(|(sid, _)| sid)
            .collect();
        for sid in copies {
            if let Some(mut sm) = sway_mats.get_mut(sid) {
                set(&mut sm.base, on.then_some(depth), *scale * gain);
            }
        }
    }
}
