//! Photo mode: O hides the panel and the readout and puts a lens on the camera, with depth of
//! field focused on whatever the middle of the frame looks at. Comma and period open and close
//! the aperture a third of a stop at a time, minus and equals step the focal length from 18 to
//! 135 mm, F12 saves the frame, and O again leaves.
//!
//! The garden's camera sees 45 degrees top to bottom, a 22.5 mm lens on the Super 35 sensor the
//! depth of field assumes. A lens that wide keeps nearly everything sharp even at f/1.4, as a real
//! one does, so the blur photographers reach for comes from the longer lenses.
//!
//! The focus comes from the ground under the middle of the view: we march the view's center ray
//! over the garden's height field (the river bed, then the hills around it) and pull focus to
//! where it lands, over a fraction of a second as a lens motor would. It cannot see the trees,
//! the lanterns or the bridge, which are not in the height field; for those, look at the ground
//! at their feet. Reading the depth buffer back would see everything, but it costs a frame of
//! latency and a copy of the depth texture every frame for one number.
//!
//! The lens is Bevy's bokeh depth of field, sized for a Super 35 sensor, so an f-stop here blurs
//! as it would on a cinema camera with the same field of view.

use bevy::{
    post_process::dof::{DepthOfField, DepthOfFieldMode},
    prelude::*,
};

use crate::{MainCamera, River, bed::ValueNoise};

/// The f-stops the aperture steps through, in thirds of a stop.
const STOPS: [f32; 19] = [
    1.4, 1.6, 1.8, 2.0, 2.2, 2.5, 2.8, 3.2, 3.5, 4.0, 4.5, 5.0, 5.6, 6.3, 7.1, 8.0, 9.0, 10.0, 11.0,
];
/// The focal lengths, mm, and the sensor's height they are measured against (Super 35, as Bevy's
/// depth of field assumes). 22.5 mm is the garden camera's own 45-degree view.
const LENSES: [f32; 6] = [18.0, 22.5, 35.0, 50.0, 85.0, 135.0];
const OWN_LENS: usize = 1;
const SENSOR_MM: f32 = 18.66;
/// The aperture photo mode starts at: f/2.8, wide enough to soften the background at garden
/// distances without losing what is in focus.
const START_STOP: usize = 6;
/// How far (m) the center ray marches, and where the focus rests if it finds no ground (the sky).
const REACH: f32 = 80.0;
const SKY_FOCUS: f32 = 30.0;
/// How quickly the focus follows, per second.
const PULL: f32 = 6.0;
/// How long the caption shows after a change, seconds.
const CAPTION: f32 = 2.5;

#[derive(Resource)]
pub struct Photo {
    pub on: bool,
    stop: usize,
    lens: usize,
    /// The camera's field of view before photo mode changed it.
    fov_was: f32,
    focus: f32,
    /// What the panel and the readout were before photo mode hid them.
    panel_was: bool,
    caption_left: f32,
}

impl Default for Photo {
    fn default() -> Self {
        Self {
            on: false,
            stop: START_STOP,
            lens: OWN_LENS,
            fov_was: std::f32::consts::FRAC_PI_4,
            focus: 10.0,
            panel_was: true,
            caption_left: 0.0,
        }
    }
}

#[derive(Component)]
pub struct Caption;

pub fn spawn_caption(mut commands: Commands) {
    commands.spawn((
        Caption,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(14.0),
            left: Val::Px(16.0),
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// Where the center ray from `from` along `dir` meets the ground, as a distance.
fn ground_hit(river: &River, noise: &ValueNoise, from: Vec3, dir: Vec3) -> Option<f32> {
    let bed = &river.bed;
    let height = |p: Vec3| crate::render::surroundings_height(bed, noise, p.x, p.z);
    let mut t = 0.0;
    let mut step = 0.05;
    let mut last = from.y - height(from);
    while t < REACH {
        let next = t + step;
        let p = from + dir * next;
        let above = p.y - height(p);
        if above <= 0.0 {
            // Between the last point above and this one below: interpolate the crossing.
            return Some(t + step * last / (last - above).max(1e-4));
        }
        last = above;
        t = next;
        step = (step * 1.06).min(0.5);
    }
    None
}

/// Turns photo mode on and off, steps the aperture, pulls focus and shows the caption.
#[allow(clippy::too_many_arguments)]
pub fn photo_mode(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    cli: Res<crate::Cli>,
    river: Res<River>,
    mut photo: ResMut<Photo>,
    mut ui: ResMut<crate::panel::UiState>,
    camera: Single<
        (
            Entity,
            &GlobalTransform,
            &mut Projection,
            Option<&mut DepthOfField>,
        ),
        With<MainCamera>,
    >,
    mut hud: Query<&mut Visibility, (With<crate::Hud>, Without<Caption>)>,
    mut caption: Single<(&mut Text, &mut Visibility), With<Caption>>,
    mut noise: Local<Option<ValueNoise>>,
    mut started: Local<bool>,
) {
    let noise = noise.get_or_insert_with(|| ValueNoise::new(99));
    let (entity, view, mut projection, dof) = camera.into_inner();
    let mut toggled = false;
    // `--photo F` starts a scripted shot in photo mode at f/F.
    if !*started {
        *started = true;
        if let Some(f) = cli.photo {
            photo.stop = STOPS
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - f).abs().total_cmp(&(b.1 - f).abs()))
                .map_or(START_STOP, |(i, _)| i);
            toggled = true;
        }
        if let Some(mm) = cli.lens {
            photo.lens = LENSES
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - mm).abs().total_cmp(&(b.1 - mm).abs()))
                .map_or(OWN_LENS, |(i, _)| i);
        }
    }
    let keys = !ui.typing && !cli.scripted();
    if keys && keyboard.just_pressed(KeyCode::KeyO) {
        toggled = true;
    }
    if toggled {
        photo.on = !photo.on;
        photo.caption_left = CAPTION;
        if photo.on {
            photo.panel_was = ui.visible;
            ui.visible = false;
            if let Projection::Perspective(p) = &*projection {
                photo.fov_was = p.fov;
            }
        } else {
            ui.visible = photo.panel_was;
            commands.entity(entity).remove::<DepthOfField>();
            if let Projection::Perspective(p) = &mut *projection {
                p.fov = photo.fov_was;
            }
        }
        for mut v in &mut hud {
            *v = if photo.on {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
    }
    if !photo.on {
        *caption.1 = Visibility::Hidden;
        return;
    }
    if keys && keyboard.just_pressed(KeyCode::Comma) && photo.stop > 0 {
        photo.stop -= 1;
        photo.caption_left = CAPTION;
    }
    if keys && keyboard.just_pressed(KeyCode::Period) && photo.stop + 1 < STOPS.len() {
        photo.stop += 1;
        photo.caption_left = CAPTION;
    }
    if keys && keyboard.just_pressed(KeyCode::Minus) && photo.lens > 0 {
        photo.lens -= 1;
        photo.caption_left = CAPTION;
    }
    if keys && keyboard.just_pressed(KeyCode::Equal) && photo.lens + 1 < LENSES.len() {
        photo.lens += 1;
        photo.caption_left = CAPTION;
    }
    let fov = if photo.lens == OWN_LENS {
        photo.fov_was
    } else {
        2.0 * (SENSOR_MM / (2.0 * LENSES[photo.lens])).atan()
    };
    if let Projection::Perspective(p) = &mut *projection
        && (p.fov - fov).abs() > 1e-5
    {
        p.fov = fov;
    }
    let target = ground_hit(&river, noise, view.translation(), view.forward().into())
        .unwrap_or(SKY_FOCUS);
    // A scripted shot focuses at once; a person sees the lens pull.
    let k = if cli.scripted() {
        1.0
    } else {
        1.0 - (-PULL * time.delta_secs()).exp()
    };
    photo.focus += (target - photo.focus) * k;
    let lens = DepthOfField {
        mode: DepthOfFieldMode::Bokeh,
        focal_distance: photo.focus,
        aperture_f_stops: STOPS[photo.stop],
        max_depth: 600.0,
        ..default()
    };
    match dof {
        Some(mut d) => *d = lens,
        None => {
            commands.entity(entity).insert(lens);
        }
    }
    photo.caption_left -= time.delta_secs();
    let show = photo.caption_left > 0.0 && !cli.scripted();
    *caption.1 = if show {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if show {
        caption.0.0 = format!(
            "Photo mode   {:.0} mm f/{:.1}, focused at {:.1} m   , . aperture   - = lens   F12 saves   O leaves",
            LENSES[photo.lens],
            STOPS[photo.stop],
            photo.focus
        );
    }
}
