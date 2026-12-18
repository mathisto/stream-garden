//! The settings panel on the right of the window, and the settings it edits.
//!
//! Every slider writes to [`Settings`] or [`Tool`]; [`apply_settings`] pushes a changed
//! `Settings` into both solvers and the water material, so a slider moves the live river. Each
//! control carries a hover note in plain words, so the panel doubles as a glossary for describing
//! what the water does.

use std::ops::RangeInclusive;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use crate::edit::{Brush, MAX_SPRINGS, Scene, Tool};
use crate::gpu::{GpuWater, SweParams};
use crate::render::WaterMaterial;
use crate::sim::{FoamParams, Inflow, MANNING_N};
use crate::{
    River, SUB_DT,
    audio::{LeafStyle, SoundMode, StreamStyle},
    bed,
};

/// Width of the panel, logical pixels.
const WIDTH: f32 = 320.0;

/// Pointer and keyboard state the rest of the app needs from the panel.
#[derive(Resource)]
pub struct UiState {
    pub visible: bool,
    /// The pointer is over the panel or dragging one of its controls: the brush stays off.
    pub pointer_over: bool,
    /// A text field has the keyboard: shortcuts stay off.
    pub typing: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            visible: true,
            pointer_over: false,
            typing: false,
        }
    }
}

/// Everything about the river and its look that the panel can change.
#[derive(Resource, Clone, PartialEq)]
pub struct Settings {
    /// Water depth held at the upstream edge, meters.
    pub inflow_depth: f32,
    /// Speed of the water entering at the upstream edge, m/s.
    pub inflow_speed: f32,
    pub manning_n: f32,
    /// Simulated seconds per real second.
    pub time_scale: f32,
    pub foam: FoamParams,
    /// Ripple pattern size, meters per tile.
    pub ripple_size: f32,
    pub ripple_strength: f32,
    /// Seconds each ripple layer drifts before it fades and resets.
    pub ripple_cycle: f32,
    /// Share of the full ripple strength that still water keeps.
    pub calm_ripples: f32,
    pub foam_brightness: f32,
    /// How white water turns where it pours down a steep drop (0 off, 1 full).
    pub whitewater: f32,
    /// Meters light travels in the water before it takes the tint.
    pub clarity: f32,
    /// 0 rough, 1 mirror.
    pub gloss: f32,
    /// Linear RGB the water absorbs toward.
    pub tint: [f32; 3],
    /// Share of the sakura petals in play (0 none, 1 all).
    pub petals: f32,
    /// Spring (the garden as built), autumn or winter (`seasons.rs`).
    pub season: crate::seasons::Season,
    /// Volume of the koto music, linear. It plays through the main bus, so muting silences it too.
    pub music: f32,
    /// How the river sounds; switching it starts the new option at once.
    pub stream: StreamStyle,
    /// How the wind in the leaves sounds; switching it starts the new option at once.
    pub leaves: LeafStyle,
    /// 0 is late afternoon, 1 is dusk.
    pub dusk: f32,
    /// After dusk: 0 is the blue hour just past sunset, 1 is a full moon high over the garden.
    /// Anything above 0 holds `dusk` at 1.
    pub night: f32,
    /// Before sunrise: 0 is full night, 1 the first sun over the hills. Anything above 0 runs
    /// `night` and `dusk` back down along the same light (`main.rs`, `run_clock`).
    pub dawn: f32,
    /// Low mist over the water: 0 none, 1 thick; it thickens further toward dusk.
    pub mist: f32,
    /// Spring rain (haru-same): 0 dry, 1 a steady soaking rain. It wets the ground and the stones
    /// over half a minute and dries them over two (`caustics.rs`), rings the river and the pond,
    /// and brings the streaks and the sound of rain (`rain.rs`). In winter it rests: snow falls
    /// instead (`snowfall.rs`).
    pub rain: f32,
    /// Advance `dusk` on its own, from afternoon to dusk over `EVENING_SECONDS`.
    pub evening: bool,
    /// Relief mapping on the bark and the thatch (`relief.rs`).
    pub relief: bool,
    /// Its depth, as a multiple of each surface's measured relief.
    pub relief_gain: f32,
    /// How the main camera smooths edges (`aa.rs`).
    pub aa: crate::aa::AntiAlias,
    /// Blood fraction of the water entering upstream (`blood.rs`): 0 clear, 2e-3 a red stream.
    pub blood_river: f32,
}

/// How long the evening takes to fall when it is left to fall by itself.
pub const EVENING_SECONDS: f32 = 300.0;

impl Default for Settings {
    fn default() -> Self {
        Self {
            inflow_depth: bed::INFLOW_DEPTH,
            inflow_speed: 0.9,
            manning_n: MANNING_N,
            time_scale: 1.0,
            foam: FoamParams::default(),
            ripple_size: 1.2,
            ripple_strength: 0.35,
            ripple_cycle: 0.8,
            calm_ripples: 0.2,
            foam_brightness: 1.0,
            whitewater: 1.0,
            petals: 0.2,
            season: crate::seasons::Season::Spring,
            music: 0.35,
            stream: StreamStyle::default(),
            leaves: LeafStyle::default(),
            dusk: 0.0,
            night: 0.0,
            dawn: 0.0,
            evening: false,
            relief: true,
            relief_gain: 1.0,
            aa: crate::aa::AntiAlias::default(),
            mist: 0.5,
            rain: 0.0,
            clarity: 0.9,
            gloss: 0.8,
            tint: [0.42, 0.55, 0.42],
            blood_river: 0.0,
        }
    }
}

/// Pushes changed settings into both solvers and the water material.
pub fn apply_settings(
    settings: Res<Settings>,
    mut river: ResMut<River>,
    mut gpu: ResMut<GpuWater>,
    mut mats: ResMut<Assets<WaterMaterial>>,
    water: Query<&MeshMaterial3d<WaterMaterial>>,
) {
    if !settings.is_changed() {
        return;
    }
    let s = &*settings;
    let floor = river.bed.inflow_level - bed::INFLOW_DEPTH;
    river.sim.inflow = Inflow {
        level: floor + s.inflow_depth,
        speed: s.inflow_speed,
    };
    river.sim.manning_n = s.manning_n;
    river.sim.foam_params = s.foam;
    river.sim.blood_inflow = s.blood_river;
    gpu.params = SweParams::new(&river.sim, SUB_DT);
    for handle in &water {
        let Some(mut m) = mats.get_mut(&handle.0) else {
            continue;
        };
        let p = &mut m.extension.params;
        p.detail = Vec4::new(
            1.0 / s.ripple_size,
            s.ripple_strength,
            s.ripple_cycle,
            s.foam_brightness,
        );
        p.extent.w = s.calm_ripples;
        p.white.x = s.whitewater;
        p.white.y = crate::rain::falling(s);
        m.base.attenuation_distance = s.clarity;
        m.base.attenuation_color = Color::linear_rgb(s.tint[0], s.tint[1], s.tint[2]);
        m.base.perceptual_roughness = 0.02 + 0.3 * (1.0 - s.gloss);
    }
}

/// Water entering at the upstream edge, m^3/s: inflow speed times depth over the wet inlet cells.
fn inflow_rate(river: &River) -> f32 {
    let sim = &river.sim;
    (0..sim.nz)
        .map(|k| (sim.inflow.level - sim.bed[k * sim.nx]).max(0.0))
        .filter(|d| *d > 1e-3)
        .map(|d| d * sim.inflow.speed * sim.dx)
        .sum()
}

/// One labeled slider in a two-column grid; returns whether the user moved it.
fn slider(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    v: &mut f32,
    range: RangeInclusive<f32>,
    unit: &str,
) -> bool {
    ui.label(label).on_hover_text(hint);
    let changed = ui
        .add(egui::Slider::new(v, range).suffix(unit).max_decimals(2))
        .on_hover_text(hint)
        .changed();
    ui.end_row();
    changed
}

#[allow(clippy::too_many_arguments)]
pub fn panel(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut ui_state: ResMut<UiState>,
    mut settings: ResMut<Settings>,
    mut tool: ResMut<Tool>,
    mut river: ResMut<River>,
    mut mode: ResMut<SoundMode>,
    mut walk: ResMut<crate::walk::WalkSettings>,
    mut scene: Scene,
    gravel: Option<ResMut<crate::gravel::Gravel>>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    ui_state.typing = ctx.egui_wants_keyboard_input();
    if keyboard.just_pressed(KeyCode::KeyH) && !ui_state.typing {
        ui_state.visible = !ui_state.visible;
    }
    if !ui_state.visible {
        ui_state.pointer_over = false;
        return Ok(());
    }

    // Edit copies and write back only on a real change, so change detection stays meaningful.
    let mut s = settings.clone();
    let mut t = Tool { ..*tool };
    let river = &mut *river;
    let mut springs_changed = false;
    let mut reshape_cone = false;
    let mut reset = false;
    let mut undo = false;
    let mut clear_springs = false;
    let mut paused = river.paused;
    let mut muted = mode.muted;

    let mut root = egui::Ui::new(
        ctx.clone(),
        "stream-garden-root".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    let rect = egui::Panel::right("controls")
        .resizable(false)
        .exact_size(WIDTH)
        .show(&mut root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                egui::CollapsingHeader::new("Brush").default_open(true).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut t.brush, Brush::Rocks, "Rocks");
                        ui.radio_value(&mut t.brush, Brush::Springs, "Springs");
                        ui.radio_value(&mut t.brush, Brush::Rake, "Rake");
                        ui.label("(T)");
                    });
                    egui::Grid::new("brush").num_columns(2).show(ui, |ui| match t.brush {
                        Brush::Rocks => {
                            let mut size = t.radius * 2.0;
                            if slider(ui, "Size", "Rock width. [ and ] change it too.", &mut size, 0.16..=3.0, " m") {
                                t.radius = size / 2.0;
                            }
                            let mut spread = t.variation * 100.0;
                            if slider(ui, "Size variety", "How much each rock's size varies around Size.", &mut spread, 0.0..=60.0, " %") {
                                t.variation = spread / 100.0;
                            }
                            slider(
                                ui,
                                "Spacing",
                                "Distance between rocks as you drag, in rock widths. Holding still stacks a rock every 0.3 s.",
                                &mut t.spacing,
                                0.3..=2.0,
                                "",
                            );
                        }
                        Brush::Rake => {
                            ui.label("Hold the left button over the dry garden and drag to rake the gravel. The sand cone is packed: the rake cuts into it and drags off what it cuts.");
                            ui.end_row();
                            reshape_cone = ui
                                .button("Reshape the cone")
                                .on_hover_text("Build the moon-viewing cone again with fresh packed sand, as the gardeners at Ginkakuji do. The loose sand raked off it stays where it lies.")
                                .clicked();
                            ui.end_row();
                        }
                        Brush::Springs => {
                            springs_changed |= slider(
                                ui,
                                "Flow per spring",
                                "Water each spring adds. A garden hose gives about 0.3 L/s; the river's inflow is shown under River.",
                                &mut t.spring_rate,
                                0.0..=300.0,
                                " L/s",
                            );
                            springs_changed |= slider(
                                ui,
                                "Spread",
                                "Radius of the patch each spring feeds.",
                                &mut t.spring_radius,
                                0.1..=1.5,
                                " m",
                            );
                        }
                    });
                    if t.brush == Brush::Rocks {
                        ui.checkbox(&mut t.mixed, "Mix rock kinds").on_hover_text("Pick a random rock for each one painted.");
                        if !t.mixed {
                            egui::ComboBox::from_label("Rock (Tab)")
                                .selected_text(river.lib.kinds[t.kind].name.as_str())
                                .show_ui(ui, |ui| {
                                    for (i, k) in river.lib.kinds.iter().enumerate() {
                                        ui.selectable_value(&mut t.kind, i, k.name.as_str());
                                    }
                                });
                        }
                        ui.label(format!("{} rocks placed", river.rocks.len()));
                        ui.horizontal(|ui| {
                            undo = ui.button("Undo last rock (Z)").clicked();
                        });
                    } else {
                        ui.label(format!(
                            "{} of {MAX_SPRINGS} springs, {:.0} L/s in all. Click to place one, X removes the nearest.",
                            river.springs.len(),
                            river.springs.len() as f32 * t.spring_rate
                        ));
                        clear_springs = ui.button("Remove all springs").clicked();
                    }
                    reset = ui.button("Reset rocks and springs (R)").clicked();
                });

                egui::CollapsingHeader::new("River").default_open(true).show(ui, |ui| {
                    egui::Grid::new("river").num_columns(2).show(ui, |ui| {
                        slider(ui, "Inflow depth", "Water depth held at the upstream edge.", &mut s.inflow_depth, 0.0..=0.6, " m");
                        slider(ui, "Inflow speed", "Speed of the water entering upstream.", &mut s.inflow_speed, 0.0..=2.5, " m/s");
                        slider(
                            ui,
                            "Bed roughness",
                            "How hard the bed drags on the water (Manning's n). Smooth concrete is about 0.013, a cobble bed 0.04, a boulder field 0.07.",
                            &mut s.manning_n,
                            0.01..=0.12,
                            "",
                        );
                        slider(ui, "Time scale", "Simulated seconds per real second.", &mut s.time_scale, 0.0..=4.0, "x");
                        // In parts per thousand, so the slider's two decimals reach a pink 0.3.
                        let mut per_mille = s.blood_river * 1000.0;
                        if slider(
                            ui,
                            "Blood river",
                            "Blood in the water entering upstream, in parts per thousand. About 0.3 draws pink threads; 2 turns the stream red.",
                            &mut per_mille,
                            0.0..=5.0,
                            " \u{2030}",
                        ) {
                            s.blood_river = per_mille / 1000.0;
                        }
                    });
                    ui.label(format!("Entering upstream: {:.0} L/s", inflow_rate(river) * 1000.0));
                    ui.checkbox(&mut paused, "Pause water (P)");
                });

                egui::CollapsingHeader::new("Foam").default_open(false).show(ui, |ui| {
                    egui::Grid::new("foam").num_columns(2).show(ui, |ui| {
                        slider(ui, "Amount", "How much foam fast water makes.", &mut s.foam.froude_gain, 0.0..=3.0, "");
                        slider(
                            ui,
                            "Threshold",
                            "How fast water must run, against the speed of its own waves (the Froude number), before it whitens. Above 1 the flow is supercritical: chutes and spills.",
                            &mut s.foam.froude_start,
                            0.3..=2.0,
                            "",
                        );
                        slider(ui, "Lifetime", "Seconds for foam to fade to half once it stops being made.", &mut s.foam.half_life, 0.2..=6.0, " s");
                    });
                });

                egui::CollapsingHeader::new("Surface").default_open(true).show(ui, |ui| {
                    egui::Grid::new("surface").num_columns(2).show(ui, |ui| {
                        slider(ui, "Ripple strength", "How choppy the small ripples on top of the simulated waves are.", &mut s.ripple_strength, 0.0..=1.5, "");
                        slider(ui, "Ripple size", "Size of the ripple pattern.", &mut s.ripple_size, 0.2..=4.0, " m");
                        slider(
                            ui,
                            "Ripple cycle",
                            "Seconds each ripple layer drifts with the current before it fades and a fresh one takes over. Short cycles smear less; long ones show the drift better.",
                            &mut s.ripple_cycle,
                            0.2..=3.0,
                            " s",
                        );
                        slider(ui, "Calm ripples", "Share of the ripples that still pools keep. 0 leaves pools glassy.", &mut s.calm_ripples, 0.0..=1.0, "");
                        slider(ui, "Foam brightness", "How strongly foam shows on the surface.", &mut s.foam_brightness, 0.0..=2.0, "");
                        slider(
                            ui,
                            "Whitewater",
                            "How white the water turns where it pours down a steep drop, over a rock or a dam. 0 leaves drops glassy.",
                            &mut s.whitewater,
                            0.0..=1.0,
                            "",
                        );
                        slider(ui, "Clarity", "How far light travels in the water before it takes on the tint.", &mut s.clarity, 0.1..=4.0, " m");
                        slider(ui, "Gloss", "1 is a mirror; lower spreads the sun's reflection into a broad sheen.", &mut s.gloss, 0.0..=1.0, "");
                        ui.label("Tint").on_hover_text("The color deep water takes on.");
                        ui.color_edit_button_rgb(&mut s.tint);
                        ui.end_row();
                        let hint = "The time of year: spring blossom, autumn maples, or snow. Hover an option for what it changes.";
                        ui.label("Season").on_hover_text(hint);
                        egui::ComboBox::from_id_salt("season")
                            .selected_text(s.season.label())
                            .show_ui(ui, |ui| {
                                for season in crate::seasons::Season::ALL {
                                    ui.selectable_value(&mut s.season, season, season.label()).on_hover_text(season.note());
                                }
                            })
                            .response
                            .on_hover_text(s.season.note());
                        ui.end_row();
                        slider(
                            ui,
                            "Petals",
                            "How many sakura petals drift down from the trees. 0 stops them; petals already down finish their float.",
                            &mut s.petals,
                            0.0..=1.0,
                            "",
                        );
                        slider(
                            ui,
                            "Dusk",
                            "0 is late afternoon; 1 sinks the sun to the horizon and lets the lantern candles carry the light.",
                            &mut s.dusk,
                            0.0..=1.0,
                            "",
                        );
                        slider(
                            ui,
                            "Night",
                            "After dusk: the blue hour fades and a full moon rises over the garden. Above 0 it holds Dusk at 1.",
                            &mut s.night,
                            0.0..=1.0,
                            "",
                        );
                        slider(
                            ui,
                            "Dawn",
                            "Before sunrise: the moon sinks, the sky pales and mist lies on the water, until the first sun clears the hills. Above 0 it runs Night and Dusk back down.",
                            &mut s.dawn,
                            0.0..=1.0,
                            "",
                        );
                        slider(
                            ui,
                            "Mist",
                            "Low mist drifting over the river and the pond; it thickens as the evening falls.",
                            &mut s.mist,
                            0.0..=1.0,
                            "",
                        );
                        slider(
                            ui,
                            "Rain",
                            "Spring rain: streaks falling, rings on the river and the pond, and its sound. The ground and stones take half a minute to wet and longer to dry. In winter, snow falls instead.",
                            &mut s.rain,
                            0.0..=1.0,
                            "",
                        );
                        ui.checkbox(&mut s.evening, "Let time pass")
                            .on_hover_text("Runs Dusk, then Night, then Dawn on their own, five minutes each.");
                        ui.end_row();
                        ui.checkbox(&mut s.relief, "Surface relief").on_hover_text(
                            "Depth in the bark of the near trees and in the azumaya's thatch, from measured height maps. Turn it off to compare.",
                        );
                        ui.end_row();
                        slider(
                            ui,
                            "Relief depth",
                            "How deep the bark and thatch relief goes, as a multiple of its measured depth.",
                            &mut s.relief_gain,
                            0.0..=4.0,
                            "x",
                        );
                        let hint = "How edges are smoothed. Hover an option for what it does.";
                        ui.label("Anti-aliasing").on_hover_text(hint);
                        egui::ComboBox::from_id_salt("aa")
                            .selected_text(s.aa.label())
                            .show_ui(ui, |ui| {
                                for aa in crate::aa::AntiAlias::ALL {
                                    ui.selectable_value(&mut s.aa, aa, aa.label()).on_hover_text(aa.note());
                                }
                            })
                            .response
                            .on_hover_text(s.aa.note());
                        ui.end_row();
                    });
                });

                egui::CollapsingHeader::new("Sound").default_open(false).show(ui, |ui| {
                    ui.checkbox(&mut muted, "Muted (M)").on_hover_text("Stream Garden starts muted; run it with --sound to start with sound on.");
                    egui::Grid::new("sound").num_columns(2).show(ui, |ui| {
                        slider(ui, "Music", "Volume of the koto playing Sakura Sakura. 0 silences it.", &mut s.music, 0.0..=1.0, "");
                        let hint = "Switch how the river sounds, to compare by ear at one place. Hover an option for what it is.";
                        ui.label("Stream").on_hover_text(hint);
                        egui::ComboBox::from_id_salt("stream")
                            .selected_text(s.stream.label())
                            .show_ui(ui, |ui| {
                                for style in StreamStyle::ALL {
                                    ui.selectable_value(&mut s.stream, style, style.label()).on_hover_text(style.note());
                                }
                            })
                            .response
                            .on_hover_text(s.stream.note());
                        ui.end_row();
                        let hint = "Switch how the wind sounds in the trees' leaves, to compare by ear. Hover an option for what it is.";
                        ui.label("Leaves").on_hover_text(hint);
                        egui::ComboBox::from_id_salt("leaves")
                            .selected_text(s.leaves.label())
                            .show_ui(ui, |ui| {
                                for style in LeafStyle::ALL {
                                    ui.selectable_value(&mut s.leaves, style, style.label()).on_hover_text(style.note());
                                }
                            })
                            .response
                            .on_hover_text(s.leaves.note());
                        ui.end_row();
                    });
                });

                egui::CollapsingHeader::new("Walking").default_open(false).show(ui, |ui| {
                    let mut w = *walk;
                    egui::Grid::new("walking").num_columns(2).show(ui, |ui| {
                        slider(
                            ui,
                            "Head bob",
                            "How far your head rises and sways with each step. 1 is a person's own; 0 glides.",
                            &mut w.head_bob,
                            0.0..=1.0,
                            "",
                        );
                    });
                    if w != *walk {
                        *walk = w;
                    }
                });

                egui::CollapsingHeader::new("Keys").default_open(false).show(ui, |ui| {
                    egui::Grid::new("keys").num_columns(2).show(ui, |ui| {
                        for (k, what) in [
                            ("Left mouse (hold)", "Paint; hold still to stack"),
                            ("WASD, Shift", "Walk; Shift for brisk"),
                            ("Right mouse (hold)", "Turn your head"),
                            ("E", "Sit on the bench beside you, or stand up"),
                            ("C", "Kneel; C or W rises"),
                            ("F", "Free camera: right mouse + WASD, Q, E; Shift faster"),
                            ("X (hold)", "Erase the top rock under the brush"),
                            ("Z", "Undo the last rock"),
                            ("T", "Switch rocks and springs"),
                            ("Tab", "Next rock kind"),
                            ("[ and ]", "Rock size"),
                            ("R", "Reset rocks and springs"),
                            ("P", "Pause the water"),
                            ("M", "Sound on or off (starts muted)"),
                            ("1 to 9, 0", "Reference cameras, flying (4: the whole scene; 0: the pavilion)"),
                            ("H", "Hide this panel"),
                            ("F12", "Screenshot to shots/"),
                        ] {
                            ui.label(k);
                            ui.label(what);
                            ui.end_row();
                        }
                    });
                });

                ui.separator();
                if ui.button("Reset settings").clicked() {
                    s = Settings::default();
                    *walk = crate::walk::WalkSettings::default();
                }
            });
        })
        .response
        .rect;
    let over = ctx.pointer_hover_pos().is_some_and(|p| rect.contains(p));
    ui_state.pointer_over = over || ctx.egui_is_using_pointer();

    // Dawn drives Dusk and Night; moving either of them by hand goes back to the evening.
    if s.dawn == settings.dawn && (s.dusk != settings.dusk || s.night != settings.night) {
        s.dawn = 0.0;
    }
    if s != *settings {
        *settings = s;
    }
    let spring_shape_changed = springs_changed
        || t.spring_rate != tool.spring_rate
        || t.spring_radius != tool.spring_radius;
    *tool.bypass_change_detection() = t;
    if paused != river.paused {
        river.paused = paused;
    }
    if muted != mode.muted {
        mode.muted = muted;
    }
    if reshape_cone && let Some(mut gravel) = gravel {
        crate::tsukimi::reshape_cone(&mut gravel.field);
    }
    if reset {
        scene.reset(river);
    } else {
        if undo && !river.rocks.is_empty() {
            let last = river.rocks.len() - 1;
            scene.remove_rock(river, last);
        }
        if clear_springs {
            river.springs.clear();
        }
        if clear_springs || spring_shape_changed {
            scene.sync_springs(river, tool.spring_rate, tool.spring_radius);
        }
    }
    Ok(())
}
