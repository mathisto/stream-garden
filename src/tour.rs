//! A batch of screenshots in one run, for comparing seasons and times of day without paying
//! for a startup per shot: `RILL_TOUR=stops.txt stream-garden --shot unused.png --after 100000`.
//!
//! Each line of the file is one stop, `CAM SEASON DUSK NIGHT PATH`, where CAM is a preset camera
//! number or six comma-separated numbers (eye, then target) as `--view` takes them; blank lines
//! and lines starting with `#` are skipped. The run settles at each stop (longer after a season
//! changes, so the new materials' pipelines compile and textures load), saves the shot and moves
//! on; it exits once the last shot is written.

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

use crate::seasons::Season;

/// Frames to settle: at the first stop, after a season change, after the light changes, and
/// after the camera alone moves.
const FIRST: u32 = 400;
const NEW_SEASON: u32 = 360;
const NEW_LIGHT: u32 = 200;
const NEW_VIEW: u32 = 60;

#[derive(Clone)]
struct Stop {
    cam: Result<usize, [f32; 6]>,
    season: Season,
    dusk: f32,
    night: f32,
    path: String,
}

#[derive(Resource)]
struct Tour {
    stops: Vec<Stop>,
    at: usize,
    frame: u32,
    settle: u32,
    saved: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

fn parse(text: &str) -> Vec<Stop> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let [cam, season, dusk, night, path] = f[..] else {
                eprintln!("tour: skipping {l:?}");
                return None;
            };
            let cam = match cam.parse::<usize>() {
                Ok(n) => Ok(n),
                Err(_) => {
                    let v: Vec<f32> = cam.split(',').filter_map(|v| v.parse().ok()).collect();
                    Err(<[f32; 6]>::try_from(v).ok()?)
                }
            };
            Some(Stop {
                cam,
                season: Season::parse(season)?,
                dusk: dusk.parse().ok()?,
                night: night.parse().ok()?,
                path: path.to_string(),
            })
        })
        .collect()
}

pub struct TourPlugin;

impl Plugin for TourPlugin {
    fn build(&self, app: &mut App) {
        let Ok(file) = std::env::var("RILL_TOUR") else {
            return;
        };
        let stops = match std::fs::read_to_string(&file) {
            Ok(t) => parse(&t),
            Err(e) => {
                eprintln!("tour: {file}: {e}");
                return;
            }
        };
        app.insert_resource(Tour {
            stops,
            at: 0,
            frame: 0,
            settle: FIRST,
            saved: default(),
        })
        .add_systems(Update, tour);
    }
}

#[allow(clippy::too_many_arguments)]
fn tour(
    mut commands: Commands,
    river: Res<crate::River>,
    mut tour: ResMut<Tour>,
    mut settings: ResMut<crate::panel::Settings>,
    mut camera: Single<&mut Transform, With<crate::MainCamera>>,
    window: Option<Single<&Window, With<bevy::window::PrimaryWindow>>>,
    mut exit: MessageWriter<AppExit>,
) {
    if window.is_none_or(|w| w.physical_width() < 64 || w.physical_height() < 64)
        || river.gpu_steps == 0
    {
        return;
    }
    let n = tour.stops.len();
    if tour.at >= n {
        tour.frame += 1;
        let done = tour.saved.load(std::sync::atomic::Ordering::Relaxed);
        if done >= n || tour.frame > 900 {
            if done < n {
                eprintln!("tour: only {done} of {n} shots written");
            }
            exit.write(AppExit::Success);
        }
        return;
    }
    let stop = tour.stops[tour.at].clone();
    let (eye, target) = match stop.cam {
        Ok(c) => crate::camera_preset(&river.bed, c),
        Err(v) => (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5])),
    };
    **camera = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    if tour.frame == 0 {
        let settle = if settings.season != stop.season {
            NEW_SEASON
        } else if settings.dusk != stop.dusk || settings.night != stop.night {
            NEW_LIGHT
        } else {
            NEW_VIEW
        };
        if tour.at > 0 {
            tour.settle = settle;
        }
        settings.season = stop.season;
        settings.night = stop.night;
        settings.dusk = if stop.night > 0.0 { 1.0 } else { stop.dusk };
        settings.dawn = 0.0;
    }
    tour.frame += 1;
    if tour.frame >= tour.settle {
        let path = stop.path.clone();
        if let Some(dir) = std::path::Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let saved = tour.saved.clone();
        let mut save = save_to_disk(path.clone());
        commands
            .spawn(Screenshot::primary_window())
            .observe(move |captured: On<ScreenshotCaptured>| {
                save(captured);
                saved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                println!("tour: {path}");
            });
        tour.at += 1;
        tour.frame = 0;
    }
}
