//! The Season control: spring (the garden as it always was), autumn (koyo) and winter (snow),
//! from the panel's Season picker or `--season spring|autumn|winter`.
//!
//! Spring changes nothing: every material, mesh and sound is the garden's own. The other two
//! dress the garden from outside, through materials, never new geometry where a material can
//! do it:
//!
//! * Autumn swaps the trees' foliage atlases for the koyo ones (`tools/seasons_atlases.py`): the
//!   sakura's blossom for a thinner crown of red-orange leaves, the two momiji for a deeper
//!   crimson and a scarlet, the far hills' green maples for a mix of yellow, orange and red. The
//!   pine and the bamboo keep their green. The meadow grass and the ground under it go
//!   straw-gold, the susuki's clumps are this year's, green-gold under fresh plumes, and the
//!   azaleas and water lilies are out of flower. The falling petals become falling leaves, more
//!   of them, and leaves lie on the lawn, the gravel and the pond (`fallen.rs`).
//! * Winter lays snow on every upward face (`assets/shaders/snow.wesl`): the standard materials
//!   of the scenery get a snowy copy (`SnowMaterial`), the swaying trees a snowy copy of their
//!   sway material (`SnowSwayMaterial`), and the ground, the rocks, the gravel and the far
//!   ridges take it in their own shaders (the `*_seasons.wesl` copies). The sakura and maples
//!   stand bare, the grass lies under the snow, the lilies have died back, the dragonflies and
//!   fireflies are gone, and snow falls (`snowfall.rs`). The water stays liquid.
//!
//! The soundscape quiets with the season ([`quiet`]). The research is in
//! `docs/research/2026-12-16-seasons.md`.

use bevy::{
    asset::RenderAssetUsages,
    gltf::GltfMaterialName,
    image::{ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

use crate::audio::Layers;
use crate::bed::{Bed, smoothstep};
use crate::trees::{SwayMaterial, Swept};

/// The garden's season.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Season {
    /// Cherry-blossom time, the garden as it was built.
    #[default]
    Spring,
    /// Koyo: the maples at their peak.
    Autumn,
    /// Snow.
    Winter,
}

impl Season {
    pub const ALL: [Season; 3] = [Season::Spring, Season::Autumn, Season::Winter];

    pub fn label(self) -> &'static str {
        match self {
            Season::Spring => "Spring",
            Season::Autumn => "Autumn",
            Season::Winter => "Winter",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Season::Spring => "Cherry-blossom time: the sakura in flower and petals on the water.",
            Season::Autumn => {
                "Koyo: the maples at their peak, the cherries turned red-orange, straw-gold grass, and leaves falling, floating and lying on the gravel."
            }
            Season::Winter => {
                "Snow on the roofs, the lanterns, the stones and the pine, bare trees, falling flakes and a quiet garden. The water stays open."
            }
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "spring" => Some(Season::Spring),
            "autumn" | "fall" => Some(Season::Autumn),
            "winter" => Some(Season::Winter),
            _ => None,
        }
    }

    /// How many petals (in autumn, leaves) fall, as a multiple of the Petals setting: a leaf
    /// fall is heavier than a petal fall, and nothing falls from bare trees.
    pub fn petal_share(self) -> f32 {
        match self {
            Season::Spring => 1.0,
            Season::Autumn => 2.5,
            Season::Winter => 0.0,
        }
    }
}

/// The soundscape in this season: winter silences the frogs, the crickets and the bush warbler
/// and leaves the owl and the wind (half of it, in bare trees); autumn keeps a third of the
/// birds (the warbler calls but no longer sings) and a few frogs, and the crickets, whose season
/// it is.
pub fn quiet(season: Season, mut l: Layers) -> Layers {
    match season {
        Season::Spring => {}
        Season::Autumn => {
            l.birds *= 0.35;
            l.frogs *= 0.3;
        }
        Season::Winter => {
            l.birds = 0.0;
            l.frogs = 0.0;
            l.crickets = 0.0;
            l.wind *= 0.55;
        }
    }
    l
}

/// What every seasonal shader reads (`assets/shaders/snow.wesl`, `Season`).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct SeasonUniform {
    /// x: snow cover, y: autumn, z: the far ridges' thin snow, w: seconds.
    pub look: Vec4,
    /// The snow mask's box: world x0, z0, then 1 / its size along x and z.
    pub mask: Vec4,
    /// Four shelters, two vectors each: (x, z, half size, underside height), (cos, -sin of the
    /// yaw, depth below the underside it shelters, positive square and negative round, soft edge).
    pub shelter: [Vec4; 8],
}

/// The season as the shaders see it, and the snow mask.
#[derive(Resource)]
pub struct SeasonState {
    pub uniform: SeasonUniform,
    pub mask: Handle<Image>,
}

/// A standard material with snow on it; and the same over the trees' sway material.
pub type SnowMaterial = ExtendedMaterial<StandardMaterial, SnowExt>;
pub type SnowSwayMaterial = ExtendedMaterial<SwayMaterial, SnowExt>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct SnowExt {
    #[uniform(120)]
    pub season: SeasonUniform,
    /// x: how far green blades turn straw (autumn grass, winter susuki), y: how far straw turns
    /// green-gold (the susuki's dry leaves in autumn, this year's growth).
    #[uniform(121)]
    pub regrade: Vec4,
}

impl MaterialExtension for SnowExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/snow_std.wesl".into()
    }
}

/// Keeps a mesh out of the snow (it has its own winter, or none).
#[derive(Component)]
pub struct NoSnow;

/// A mesh dressed for the season, and the material it had.
#[derive(Component)]
struct Dressed(Handle<StandardMaterial>);
#[derive(Component)]
struct DressedSway(Handle<SwayMaterial>);

/// A mesh hidden for the season, and the visibility it had.
#[derive(Component)]
struct OutOfSeason(Visibility);

pub struct SeasonPlugin;

impl Plugin for SeasonPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MaterialPlugin::<SnowMaterial>::default(),
            MaterialPlugin::<SnowSwayMaterial>::default(),
            crate::snowfall::SnowfallPlugin,
            crate::tour::TourPlugin,
        ))
        .init_resource::<Copies>()
        .add_systems(Startup, init_state)
        .add_systems(
            Update,
            (
                (update_uniform, push_uniforms).chain(),
                dress.after(crate::trees::sway_trees),
                sync_sway.after(crate::trees::brush_foliage),
                foliage,
                out_of_season,
                petals,
                crate::fallen::spawn_fallen,
                crate::fallen::show_fallen,
                quiet_creatures
                    .after(crate::fireflies::drift)
                    .after(crate::dragonflies::follow),
            ),
        );
    }
}

/// Snow mask spacing (m) and how far past the strip it reaches.
const MASK_STEP: f32 = 0.0625;
const MASK_MARGIN: f32 = 8.0;

/// Where snow may lie on the ground: 0 in the river's channel and the koi pond, 1 elsewhere.
/// The channel's water reaches about its half width; the cut bank above takes snow.
pub fn snow_mask(bed: &Bed) -> (Vec<u8>, UVec2, Vec4) {
    let noise = crate::trees::land_noise();
    let (x0, z0) = (-MASK_MARGIN, -MASK_MARGIN);
    let nx = ((bed.length() + 2.0 * MASK_MARGIN) / MASK_STEP) as usize;
    let nz = ((bed.width() + 2.0 * MASK_MARGIN) / MASK_STEP) as usize;
    let mut px = Vec::with_capacity(nx * nz);
    for k in 0..nz {
        for i in 0..nx {
            let x = x0 + (i as f32 + 0.5) * MASK_STEP;
            let z = z0 + (k as f32 + 0.5) * MASK_STEP;
            let mut keep = 1.0;
            if (0.0..bed.length()).contains(&x) && (0.0..bed.width()).contains(&z) {
                let c = ((z / bed.dx) as usize).min(bed.nz - 1) * bed.nx
                    + ((x / bed.dx) as usize).min(bed.nx - 1);
                keep = smoothstep(1.02, 1.2, bed.across[c]);
            }
            let g = crate::trees::ground_at(bed, &noise, x, z);
            if crate::pond::still_water(bed, x, z, g - 0.01).is_some() {
                keep = 0.0;
            }
            px.push((keep * 255.0).round() as u8);
        }
    }
    let size = Vec2::new(nx as f32, nz as f32) * MASK_STEP;
    (
        px,
        UVec2::new(nx as u32, nz as u32),
        Vec4::new(x0, z0, 1.0 / size.x, 1.0 / size.y),
    )
}

/// The roofs and caps snow does not get under: the three lanterns' caps over their fireboxes and
/// the azumaya's thatch over its floor and benches.
pub fn shelters(bed: &Bed) -> [Vec4; 8] {
    let mut out = [Vec4::ZERO; 8];
    let flames = crate::scenery::lantern_flames(bed);
    let n = flames.len();
    for (k, f) in flames.iter().enumerate().take(3) {
        // The last is the snow-viewing lantern, whose cap spreads wider.
        let yukimi = crate::pond::yukimi_spot(bed).is_some() && k + 1 == n;
        // The cap keeps the firebox and the stone just under it dry, down to about the light's
        // foot; the ground around the lantern takes snow.
        let (half, above, depth) = if yukimi {
            (0.42, 0.1, 0.32)
        } else {
            (0.3, 0.16, 0.4)
        };
        out[k * 2] = Vec4::new(f.x, f.z, half, f.y + above);
        out[k * 2 + 1] = Vec4::new(1.0, 0.0, -depth, 0.08);
    }
    if let Some((at, yaw)) = crate::pond::azumaya_spot(bed) {
        // The thatch's eave is 1.99 m over the model's base, which sits 8 cm into the ground; its
        // square reaches 1.86 m from the center.
        out[6] = Vec4::new(at.x, at.z, 1.8, at.y - 0.08 + 1.95);
        // The floor and the ground under the eaves stay dry, down past the footings.
        out[7] = Vec4::new(yaw.cos(), -yaw.sin(), 2.6, 0.35);
    }
    out
}

fn init_state(mut commands: Commands, river: Res<crate::River>, mut images: ResMut<Assets<Image>>) {
    let (px, size, mask_box) = snow_mask(&river.bed);
    let mut img = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        px,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    commands.insert_resource(SeasonState {
        uniform: SeasonUniform {
            look: Vec4::ZERO,
            mask: mask_box,
            shelter: shelters(&river.bed),
        },
        mask: images.add(img),
    });
}

/// Snow cover in winter, and the far ridges' dusting.
const SNOW: f32 = 1.0;
const RIDGE_SNOW: f32 = 0.55;

fn update_uniform(settings: Res<crate::panel::Settings>, state: Option<ResMut<SeasonState>>) {
    let Some(mut state) = state else { return };
    let (snow, autumn, ridge) = match settings.season {
        Season::Spring => (0.0, 0.0, 0.0),
        Season::Autumn => (0.0, 1.0, 0.0),
        Season::Winter => (SNOW, 0.0, RIDGE_SNOW),
    };
    // Only the season's own values: a clock would mark every material changed each frame.
    let look = Vec4::new(snow, autumn, ridge, 0.0);
    if state.uniform.look != look {
        state.uniform.look = look;
    }
}

/// Hands the season to every material that reads it, whenever it changes or a new material
/// appears (rocks painted later, the ground once it is mossed).
#[allow(clippy::too_many_arguments)]
fn push_uniforms(
    state: Option<Res<SeasonState>>,
    mut ground: ResMut<Assets<crate::render::GroundMaterial>>,
    mut rock: ResMut<Assets<crate::render::RockMaterial>>,
    mut gravel: ResMut<Assets<crate::gravel::GravelMaterial>>,
    mut ridge: ResMut<Assets<crate::backdrop::RidgeMaterial>>,
    mut snow: ResMut<Assets<SnowMaterial>>,
    mut snow_sway: ResMut<Assets<SnowSwayMaterial>>,
) {
    let Some(state) = state else { return };
    let u = state.uniform;
    macro_rules! push {
        ($assets:expr, $field:ident) => {{
            let stale: Vec<_> = $assets
                .iter()
                .filter(|(_, m)| m.extension.$field != u)
                .map(|(id, _)| id)
                .collect();
            for id in stale {
                if let Some(mut m) = $assets.get_mut(id) {
                    m.extension.$field = u;
                }
            }
        }};
    }
    push!(rock, season);
    push!(gravel, season);
    push!(ridge, season);
    push!(snow, season);
    push!(snow_sway, season);
    let stale: Vec<_> = ground
        .iter()
        .filter(|(_, m)| m.extension.season != u || m.extension.snow_mask.is_none())
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut m) = ground.get_mut(id) {
            m.extension.season = u;
            m.extension.snow_mask = Some(state.mask.clone());
        }
    }
}

/// What a mesh is, for dressing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Grass,
    SusukiLeaves,
    SusukiPlumes,
    Other,
}

fn kind(name: Option<&Name>) -> Kind {
    match name.map(|n| n.as_str()) {
        Some("grass" | "grass, far") => Kind::Grass,
        Some("susuki leaves") => Kind::SusukiLeaves,
        Some("susuki plumes") => Kind::SusukiPlumes,
        _ => Kind::Other,
    }
}

/// The dressed copies made so far, by the original material and the season.
#[derive(Resource, Default)]
struct Copies {
    std: HashMap<(AssetId<StandardMaterial>, Season), Handle<SnowMaterial>>,
    sway: HashMap<(AssetId<SwayMaterial>, Season), Handle<SnowSwayMaterial>>,
    /// Each sway copy's original, so the breeze and the walker reach the copy too.
    sway_of: HashMap<AssetId<SwayMaterial>, Vec<AssetId<SnowSwayMaterial>>>,
}

/// Whether a standard material can take snow: lit, opaque or cut out, and not glowing (the
/// candles' flames and halos, the moon, the uplights).
fn snowable(m: &StandardMaterial) -> bool {
    let glow = m.emissive.to_f32_array()[..3].iter().any(|c| *c > 0.0);
    !m.unlit
        && !glow
        && matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_))
}

/// The regrade a swaying mesh of this kind takes in this season (`SnowExt::regrade`).
fn regrade(kind: Kind, season: Season) -> Vec4 {
    match (kind, season) {
        (Kind::Grass, Season::Autumn) => Vec4::new(1.0, 0.0, 0.0, 0.0),
        (Kind::SusukiLeaves, Season::Autumn) => Vec4::new(0.0, 0.5, 0.0, 0.0),
        (Kind::SusukiLeaves, Season::Winter) => Vec4::new(1.0, 0.0, 0.0, 0.0),
        _ => Vec4::ZERO,
    }
}

type StdMesh<'a> = (
    Entity,
    &'a MeshMaterial3d<StandardMaterial>,
    Option<&'a GltfMaterialName>,
    Option<&'a Name>,
);
type SwayMesh<'a> = (Entity, &'a MeshMaterial3d<SwayMaterial>, Option<&'a Name>);
type Undressed = (
    With<Swept>,
    Without<NoSnow>,
    Without<crate::render::RockEntity>,
    Without<crate::render::StillWater>,
    Without<crate::render::Mossy>,
    Without<crate::render::GroundSurface>,
    Without<crate::dragonflies::Dragonfly>,
);

/// Moves meshes onto their season's material and back: in winter every snowable standard
/// material and every swaying material but the grass's; in autumn the grass and the susuki,
/// regraded. Spring puts every mesh back on the material it came with.
#[allow(clippy::too_many_arguments)]
fn dress(
    mut commands: Commands,
    settings: Res<crate::panel::Settings>,
    state: Option<Res<SeasonState>>,
    assets: Res<AssetServer>,
    std_mats: Res<Assets<StandardMaterial>>,
    sway_mats: Res<Assets<SwayMaterial>>,
    mut snow_mats: ResMut<Assets<SnowMaterial>>,
    mut snow_sway_mats: ResMut<Assets<SnowSwayMaterial>>,
    mut copies: ResMut<Copies>,
    plain: Query<StdMesh, Undressed>,
    swaying: Query<SwayMesh, (With<Swept>, Without<NoSnow>)>,
    dressed: Query<(Entity, &Dressed)>,
    dressed_sway: Query<(Entity, &DressedSway)>,
    mut was: Local<Option<Season>>,
) {
    let Some(state) = state else { return };
    let season = settings.season;
    let changed = *was != Some(season);
    *was = Some(season);
    if changed {
        // Undress everything; the passes below dress what this season wants.
        for (e, d) in &dressed {
            commands
                .entity(e)
                .remove::<(Dressed, MeshMaterial3d<SnowMaterial>)>()
                .try_insert(MeshMaterial3d(d.0.clone()));
        }
        for (e, d) in &dressed_sway {
            commands
                .entity(e)
                .remove::<(DressedSway, MeshMaterial3d<SnowSwayMaterial>)>()
                .try_insert(MeshMaterial3d(d.0.clone()));
        }
        // Next frame the undressed meshes show up in the queries below again.
        return;
    }
    let u = state.uniform;
    if season == Season::Winter {
        for (e, mat, gltf, name) in &plain {
            let Some(base) = std_mats.get(&mat.0) else {
                continue;
            };
            if !snowable(base) {
                commands.entity(e).try_insert(NoSnow);
                continue;
            }
            // The dragonflies are long gone; their parts stay as they are. Water, wherever it
            // stands or pours, stays open.
            let path = assets
                .get_path(mat.0.id())
                .map(|p| p.to_string())
                .unwrap_or_default();
            let wet = name.is_some_and(|n| {
                ["water", "stream", "ripple", "droplet", "pour", "jet"]
                    .iter()
                    .any(|w| n.as_str().contains(w))
            });
            if wet || path.contains("dragonfly") || gltf.is_some_and(|n| n.0 == "ShrubFlowers") {
                commands.entity(e).try_insert(NoSnow);
                continue;
            }
            let copy = copies
                .std
                .entry((mat.0.id(), season))
                .or_insert_with(|| {
                    snow_mats.add(ExtendedMaterial {
                        base: base.clone(),
                        extension: SnowExt {
                            season: u,
                            regrade: Vec4::ZERO,
                        },
                    })
                })
                .clone();
            commands
                .entity(e)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .try_insert((MeshMaterial3d(copy), Dressed(mat.0.clone())));
        }
    }
    for (e, mat, name) in &swaying {
        let k = kind(name);
        let wanted = match season {
            Season::Spring => false,
            Season::Autumn => matches!(k, Kind::Grass | Kind::SusukiLeaves | Kind::SusukiPlumes),
            // The grass is under the snow (`out_of_season` hides it).
            Season::Winter => k != Kind::Grass,
        };
        if !wanted {
            continue;
        }
        let Some(base) = sway_mats.get(&mat.0) else {
            continue;
        };
        let id = mat.0.id();
        let copy = copies
            .sway
            .entry((id, season))
            .or_insert_with(|| {
                let mut base = base.clone();
                if k == Kind::SusukiPlumes {
                    // This year's plumes open with a rosy cast before they bleach silver; in
                    // winter they are last year's, gray-buff.
                    base.base.base_color = match season {
                        Season::Autumn => Color::linear_rgb(1.0, 0.86, 0.82),
                        _ => Color::linear_rgb(0.86, 0.84, 0.8),
                    };
                }
                snow_sway_mats.add(ExtendedMaterial {
                    base,
                    extension: SnowExt {
                        season: u,
                        regrade: regrade(k, season),
                    },
                })
            })
            .clone();
        let list = copies.sway_of.entry(id).or_default();
        if !list.contains(&copy.id()) {
            list.push(copy.id());
        }
        commands
            .entity(e)
            .remove::<MeshMaterial3d<SwayMaterial>>()
            .try_insert((MeshMaterial3d(copy), DressedSway(mat.0.clone())));
    }
}

/// Carries the breeze and the walker's brush from each sway material to its dressed copies.
fn sync_sway(
    mut events: MessageReader<AssetEvent<SwayMaterial>>,
    copies: Res<Copies>,
    sway_mats: Res<Assets<SwayMaterial>>,
    mut snow_sway_mats: ResMut<Assets<SnowSwayMaterial>>,
) {
    for ev in events.read() {
        let AssetEvent::Modified { id } = ev else {
            continue;
        };
        let (Some(list), Some(src)) = (copies.sway_of.get(id), sway_mats.get(*id)) else {
            continue;
        };
        for c in list {
            if let Some(mut m) = snow_sway_mats.get_mut(*c) {
                m.base.extension = src.extension.clone();
            }
        }
    }
}

/// Which foliage atlas a tree's crown takes in autumn, by the model its texture came from.
fn koyo_atlas(path: &str) -> Option<&'static str> {
    if path.contains("sakura") {
        Some("textures/koyo_sakura.png")
    } else if path.contains("maple_green") || path.contains("green_far") {
        Some("textures/koyo_maple_mixed.png")
    } else if path.contains("maple_b") {
        Some("textures/koyo_maple_scarlet.png")
    } else if path.contains("maple") {
        Some("textures/koyo_maple_crimson.png")
    } else {
        None
    }
}

/// A crown's own atlas and its autumn one.
type Atlases = (Handle<Image>, Handle<Image>);

/// The crowns' atlases: each tree's own, and the koyo one it takes in autumn.
#[derive(Default)]
struct Crowns {
    /// Per sway material: its atlases, or None if it is not a crown.
    seen: HashMap<AssetId<SwayMaterial>, Option<Atlases>>,
}

/// Swaps the crowns' atlases in autumn and back.
fn foliage(
    settings: Res<crate::panel::Settings>,
    assets: Res<AssetServer>,
    names: Query<(&GltfMaterialName, &MeshMaterial3d<SwayMaterial>)>,
    mut sway_mats: ResMut<Assets<SwayMaterial>>,
    mut crowns: Local<Crowns>,
) {
    for (name, mat) in &names {
        let id = mat.0.id();
        if name.0 != "SakuraBlossom" || crowns.seen.contains_key(&id) {
            continue;
        }
        let Some(m) = sway_mats.get(id) else { continue };
        let own = m.base.base_color_texture.clone();
        let path = own
            .as_ref()
            .and_then(|t| assets.get_path(t.id()))
            .map(|p| p.to_string().replace('\\', "/"))
            .unwrap_or_default();
        let entry = own.zip(koyo_atlas(&path).map(|a| assets.load(a)));
        crowns.seen.insert(id, entry);
    }
    let autumn = settings.season == Season::Autumn;
    for (id, entry) in &crowns.seen {
        let Some((own, koyo)) = entry else { continue };
        let want = if autumn { koyo } else { own };
        let now = sway_mats
            .get(*id)
            .and_then(|m| m.base.base_color_texture.as_ref().map(|t| t.id()));
        if now != Some(want.id())
            && let Some(mut m) = sway_mats.get_mut(*id)
        {
            m.base.base_color_texture = Some(want.clone());
        }
    }
}

type NewlyNamed = Or<(Added<GltfMaterialName>, Added<Name>)>;

/// Hides what is out of season: bare trees in winter, the grass under the snow, the azaleas'
/// flowers after May, the water lilies after the summer and their pads in winter.
fn out_of_season(
    mut commands: Commands,
    settings: Res<crate::panel::Settings>,
    added: Query<Entity, NewlyNamed>,
    all: Query<(Entity, Option<&Name>, Option<&GltfMaterialName>)>,
    mut vis: Query<(&mut Visibility, Option<&OutOfSeason>)>,
    mut was: Local<Option<Season>>,
) {
    let season = settings.season;
    let changed = *was != Some(season);
    *was = Some(season);
    let mut visit = |e: Entity, name: Option<&Name>, mat: Option<&GltfMaterialName>| {
        let hide = match (name.map(|n| n.as_str()), mat.map(|m| m.0.as_str())) {
            (_, Some("SakuraBlossom")) => season == Season::Winter,
            (_, Some("ShrubFlowers")) => season != Season::Spring,
            (Some("grass" | "grass, far"), _) => season == Season::Winter,
            (Some("water lily"), _) => season != Season::Spring,
            (Some("lily pad"), _) => season == Season::Winter,
            _ => return,
        };
        let Ok((mut v, out)) = vis.get_mut(e) else {
            return;
        };
        match (hide, out) {
            (true, None) => {
                commands.entity(e).try_insert(OutOfSeason(*v));
                *v = Visibility::Hidden;
            }
            (false, Some(o)) => {
                *v = o.0;
                commands.entity(e).remove::<OutOfSeason>();
            }
            _ => {}
        }
    };
    if changed {
        for (e, name, mat) in &all {
            visit(e, name, mat);
        }
    } else {
        for e in &added {
            if let Ok((e, name, mat)) = all.get(e) {
                visit(e, name, mat);
            }
        }
    }
}

/// Sends the dragonflies off in winter and the fireflies in autumn and winter (their own systems
/// show them by the time of day; this runs after them).
fn quiet_creatures(
    settings: Res<crate::panel::Settings>,
    mut dragonflies: Query<
        &mut Visibility,
        (
            With<crate::dragonflies::Dragonfly>,
            Without<crate::fireflies::Firefly>,
        ),
    >,
    mut fireflies: Query<&mut Visibility, With<crate::fireflies::Firefly>>,
) {
    if settings.season == Season::Spring {
        return;
    }
    for mut v in &mut fireflies {
        *v = Visibility::Hidden;
    }
    if settings.season == Season::Winter {
        for mut v in &mut dragonflies {
            *v = Visibility::Hidden;
        }
    }
}

/// The petal look in spring, kept to put back.
struct PetalSpring {
    texture: Option<Handle<Image>>,
    look: crate::petals::PetalLook,
}

/// Dresses the falling petals as falling leaves in autumn: the 2x2 leaf atlas, a leaf's size,
/// a shallower cup.
fn petals(
    settings: Res<crate::panel::Settings>,
    assets: Res<AssetServer>,
    found: Query<&MeshMaterial3d<crate::petals::PetalMaterial>>,
    mut mats: ResMut<Assets<crate::petals::PetalMaterial>>,
    mut spring: Local<Option<PetalSpring>>,
    mut was: Local<Option<Season>>,
) {
    let Some(handle) = found.iter().next() else {
        return;
    };
    let season = settings.season;
    if *was == Some(season) {
        return;
    }
    let Some(mut m) = mats.get_mut(&handle.0) else {
        return;
    };
    *was = Some(season);
    let s = spring.get_or_insert_with(|| PetalSpring {
        texture: m.base.base_color_texture.clone(),
        look: m.extension.look.clone(),
    });
    if season == Season::Autumn {
        m.base.base_color_texture = Some(assets.load("textures/koyo_litter.png"));
        let mut look = s.look.clone();
        look.size.x = 0.09;
        look.size.y = 0.09;
        look.atlas = Vec4::new(2.0, 0.08, 0.0, 0.0);
        m.extension.look = look;
        // Leaves are tougher than petals: less light through them.
        m.base.diffuse_transmission = 0.25;
    } else {
        m.base.base_color_texture = s.texture.clone();
        m.extension.look = s.look.clone();
        m.base.diffuse_transmission = 0.45;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graded_bed() -> Bed {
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

    #[test]
    fn seasons_parse() {
        for s in Season::ALL {
            assert_eq!(Season::parse(s.label()), Some(s));
        }
        assert_eq!(Season::parse("fall"), Some(Season::Autumn));
        assert_eq!(Season::parse("summer"), None);
        assert_eq!(Season::default(), Season::Spring);
    }

    /// Spring leaves the soundscape exactly as it was; winter has no frogs, crickets or warbler.
    #[test]
    fn winter_is_quiet() {
        let dusk = crate::audio::layers(0.8, 0.2);
        assert_eq!(quiet(Season::Spring, dusk), dusk);
        let w = quiet(Season::Winter, dusk);
        assert_eq!((w.birds, w.frogs, w.crickets), (0.0, 0.0, 0.0));
        assert_eq!(w.owl, dusk.owl);
        let a = quiet(Season::Autumn, crate::audio::layers(0.0, 0.0));
        assert!(a.birds > 0.0 && a.birds < 0.5);
    }

    /// The snow mask keeps snow out of the river and the pond and lets it lie on the banks.
    #[test]
    fn snow_stays_off_the_water() {
        let bed = graded_bed();
        let (px, size, b) = snow_mask(&bed);
        let at = |x: f32, z: f32| {
            let i = ((x - b.x) * b.z * size.x as f32) as usize;
            let k = ((z - b.y) * b.w * size.y as f32) as usize;
            px[k * size.x as usize + i]
        };
        let shape = Bed::shape();
        for x in [2.0, 8.0, 14.0, 20.0] {
            let c = shape.center_z(x);
            assert_eq!(at(x, c), 0, "snow in the river at x {x}");
            let bank = c + shape.half_width(x) * 1.6;
            assert_eq!(at(x, bank), 255, "no snow on the bank at x {x}");
        }
        if let Some((center, _)) = crate::pond::pond_center(&bed) {
            assert_eq!(at(center.x, center.z), 0, "snow on the pond");
        }
        let wet: usize = px.iter().filter(|p| **p < 128).count();
        println!(
            "snow mask {}x{}: {:.1}% kept clear",
            size.x,
            size.y,
            100.0 * wet as f32 / px.len() as f32
        );
    }

    /// The azumaya's floor is sheltered; the ground a step outside its eaves is not.
    #[test]
    fn the_pavilion_floor_stays_dry() {
        let bed = graded_bed();
        let s = shelters(&bed);
        let Some((at, _)) = crate::pond::azumaya_spot(&bed) else {
            return;
        };
        let inside = Vec2::new(at.x, at.z);
        let (a, b) = (s[6], s[7]);
        let open = |p: Vec2, y: f32| {
            let d = p - a.xy();
            let l = Vec2::new(b.x * d.x + b.y * d.y, -b.y * d.x + b.x * d.y);
            let inside = a.z - l.x.abs().max(l.y.abs());
            y > a.w || y < a.w - b.z.abs() || inside < 0.0
        };
        assert!(!open(inside, at.y + 0.5));
        assert!(open(inside + Vec2::new(3.0, 0.0), at.y + 0.5));
        assert!(open(inside, at.y + 3.0));
    }
}
