# Highlights: keeping the garden's lights bright without burning them out

The owner's report (2026-12-16): the full moon showed as a blown-out glowing orb with no face, the
lantern candles burned out at night, and the garden needed some upper bound on light, relative to
the rest of the scene. This note explains the vocabulary, what engines and photographers do, what
we built (`src/highlight.rs`) and what we measured.

## The terms, and where each one shows up in this garden

**Dynamic range.** The ratio between the brightest and darkest things in a scene, counted in
stops. A sunlit garden spans about 12 to 14 stops from the sky to the deep shade under the pine.
At night the range is far wider: the candle flame is some 20 stops above the moonlit grass. A
display shows about 8 to 10 stops. Everything below is about squeezing the scene's range into
the display's.

**Exposure and stops.** A stop is a factor of two in light. Exposure is how much the camera
multiplies the scene's light before the image is formed. Bevy states it as EV100: one EV less
doubles the image's brightness. Our camera sits at EV 13 by day, opens to about EV 10.8 at the end
of dusk and to about EV 3.5 under the full moon (`night_ev` in `main.rs`), so a night frame
multiplies the scene's light some 700 times (9.5 stops) more than a day frame does.

**Middle gray.** The tone that an 18 percent gray card comes out at when the exposure is right:
0.18 in the tone mapper's input. "Two stops over middle gray" means 0.72; "five stops over"
means 5.8. Every level in `highlight.rs` is stated this way, because it is the one reference
that holds at any exposure.

**Clipping.** What happens to a value the display cannot show. A channel that runs past white is
cut flat; once all three are cut, color and texture are both gone, and what is left is the
"flat white blob" in the report.

**Tone mapping and its shoulder.** The curve that maps the scene's range into the display's. Its
lower part (the toe) and middle pass values through nearly as they are; its upper part, the
shoulder, bends ever-brighter input toward white, approaching it without reaching it. The garden uses
Khronos PBR Neutral, chosen so that base colors come out as authored
(`docs/research/2026-12-13-zen-garden.md`). Its shoulder starts at 0.76 and is short: an input of
2.0 already comes out at 0.96, and a desaturation term pulls bright colors toward white as they
climb, so a warm light 4 stops over middle gray stays warm and one 10 stops over turns white.

**Bloom.** The glow that spreads round a bright thing, as light scatters in a lens and in the eye.
Bevy's `Bloom::NATURAL` is energy-conserving: it scatters about 15 percent of every pixel into a
blurred pyramid, with no threshold, so a source's halo is in proportion to how bright the source
is. A candle drawn at 3,000 (about 14 stops over) made a halo a hand wide; drawn at 5.8 it makes a
soft glow round the flame.

**Scene-referred and display-referred.** Scene-referred values are the light in the world, in
physical units (lux, cd/m2, lumens), before any exposure or tone mapping. Display-referred values
are what goes to the screen, from 0 to 1 after the tone mapper (or, in Bevy, the tone mapper's
input once exposure has been applied, which is where we set our levels). The lit garden is
scene-referred. The moon's disc and the stars are unlit materials drawn in display terms. The
candle flame and its light were scene-referred.

**Exposure weight.** How much of a change of exposure reaches an emitter: weight 1 is physical (it
brightens on screen stop for stop as the camera opens up), weight 0 is exposure-locked (it holds
the same brightness on screen at any exposure). Unity HDRP and Unreal both offer this for exactly
our problem (below). Bevy has it too: `StandardMaterial::emissive_exposure_weight`, which
defaults to 0, so an emissive set in "physical" nits without touching it is in fact a display
value.

**Local adaptation.** The eye does not adapt to a scene as a whole. Each part of the retina
adapts to the light falling on it, so a person at a lantern at night sees the stone inside the
firebox and the moonlit grass beyond it, a range no single camera exposure holds. Local tone
mapping imitates this: it exposes each region of the frame for itself, smoothly.

## What engines, film and photographers do

**Unity HDRP, emission Exposure Weight.** A float from 0 to 1 on emissive materials (and the
Shader Graph Emission node). The node's generated code blends
`lerp(hdrColor * inverseExposureMultiplier, hdrColor, exposureWeight)`: at 0 the emission is
divided by the camera's exposure, so it keeps its brightness on screen; at 1 it is physical.
<https://docs.unity3d.com/Packages/com.unity.shadergraph@14.0/manual/Emission-Node.html>

**Unreal, Inverse Exposure Blend.** A property of point, spot and rect lights: "Blends between the
light's intensity and its intensity divided by exposure", meant to keep gameplay lights at a
steady brightness as exposure changes. Materials get the same through the EyeAdaptationInverse
function, which scales an emissive by the inverse of the current exposure, blended by an alpha.
<https://dev.epicgames.com/documentation/unreal-engine/light-properties-in-unreal-engine>,
<https://dev.epicgames.com/documentation/unreal-engine/BlueprintAPI/Rendering/Lighting/SetInverseExposureBlend>.
We could not open the EyeAdaptationInverse page itself; its inputs are from a forum thread and
an issue report, not checked against the source.

**Both blend in linear light.** A linear blend between two values nine stops apart is ruled by
the larger one: at weight 0.5 the result is within a stop of the brighter end. We blend in stops
instead, which is how the eye judges brightness. We also add a ceiling, which neither engine
has as such: the night's exposure is the case where a physical emitter is fine all day and
wrong only at the far end.

**Tone mappers' shoulders.** Khronos PBR Neutral (the spec,
<https://github.com/KhronosGroup/ToneMapping/tree/main/PBR_Neutral>) is linear and invertible up to
0.76, then compresses with `1 - (1 - Ks)^2 / (p + 1 - 2 Ks)` and desaturates toward white at a
rate of 0.15. AgX (<https://github.com/EaryChow/AgX>, Blender 4.0's default) is a sigmoid over
16.5 stops, about 6.5 of them above middle gray, and desaturates the brightest colors on a path to
white. Tony McMapface (<https://github.com/h3r2tic/tony-mc-mapface>), Bevy's default, aims to be
"intentionally boring": close to the input where no compression is needed, hues kept, bright
colors desaturated selectively. All three take a light ten stops over middle gray to near white;
none rescues an emitter drawn three thousand times too bright. Bevy's `Tonemapping` docs:
<https://docs.rs/bevy/latest/bevy/core_pipeline/tonemapping/enum.Tonemapping.html>.

**Bloom.** Jimenez's bloom for Call of Duty: Advanced Warfare, the model for Bevy's, uses no
bright-pass threshold and composites at a low weight (around 0.04) so only the brightest pixels
show a visible glow (<https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare/>).
Bevy's `NATURAL` preset is energy-conserving with intensity 0.15 and no threshold; `OLD_SCHOOL`
is additive with a 0.6 threshold (<https://docs.rs/bevy/latest/bevy/post_process/bloom/struct.Bloom.html>).
We found no published practice of changing bloom with the time of day.

**Local tone mapping.** Ghost of Tsushima's night (Patry, "Real-Time Samurai Cinema", SIGGRAPH
2021, <https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html>) aims to
"maintain visibility while avoiding blow-outs" with a local tone mapper: a bilateral grid blended
with a wide Gaussian. Wronski's exposure fusion
(<https://bartwronski.com/2022/02/28/exposure-fusion-local-tonemapping-for-real-time-rendering/>)
blends several synthetic exposures through a Laplacian pyramid, and notes that a plain blur gave
"all kinds of ugly halo artifacts". Unreal 5.1 ships Local Exposure in its post-process volume.
Reinhard's photographic tone reproduction (2002,
<https://users.cs.utah.edu/docs/techreports/2002/pdf/UUCS-02-001.pdf>) is the classic form: divide
each pixel by its neighborhood's average, the darkroom's dodging and burning.

**Photographing the moon in a landscape.** NASA's guide gives the "Looney 11" rule (f/11, shutter
1/ISO) for the moon itself (<https://science.nasa.gov/moon/photography-guide>). That is roughly a
daylight exposure: the moon's face is sunlit rock, about 2,500 cd/m2, while the ground it lights
is around a thousandth of a cd/m2 (<https://en.wikipedia.org/wiki/Orders_of_magnitude_(luminance)>),
some 20 stops apart. No single frame holds both, so a landscape photograph either shows a white
disc or is two exposures blended. NASA's advice for a moon with a landscape is to shoot near
twilight, when the moon "is not much brighter than the sky". The maria are darker than the
highlands: albedos of about 5 to 8 percent against 9 to 12 (a pre-Apollo compilation, via a
secondary source), a ratio near 0.6.

## What we adopted and rejected

- Adopted: an exposure weight per emitter, as Unity and Unreal have, but blended in stops.
- Adopted: a ceiling on each emitter, approached along a soft shoulder a stop wide, so a value
  is untouched until it nears the ceiling. This is the "upper bound relative to the scene" the
  owner asked for: the ceiling is stated relative to middle gray at the current exposure, so it
  moves with the exposure.
- Adopted: lights capped the same way, by the level they give a white card at a stated distance
  (Unreal's inverse exposure blend, as a ceiling instead of a blend).
- Adopted: the moon as the photographer's blend. Its disc is drawn at the level a moon exposure
  would give (just under the tone mapper's shoulder), not the level the garden's exposure would,
  and a faint additive aureole carries the glow round it.
- Rejected: a local tone mapper. It is the right tool for the full problem, and the one way to see
  the firebox's stone and the moonlit meadow at once, but Bevy 0.20 has none, and a good one is a
  pyramid of passes with halo artifacts to tame (Wronski). Capping the emitters gets most of the
  benefit for a few lines of CPU code.
- Rejected for now: switching tone mapper at night. Measured below.
- Kept: `Bloom::NATURAL` at every hour. Energy-conserving bloom is in proportion to its source, so
  once the sources sit at the right level the glow does too. Measured below.

## The rule (`src/highlight.rs`)

Each emitter is an `Emitter { stops, weight, ceiling }`: where it sits at the day's exposure (EV 13),
in stops over middle gray; how much of a change of exposure reaches it; and the most it may ever
reach. Its level at exposure EV is `shoulder(stops + weight * (13 - EV), ceiling)`, where the
shoulder leaves values a stop under the ceiling alone and closes on the ceiling smoothly. Lights use
`capped_lumens(lumens, card_m, ceiling, ev)`. Each consumer reads the main camera's `Exposure`, so
the winter night's extra stop and photo mode are followed.

### The emitters, in stops over middle gray (tone mapper input in brackets)

| Emitter | Rule | Day, EV 13 | Golden hour, EV 12.0 | End of dusk, EV 10.8 | Full moon, EV 3.5 |
|---|---|---|---|---|---|
| Candle flame core, before | physical 40,000 cd/m2 | +4.5 (4.1) | +5.5 (8.0) | +6.7 (18.7) | +14.0 (2,961) |
| Candle flame core, after | physical, ceiling +5 | +4.4 (3.8) | +4.8 (4.9) | +4.9 (5.4) | +5.0 (5.8) |
| Candle light on a white card at 1 m, before | 2,500 to 10,000 lm | -4.8 | -2.2 | -0.6 | +6.7 |
| Candle light, after | same, ceiling +2.25 | -4.8 | -2.2 | -0.6 | +2.25 |
| Firefly speck, before | emissive 6,500, weight 0 | (hidden) | +15.1 | +15.1 | +15.1 |
| Firefly speck, after | locked +7 | (hidden) | +7 | +7 | +7 |
| Uplight lens, before | emissive 30,000, weight 0 | (off) | +15.6 (fading in) | +17.3 | +17.3 |
| Uplight lens, after | locked +4.5 | (off) | +2.8 (fading in) | +4.5 | +4.5 |
| Uplight beam on a card at 3 m, before | 180,000 lm | (off) | -4.1 (fading in) | -1.6 | +7.7 |
| Uplight beam, after | same, ceiling +6 | (off) | -4.1 (fading in) | -1.6 | +5.9 |
| Moon disc, before | display 2.4, added to the sky | | | +3.2 | +3.7 |
| Moon disc, after | display 1.6, solid, at 760 m | | | +2.7 | +3.2 |

At the day's exposure only the flame moves, by a tenth of a stop. Everything below each ceiling's
shoulder is untouched, which is why the day and the golden hour keep their look.

### Measured on the frames

Share of the frame with any channel at 250 or more. The first pass had the candle's ceiling at
+1.5, the uplights' at +6.5 and the moon disc added at 0.95; the final build has +2.25, +6 and
the solid disc at 1.6.

| View | Before | First pass | Final |
|---|---|---|---|
| Night, camera 7 (the snow-viewing lantern close) | 2.02 % | 0.06 % | 0.18 % |
| Night, camera 12 (moon and pond) | 0.49 % | 0.02 % | 0.02 % |
| Night, camera 4 (bridge and sakura) | 0.35 % | 0.20 % | 0.14 % |
| Winter night, camera 7 | not shot | not shot | 0.12 % |
| Night, camera 5 | not shot | not shot | 0.17 % |
| Golden hour (dusk 0.7), camera 4 | not shot | not shot | 0.00 % |
| Dusk 0.6, camera 4 | not shot | not shot | 0.00 % |
| Day, camera 4 | not shot | not shot | 0.05 % |

At dusk 0.6 the garden still reads as late afternoon, a little before the golden hour; the blue
hour in this build sits nearer dusk 1 with night 0. The day and golden-hour frames match the
live look by eye: the rule moves nothing below the ceilings' shoulders.

Inside the snow-viewing lantern's firebox at camera 7, 15 percent of the pixels were clipped
white before and 0.1 percent after; the ground round its foot fell from a mean of (221, 220, 156)
to (38, 40, 26), which lost the pool. The second pass raised the candle's ceiling to +2.25
(1.7 times the light) to bring the pool back.
In the final build the firebox's walls read and the pool on the ground is warm and falls off
(ground median about (73, 76, 56)); under snow the same pool spreads wider and brighter without
clipping.

### The moon

The first pass applied the patch from the fixes lane (the disc at 0.95, an additive aureole). At
camera 12 the face still came out a flat (230, 250, 241) with no maria. The cause was not the
disc: the moon's light is boosted 160 times for day for night, and Bevy's atmosphere scatters it
forward into a bright glow round the moon, about 0.5 to 0.7 in linear terms at the limb. The disc
was added onto that glow and summed past white. The second pass laid the disc over the sky with
alpha blending, raised it to 1.4 so its maria stand above the glow beside them, and cut the
aureole to a faint softening of the limb (0.1), since the atmosphere already draws the glow. At
camera 12 the blended disc did not show at all, though its mirror copy did show in the pond; we
did not find why (the cloud and sky passes that run after the transparent pass are the
suspects). The third pass drew the disc solid, as an alpha-masked surface in the opaque pass, at
500 m. It writes depth, so the sky pass treats it as a far object and lays only the air in front
of it over it. At camera 12 it showed its maria as gray patches on a pale face about 28 pixels
across, near (190, 225, 235), a little under the glow beside it. Being solid inside the cloud
dome (700 m), it hid the clouds that should cross it.

The fourth pass moved the disc to 760 m, outside the cloud dome and in front of the stars
(800 m), scaled so its angle holds, and the clouds pass in front of it again. There the face came
out a flat (208, 243, 248) at a disc brightness of 2.3, and again at 1.6 with the maria darkened
in the texture: the same flat value whatever we set, so it is not the disc we are seeing. The
cloud dome's thin ice veil (`clouds_v2_clouds2.wesl`) draws a diffraction aureole round each
directional light, about a degree wide, the size of the disc. It is lit by the moon's light,
which is boosted 160 times for day for night, so in front of the disc it adds about 2 in the
tone mapper's input, past white. A real aureole through cirrostratus is some ten thousand times
fainter than the moon's face; here it is brighter than the face we draw.

The same build with `--no-clouds` confirms it: the face reads at once, highlands about 220 in 8
bits and maria about 195, both well above the 140 to 160 of the sky round the disc, with the
maria plain. The atmosphere's own glow is the modest part; the cloud veil's aureole is the glare.

So the halo wins, and the disc cannot fix it: no display value for the disc shows maria under a
glow that is itself clipped. Bevy's atmosphere has no per-light control (`render_sky` and the
aerial view sum every directional light's color the same way), so its share of the glow cannot be
cut for the moon alone without forking `bevy_pbr`. The clouds' share can: the fix belongs in the
cloud shader, which should light its aureole and halo with the moon's real light (the moon's
`MOON_GAIN` divided out) rather than the boosted light the garden needs. The lane left that
file to the clouds work; at merge the main session made the change: `GLARE_NIGHT` = 0.1 scales
the veil's aureole and halo by night (`ice_phase` takes the share; the broad remainder keeps its
full weight, and by day nothing changes). With it, camera 12 at full moon shows the disc through
the veil at a peak of (193, 233, 245), brighter than the sky beside it and below white, with the
maria faint but readable. The moon's light on the garden is unchanged throughout.

### Tone mapper and bloom

We kept Khronos PBR Neutral at every hour and `Bloom::NATURAL` unchanged. Bevy's `Tonemapping` is
a per-camera choice of shader, so a blend from PBR Neutral by day to AgX at night would need a
custom tone mapping pass running both curves; a switch at a set hour would jump. Once the emitters
sit under their ceilings the frames clip in well under a percent of their pixels, and the warm
lights stay warm, so the shoulder is no longer what fails. AgX would also change every color in
the night garden, which the day look was built to avoid. Energy-conserving bloom follows its
source, so with the sources capped the glows came down with them; we saw no case for changing
bloom with the hour.


## Weak points

- One point light per lantern cannot light both the firebox's walls (a seventh of a meter away)
  and the ground (a meter away) at their own levels: that is a 50-fold inverse-square ratio. The
  ceiling picks a balance. A real fix is local tone mapping (Patry, Wronski) or a second, dimmer
  light for the pool placed outside the firebox, with the firebox's own light kept small.
- The candle's light still passes through the lantern's stone (its shadows are off for cost), so
  the pool is round rather than shaped by the firebox's openings.
- The moon's wide glow is the atmosphere scattering the boosted moonlight. We cannot dim it
  without dimming the moon's light on the garden, which this lane was asked to keep.
- The veil's night share (`GLARE_NIGHT` = 0.1) is set by one look at camera 12. The maria read
  faint; a thicker veil in front of the disc would still wash them out.
- The disc's limb is a hard alpha mask, softened only by anti-aliasing and the faint aureole. At
  1:1 in the `--no-clouds` frame it did not look stepped, so we added no soft limb.
- The flame's ceiling of +5 still leaves its core a warm near-white, as a photograph would show
  it, and the firefly specks are allowed +7 so their few pixels can bloom: these are the only
  things that reach the tone mapper's top.
- The uplights' ceiling overrides the yozakura lane's tuning by eye at night by about 1.8 stops,
  judged on camera 4 alone. It should be checked against camera 4 and the pond view together.
- `capped_lumens` assumes a point light's spread; a spot's beam is brighter inside its cone, so
  the uplights' "card" is a calibration number, not a measurement.

