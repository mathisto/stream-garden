# Small fixes: snow, fireflies and mist in the wind, moon caustics (2026-12-16)

Four polish items from the ranked plan. The first, the moon's face, moved to the highlights lane partway
through (it owns the moon disc, the lanterns, the tone mapper and bloom); what we found is recorded below so
that lane can start from it. The other three make the snow, the fireflies and the river mist ride the garden's
one wind (`src/wind.rs`, `docs/research/2026-12-16-wind.md`), and check the moon's caustics.

## The moon's face (handed over)

The disc is an unlit billboard, so it skips the camera's exposure, and it drew at 2.4 in display units. Khronos
PBR Neutral, the garden's tone mapper, passes values up to 0.76 straight through and squeezes everything above
toward white: the highlands came out at about 0.97 and the maria, whose texture is about half as bright, at
about 0.91. The face was white before `Bloom::NATURAL` spread it. The maria's full-moon normal albedo is 5 to
8 percent against the highlands' 9 to 12, a ratio near 0.6, so the face needs its highlands below the shoulder
to show it. Our attempt, never built, drew the disc at 0.95 (highlands near 0.87, maria near 0.45) and put the glow
in a separate additive aureole, zero inside the limb so the seas stay clean. It is saved as
`.scratch/lanes/fixes/moon_attempt.patch`; `moon.rs` in this lane is the live copy.

## Snow in the gusts

The flakes are placed by a stateless vertex shader (`assets/shaders/snowfall_fixes.wesl`, a copy of
`snowfall.wesl`): each flake's place is a function of its hash and the clock, wrapped round a box that follows
the eye. They drifted at a fixed 0.35 m/s along `wind::DIRECTION`. A changing wind cannot scale that
drift, since every flake's place would jump; the rain lane hit the same wall and leaned its streaks instead.

A snowflake weighs so little that it takes up the air's speed within about a tenth of a second (its fall speed
over g), so its sideways travel is the wind's velocity integrated along its path. The wind is frozen
turbulence: the breeze's swells and the gust fronts are fixed shapes carried at the mean speed. Over a flake's
own fall, from the moment it entered the top of the box, that integral has a closed form. The swells integrate
to cosines; each front's profile, a Gaussian leading edge and an exponential tail, integrates to an error
function and an exponential. The shader sums them over the fronts that pass the flake in its fall, up to 15 of
them, and the integral starts at zero where the flake enters the box, inside the top face's fade. From then on
the flake's velocity is the wind's where it is, so:

- flakes drift on the breeze at 0.4 m/s on average (`RIDE`, 0.28 of the wind among the trees, for the
  sheltered air near the ground);
- a gust front speeds them up by about 1 m/s as it reaches them, flake by flake, so the front shows as a band
  of slanting snow crossing the box at 2.4 m/s;
- its spilling air turns them sideways, and in the gust their tumbling circles widen and lift (eddies).

The push is worked out twice: once where the mean drift alone puts the flake, then where that push has
carried it, at the pace it has been going, so the flake meets the gust when the grass under it does.
Where the mean-drift place wraps round the box the push is worked out somewhere new; the flake fades out in
the outer 12 percent of the box there, as it already did at the faces.

Two tests check the closed form against the wind module itself (`snowfall::tests`). Integrated step by step
along a flake's path over a 16 s fall, `wind::velocity` agrees with the closed form to within 8 percent at five
points and times (the wind adds overlapping fronts as 1 - (1 - a)(1 - b), the closed form sums them). And a
flake's push grows at the wind's velocity where it is now, to 0.1 m/s.

The cost is in the vertex stage of the transparent pass, where the snow draws: 0.115 ms before and 0.127 ms
after at camera 1 in winter (`--bench 1 --passes`, one run each, with the GPU shared by four other lanes and a
game, so the 0.012 ms is within noise). A still shows the flakes drawn as before; the gusts show only in motion.

## Fireflies in the wind

A firefly flies its slow round about its home. It now hangs downwind of that round by a third of a second of
the wind's speed at its height (`LOW_AIR`, 0.55 of the wind among the trees, from a log wind profile over grass
at 0.3 to 1.5 m): about 0.25 m in the mean breeze, a meter in a full gust. A gust pushes it off over 0.6 s and
it works back over 2.5 s. Each has a nerve, the gust (0 to 1) it settles into the grass at, from 0.3 to 0.85;
in a strong front the timid ones drop 30 cm and go dark over 0.8 s, and come out again over 4 s once it has
passed. The nerve comes from a stream of numbers of its own, so every firefly keeps its round and its flashes.
The firefly's brightness is the highlights lane's; this lane only multiplies it by how far the firefly has
settled.

We found no field study that measures firefly flight against wind speed; the general literature lists wind
among the factors (Forests 16, 1545), and the brief asks for the calm-air behavior, so the numbers above are
set to read well, not measured.

## The mist on the breeze

The river mist's density texture slid along the river at a fixed 0.12 m/s. It now moves with the wind's
along-river velocity, averaged at three points down the river and scaled by `MIST_RIDE` (0.085): 0.12 m/s in
the mean breeze, up to about three times that while a gust front passes. Every reach shares the one drift, so
the noise still runs on from box to box, and the drift wraps once a reach, where the noise repeats, so it stays
precise. The mist drifts along the river only: the boxes fade at their sides, and a drift across them would
slide the fade into view. The pond's box stays put, as before. The change is the box offset in `mist::drift`
alone; the haze (`Air`) is another lane's.

## Moon caustics

Not shown yet, and not boosted. `caustic_light` in `water_light.wesl` adds each directional light's pattern
in proportion to that light's own direct light on the bed, so the net's contrast under the moon is the same
fraction it is under the sun; it is faint only where the moonlit bed itself is dark. At night the sun is below
the 0.02 cutoff, so a night-only gain in `caustics.rs` would act on the moon alone without touching the water
shaders, but a brighter net than the light that makes it has no physical basis, so we left `CAUSTIC_GAIN` as
it is.

We looked for a view at `--night 1`. Camera 2 now sits inside a sakura crown, so its night shot shows only
blossom. A view placed by hand just above the second step's crest, looking down and downstream with the moon
behind it (`--view 9.3,2.6,3.0,10.6,1.55,3.3`), shows the crest and its foam, and the foam scatters the light
before it can focus. The shot with `RILL_CAUSTICS=0` differs from it by 0.7 percent in mean luminance, inside
the two runs' own difference (they stopped at 71 and 84 simulated seconds), so it proves nothing either way.
The moon is 15 degrees up, upstream, so each step's lip shades the pool below it for about four times the
drop; the place to look is the downstream half of a pool, with no foam, from above and looking downstream. We
ran out of shots before trying one.


## Adopted and rejected

| Idea | Verdict | Why |
|---|---|---|
| Closed-form wind integral over each flake's fall | Adopted | Stateless, exact for the frozen field, no buffer or compute pass |
| A compute pass that steps every flake, as the petals do | Rejected | A storage buffer, a pass and a prewarm for 14,000 flakes, for the same motion |
| Scaling the drift by the gust at the eye | Rejected | Every flake jumps when the gust changes, as the rain lane found |
| Per-box mist drift from the local wind | Rejected | Neighboring boxes drift apart and the seams show |
| Fireflies that vanish outright in a gust | Rejected | Real ones settle and stop flashing; a fade and a drop reads as that |

## Sources

- Lunar normal albedo at full moon, maria 5 to 8 percent, highlands 9 to 12: Pre-Apollo Exploration of the
  Moon, <https://wgbis.ces.iisc.ac.in/envis/Remote/section193.htm>; USGS, Pohn and Wildey,
  <https://pubs.usgs.gov/pp/0599e/report.pdf>.
- Jensen et al., "A Physically-Based Night Sky Model," SIGGRAPH 2001 (the moon as albedo-mapped geometry):
  <https://graphics.ucsd.edu/~henrik/papers/nightsky/>.
- Winitzki, "A handy approximation for the error function and its inverse" (2008), the erf used in the shader.
- Firefly activity and environmental factors: Forests 16, 1545,
  <https://mdpi-res.com/d_attachment/forests/forests-16-01545/article_deploy/forests-16-01545.pdf>.
- Taylor's frozen turbulence and the garden's wind field: `docs/research/2026-12-16-wind.md`.
