# The blood river (2026-12-17)

Phase 5 of the cloth, water and blood plan (`2026-12-17-cloth-water-blood.md`). The river carries a
blood volume fraction `c` as one more channel of its shallow-water solver, on the CPU and the GPU;
the pond gets a small grid of its own; both water shaders turn that fraction into color with
hemoglobin's measured spectrum. The "Blood river" slider and `--blood-river F` set the fraction of
the water entering upstream, and `blood::BloodSources` lets any other system bleed into the water
at a point.

## What we built

| Piece | Where |
|---|---|
| Blood channel, CPU reference | `src/sim.rs`: `Sim::blood`, `blood_inflow`, `blood_source`, `blood_ledger`, `update_blood` |
| Blood channel, GPU | `assets/shaders/swe_bloodriver.wgsl` (passes `blood_face`, `blood_low`, `blood_apply`; the `pack` pass writes a blood texture), `src/gpu.rs` |
| Sources, pond grid, constants | `src/blood.rs` (`BloodPlugin`, `BloodSources`, `PondBlood`, `BANDS`) |
| River shading | `assets/shaders/water_bloodriver.wesl` (copy of `water_water_rivermv_dlss.wesl`), `render.rs` binds the blood texture |
| Pond shading | `assets/shaders/pond_bloodriver.wesl` (copy of `pond_dlss.wesl`), `reflect.rs` binds the pond's grid |
| Panel and flags | "Blood river" under River in `src/panel.rs`; `--blood-river F`, `--bleed X,Z,RATE`, `--bleed-pond RATE`, `--pour X,Z,LITERS` |
| Band table | `tools/blood_bands.py` prints the spectral table both shaders and `blood.rs` hold |

### Transport: flux form, with a limited second-order face value

The plan called for BFECC or MacCormack advection on top of the solver's semi-Lagrangian step, with
Selle's min/max limiter. We measured that scheme first and moved the same ideas into flux form,
because a semi-Lagrangian step advects the fraction, not the blood volume, and cannot conserve it.
On a closed-basin dam break with a blob of blood (`semi_lagrangian_maccormack_does_not_conserve` in
`sim.rs`), semi-Lagrangian MacCormack with Selle's clamp changed the total by 5.7e-3 of itself in 2
s; the flux form below changed it by 4.8e-7, less than the water's own drift of 6.6e-6.

Each substep, after the depth update, blood volume `c * h` crosses every face with the same scaled
water flux `q` that moved the water (`scaled_x`, `scaled_z`), so a uniform fraction stays uniform and
blood stays with its water:

- the low-order flux takes the upwind cell's fraction, plus turbulent mixing between wet cells;
- the high-order flux takes the fraction at the face's departure point, half a step back along the
  flow, sampled bilinearly from wet cells only. In one dimension this is the Lax-Wendroff flux, which
  MacCormack's original 1969 predictor-corrector reproduces; it is second order in space and time;
- Zalesak's flux-corrected transport (1979) limits the difference cell by cell: no cell may leave the
  range of its own and its wet neighbors' old fractions and its low-order value. That bound is the one
  Selle et al. clamp to, applied to fluxes so the limiter moves blood between cells and never
  creates or destroys it.

Mixing follows Fischer et al. ("Mixing in Inland and Coastal Waters", 1979): transverse diffusivity
`0.6 h u*` (they give 0.3 to 0.9 for natural streams), with the shear velocity
`u* = sqrt(g) n |v| / h^(1/6)` from the solver's Manning roughness `n`. At 15 cm deep and 0.5 m/s
that is about 8e-3 m²/s.

Boundaries: the inflow face brings water at fraction `F`; the outflow face and the open side edges
take blood out with their water. Springs add clear water. A blood source adds whole blood, and its
volume joins the water, so a cell's fraction can reach 1 and never pass it. Sources act on wet cells
only (deeper than 1 mm); blood on dry ground belongs to the ground, which phase 6 will stain. A cell
with no water holds no blood.

The GPU runs three extra passes per substep between `height` and the depth copy: face fluxes, the
low-order update with Zalesak's R+ and R-, and the limited update. `--passes` now also prints two
GPU spans, `swe` (the whole solver for the frame) and `swe/blood` (the three blood passes, per
substep). The state buffer gains the
fraction after its four meta words, so every older offset stays where it was. `--gpu-check` runs
both solvers from one state with a red inflow and a 0.2 L/s source and compares them.

### Color from hemoglobin's spectrum

Whole blood holds about 150 g/L of hemoglobin, of molar mass 64,500 g/mol. Prahl's tables (OMLC)
give oxyhemoglobin's molar extinction, 53,292 per cm per mol/L at 542 nm, so whole blood absorbs
124 per cm (base 10) there, and water holding a blood fraction `c` absorbs `124 c` per cm. One number
per channel would miss the spectrum's shape: hemoglobin absorbs 100 times more at 540 nm than at
640 nm, and its window at 600 to 700 nm is why blood is red. So `tools/blood_bands.py` takes the
table every 10 nm from 400 to 700 nm and folds it into linear sRGB under D65 daylight (CIE 1931
matching functions, the XYZ to sRGB matrix, negative lobes clipped, each channel's weights summing
to 1). Every term depends on a band only through its absorbance, so the shaders sum 8 merged bands:
the 31 sorted by absorbance and cut into the 8 runs of least spread, each with the runs' summed
weights. Against all 31 bands that changes no transmittance by more than 0.007 and no reflectance by
more than 0.0011, and cuts the shading's cost by about four. Through 10 cm of water:

| Fraction | Red | Green | Blue | Reads |
|---|---|---|---|---|
| 1e-4 | 0.92 | 0.83 | 0.65 | a faint warm tint |
| 3e-4 (40 cm path) | 0.65 | 0.14 | 0.06 | pink to red |
| 1e-3 | 0.67 | 0.19 | 0.09 | red |
| 2e-3 | 0.59 | 0.05 | 0.02 | deep red |

Red cells also scatter. Whole blood's reduced scattering coefficient is about 13 per cm across the
visible (Saiko et al., Frontiers in Photonics, 2025). Packed at 45% hematocrit each cell scatters
less than a free one, and scattering saturates above about 10% hematocrit (Bosschaart et al., Lasers
in Medical Science, 2014), so dilute blood scatters about 13 / 0.55 = 24 per cm per unit fraction
(derived). The water shader treats the column as a Kubelka-Munk layer over a black floor (`K = 2 mu_a`,
`S = 3/4 mu_s'`), whose reflectance per band adds to the diffuse; the scene seen through the
water is dimmed by absorption and that scattering over the light's path down to the bed and back up
along the refracted view. The light the cells scatter back leaves through the surface from below,
which turns 47% of diffuse light back down (1 - 1/n² = 43% past the critical angle, plus Fresnel
inside it; derived), the correction Saunderson applied to paint films. Without it the first shots
read as red paint.

Bevy draws the river's light as a diffuse base plus transmission tinted by an attenuation color, so
the shader sets both per pixel: the base becomes the water's own diffuse, dimmed by the blood, plus
the cells' scattered light, and the attenuation becomes the old one times the blood's transmittance.
The sun, the dusk sky and the moon light that diffuse like any other surface, so the color holds
under every light. Foam takes a 1 cm path, so riffles and falls turn pink. Water without blood skips
the whole block, so clear water renders exactly as before.

### The pond

The pond sits in its own basin on the far bank, graded into the meadow with no channel to the river
(`pond.rs`): the two are not joined, and blood reaches the pond only from sources in it. `PondBlood`
lays a 128 by 128 grid over the open water's bounding box (about 3 cm cells), with the depth under
each cell. A stream function shaped as a broad bump over the pond, zero at every corner that touches
dry ground and tapered over shallows, gives face fluxes that are divergence-free on every cell and
never cross the shore; the fastest current is 1.2 cm/s, our estimate for a koi pond whose pump turns
it over in about an hour. Mixing is 2e-4 m²/s (an estimate, no source). Upwind fluxes conserve the
blood exactly. The pond's shader filters the grid itself and applies the same optics: the floor dims
by the blood over the down-and-up path, the water's own veil dims over at most 60 cm, and the cells
scatter back.

## The phase-6 API

```rust
// Every frame a wound bleeds into the water:
sources.bleed(world_pos, liters_per_s);   // ResMut<blood::BloodSources>
// A sudden volume, run in over a quarter second:
sources.pour(world_pos, liters);
```

`feed_blood` hands each source to the pond if the point is over its open water, else to the river if
the cell there is wet, else counts it as missed (`missed_liters`). River sources spread over a 10 cm
radius, summing exactly to their rate, and reach the GPU as a buffer that is rewritten only when the
sources change.

## Numbers

| Measure | Value |
|---|---|
| CPU and GPU blood fraction after 240 substeps (`--gpu-check`, F = 2e-3, 0.2 L/s source) | max difference 1.9e-7, rms 2.2e-9, peak fraction 5.6e-2 |
| Blood present, CPU and GPU | 2.5310e-3 m³ both |
| Closed basin, blood drift over 480 substeps | 4.8e-7 (water: 6.6e-6) |
| Open river, blood not accounted for by inflow, sources and outflow (600 substeps) | 3.9e-9 |
| Semi-Lagrangian MacCormack on the same basin | 5.7e-3 |
| Blood passes, GPU time per substep (`--bench 4 --passes`, `swe/blood` span, 6 runs at F = 2e-3) | median 0.045 ms (0.026 to 0.050); 0.025 ms at F = 0 |
| The same per frame | 0.18 ms at `--bench 4`'s 4 substeps, 0.09 ms at play's 2 |
| River shading (`main_transmissive_pass_3d`, median of 3, F = 2e-3 against F = 0) | 0.711 against 0.765 ms: below the noise; with all 31 bands it was 0.931 against 0.719 |

## How it looks

`.scratch/lanes/bloodriver/compare.png` holds each shot next to the same view before, all with
`--fixed-step --after 600`. Median color of the river in the frame, sRGB:

| Shot | Before | Blood | Hue |
|---|---|---|---|
| Camera 1, day, 2e-3 | 35, 64, 71 | 54, 21, 31 | 342 |
| Camera 1, dusk 0.9, 2e-3 | 36, 40, 44 | 54, 15, 16 | 358 |
| Camera 3, day, 2e-3 | 84, 108, 99 | 93, 23, 38 | 347 |
| Camera 1, day, 3e-4 | 35, 64, 71 | 41, 23, 32 | 330 |
| Camera 3, night, 2e-3 | 5, 19, 25 | 1, 2, 7 | none |

By day and at dusk the river reads crimson to deep red, with pink-white foam on the falls and the
sky's reflection on top; none of it reads brown. At 3e-4 the pools read wine red and the riffles
lighter: a uniform inflow mixes evenly, so threads come from point sources. A 0.05 L/s `--bleed`
upstream of camera 3 draws one plume over the fall (`shots/c3_threads.png`), rust red (hue 11) over
the sunlit sand. The pond source draws a compact red cloud that spreads slowly.

At night the river reads dark red where a light reaches it (the lanterns by the bridge, camera 4)
and near black in the unlit channel (cameras 1 and 3). There the only light is the moonlit sky,
which holds little red, and the night grade drains color from dark tones to mimic rod vision, as
it does for the red maples and the bridge in shadow. Blood by moonlight does look black to the eye;
reading red there would take an exception in the night grade or light the blood never gets.

## Weak points

- Mixing in the pond, its current, the foam's 1 cm path and the view path's 1.15 depths are
  estimates.
- Unlit water at night reads near black (see above).
- Blood never settles or clots: at 1060 kg/m³ the dilute mixture is only 0.006% denser than water at
  1e-3, so the flow carries it, but a concentrated pool would sink and layer, which a depth-averaged
  solver cannot show.
- The Kubelka-Munk layer sits over a black floor and adds to the floor seen through the water; it
  does not light the floor with the cells' scattered light.
- `--gpu-check` covers 2 s from rest: blood has not reached the outflow by then. The unit test
  `river_blood_is_accounted_for` covers 5 s on the CPU.

## Sources

- Prahl, "Optical absorption of hemoglobin", Oregon Medical Laser Center,
  <https://omlc.org/spectra/hemoglobin/summary.html>
- Bosschaart et al., "A literature review and novel theoretical approach on the optical properties
  of whole blood", Lasers Med Sci 29 (2014), <https://pmc.ncbi.nlm.nih.gov/articles/PMC3953607/>
- Saiko et al., "Absorption, scattering, and refractive index of blood and its components: a
  review", Frontiers in Photonics (2025),
  <https://www.frontiersin.org/articles/10.3389/fphot.2025.1636398/full>
- Zalesak, "Fully multidimensional flux-corrected transport algorithms for fluids", J. Comput. Phys.
  31 (1979)
- Selle, Fedkiw, Kim, Liu, Rossignac, "An Unconditionally Stable MacCormack Method", J. Sci. Comput.
  35 (2008)
- MacCormack, "The effect of viscosity in hypervelocity impact cratering", AIAA paper 69-354 (1969)
- Fischer, List, Koh, Imberger, Brooks, "Mixing in Inland and Coastal Waters" (1979), chapter 5
- Kubelka and Munk, "a contribution to the optics of paint films" (in German), 1931; Saunderson, "Calculation of the color of pigmented plastics", JOSA 32 (1942)
- Raw research notes: `2026-12-17-cloth-blood-notes/blood.md`
