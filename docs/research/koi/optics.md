# Koi seen through still pond water: optics, Bevy 0.20.1 capabilities, techniques, plan

Scope: garden pond in `C:\Users\mathisto\projects\rill`, ~0.4 m deep, koi 2 to 15 cm under the surface, silt floor.
Read-only research; nothing was built or run. Bevy sources are under
`C:\Users\mathisto\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\` (abbreviated `bevy_pbr/` below).

Claim labels: **[code]** read in source at the cited line; **[web]** from a cited page (search results, not full-page
reads); **[calc]** our arithmetic, reproducible from the stated formula; **[est]** engineering estimate or recalled
figure, not verified, treat as a starting value to tune.

---

## 0. What the project does now

- Water is a flat fan mesh with `StandardMaterial` `specular_transmission 0.95`, `thickness 0.06`, `ior 1.33`,
  `attenuation_distance 0.12`, `attenuation_color srgb(0.45,0.52,0.36)`, `perceptual_roughness 0.05`
  [code] `src/pond.rs:230-248`. `NotShadowCaster` on the sheet [code] `src/pond.rs:253`.
- The comment records the pad ghost: at thickness 0.35 each lily pad showed a refracted second copy
  [code] `src/pond.rs:241-243`.
- `reflect.rs` wraps it as `ExtendedMaterial<StandardMaterial, PondExt>` with `pond.wesl` as fragment shader
  [code] `src/reflect.rs:30-51`. The mirror camera is the main camera reflected through the water plane with an
  oblique near plane so nothing under the water reaches the mirror image [code] `src/reflect.rs:5-9, 205`.
- `pond.wesl` calls `apply_pbr_lighting` twice (with and without specular), takes the difference as the sky/sun glint,
  adds the mirror image times Schlick Fresnel (F0 0.02) and a sub-millimeter sine wobble to the mirror UV
  [code] `assets/shaders/pond.wesl:30-73`. It does not touch the transmission term: refraction and tint are still
  Bevy's stock code. Ripple normals, depth reads, caustics and per-fish handling are all absent.
- The koi are opaque, double-sided, roughness 0.45, vertex-colored [code] `src/pond.rs:408-419`. The kiss rings are
  alpha-blended annuli that grow to `RING_REACH` 0.55 m over `RING_LIFE` 4.5 s [code] `src/pond.rs:132-135, 482-520`.
- The camera carries `ScreenSpaceTransmission::default()` (1 step, Medium quality) and SSAO, which requires
  `DepthPrepass` and `NormalPrepass` [code] `src/main.rs:943, 946`; `bevy_pbr/src/ssao/mod.rs:113`. So the depth
  prepass already exists on the main camera. The prepass holds opaque geometry only: the project's own comment says
  the prepass "sees [the pond's bowl] without its water" [code] `src/main.rs:948`.
- The control panel feeds `attenuation_distance = clarity` and `attenuation_color = tint` [code] `src/panel.rs:143-144`.
  Any new clarity model should keep reading these two settings.

---

## 1. Physics

### 1.1 Apparent depth and displacement (n = 1.33)

- Normal view: apparent depth = real depth / n (0.75 d).
- Oblique view at angle `theta_a` from vertical: the ray leaves the surface at horizontal distance x = d tan(`theta_w`)
  from the fish, where sin(`theta_a`) = n sin(`theta_w`) (Snell). Apparent depth = d tan(`theta_w`) / tan(`theta_a`).
  Textbook form: <https://en.wikipedia.org/wiki/Snell%27s_law>. Numbers [calc], d = 10 cm:

| view angle from vertical | `theta_w` | apparent depth | image shift toward the viewer vs unrefracted placement |
|---|---|---|---|
| 0 deg | 0 | 7.5 cm | 0 |
| 30 deg | 22.1 | 7.0 cm | 2.0 cm |
| 45 deg | 32.1 | 6.3 cm | 3.7 cm |
| 60 deg | 40.6 | 4.9 cm | 8.7 cm |
| 70 deg | 44.9 | 3.6 cm | 17.5 cm |
| 80 deg | 47.8 | 1.9 cm | 46 cm |

  Shift = d (tan `theta_a` - tan `theta_w`). A garden viewer at 1.7 m height, 3 to 5 m away sits at about 60 to 70 deg, so
  a koi 10 cm down appears 9 to 17 cm closer than its true position and visibly shallower, up to half its body
  length of displacement. An opaque, unrefracted mesh is therefore wrong by about a third of a koi length at the
  distances where the pond is usually seen. This is the single largest geometric error, larger than ripple distortion.
- Critical angle asin(1/1.33) = 48.75 deg [calc]. Seen from above, rays inside water never exceed 48.75 deg, so the
  visible volume under any surface point is a cone of half-angle 48.75 deg: at depth d, the horizontal reach of
  what you can see through a surface point is 1.14 d. This is "Snell's window" from below; from above it appears as
  the displacement table. It matters for the koi only through the grazing-angle behavior (at grazing, only things
  within the 1.14 d cone are visible, and Fresnel is near 1, see 1.2).
- Rippled surface: a surface slope s (rad) tilts the exit ray by about (n-1)/n * s ... for small slopes the refracted
  ray rotates by roughly s(1 - 1/n)=0.25 s relative to the incident, so the lateral displacement of a point at depth d
  is about 0.25 s d / cos^2(theta_w) [est; small-angle Snell differentiation]. Example: slope 0.05 (2.9 deg, a
  1 mm by 4 cm ripple), d = 10 cm, 60 deg view: ~1.5 cm wobble of the fish's outline. Slope 0.01 (faint wind ripples):
  3 mm. Koi outlines under a living surface are visibly wavy at 1 to 3 cm amplitude, not mm.
  Ripple slopes of a "still" pond: amplitude 0.2 to 1 mm at wavelengths 3 to 10 cm gives slopes 0.01 to 0.1 [est].

### 1.2 Fresnel for water

- F0 = ((n-1)/(n+1))^2 = 0.0201 [calc]. Schlick: R = F0 + (1-F0)(1-cos)^5 [web]
  <https://en.wikipedia.org/wiki/Schlick%27s_approximation>. Values [calc] for angle from the surface normal:
  0 to 45 deg: 2.0 to 2.2 %; 60 deg: 5.1 %; 70 deg: 14 %; 80 deg: 40 %; 85 deg: 64 %. Exact (unpolarized) Fresnel is
  a little lower near grazing (about 35 % at 80 deg) [est], so Schlick overstates grazing reflection slightly.
- Practical consequence: viewed from 60 to 70 deg the surface is already reflecting 5 to 14 % of the sky, and the sky
  is 10 to 100 times brighter than a koi under green water, so the reflection can equal or exceed the koi's own light.
  The current shader applies this Fresnel to the mirror term already (`pond.wesl:51-53`), but Bevy's transmission
  term uses its own `1 - fresnel(F0, MinusNdotT)` on the exit side (`transmission.wesl:65-69`), i.e. the transmitted
  fraction is computed from the exit angle, not the entry angle, so the koi's visibility is not tied to the same
  Fresnel as the mirror. At steep views the error is under 3 %; it matters only toward grazing.

### 1.3 Attenuation and color in green pond water

- Secchi depth (SD) guidance for managed ponds [web]: under 20 cm too turbid; 30 to 45 cm "good" for phytoplankton
  ponds; about 46 cm (18 in) ideal; under 30 cm (12 in) "too green"
  <https://extension.psu.edu/murky-waters-getting-to-the-bottom-of-pond-clarity-issues>,
  <https://haywood.ces.ncsu.edu/carp-pond-management/secchi-disk-and-phytoplankton-bloom-management/>,
  <https://hgic.clemson.edu/factsheet/recreational-pond-chemistry/>. A garden koi pond with a filter is typically
  0.5 to 1+ m (clear), a green-water pond 0.15 to 0.4 m [est]. Our pond: "0.5 to 1 m of visibility" per the code
  comment [code] `src/pond.rs:231`, so SD 0.5 to 1 m is the project's own intent; 0.3 to 0.5 m is "green and soupy".
- Convert SD to coefficients. Poole and Atkins: Kd ~ 1.7 / SD (downwelling diffuse attenuation) [est; widely quoted,
  see <https://en.wikipedia.org/wiki/Secchi_disk>]. The disk is seen over a down-and-up path, so its contrast fades as
  exp(-(c + Kd) z). Setting the visibility threshold near 2 % contrast at z = SD gives (c + Kd) ~ 3.9 / SD [calc,
  threshold is an assumption]. Per-centimeter vertical contrast retention for a koi at depth z, seen from above:

| SD | (c + Kd) | contrast kept at 5 cm | at 10 cm | at 15 cm | at 40 cm (floor) |
|---|---|---|---|---|---|
| 0.25 m | 15.6 /m | 46 % | 21 % | 10 % | 0.2 % |
| 0.4 m | 9.8 /m | 61 % | 38 % | 23 % | 2 % |
| 0.6 m | 6.5 /m | 72 % | 52 % | 38 % | 7 % |
| 1.0 m | 3.9 /m | 82 % | 68 % | 56 % | 21 % |

  [calc]. For a vertical path, slanted views divide by cos(theta_w) on the return leg, so at 60 deg view the upward
  leg is 1.3x longer: contrast kept drops further (SD 0.4, 10 cm: 38 % to about 33 %).
  These are dimmer than most game water: koi at 10 cm in SD 0.4 m water keep about a third of their contrast and
  sit in a haze of the water color. At SD 0.4 the floor at 40 cm is just visible (2 %): it should read as "dark green
  depth", not as a textured bed.
- Color: pure water absorbs red first (Pope and Fry 1997; a(550 nm) about 0.06 /m, a(600) about 0.2 /m, a(650)
  about 0.34 /m, a(700) about 0.65 /m [est from recalled table; table at
  <https://omlc.org/spectra/water/abs/pope97.html>]). Over 10 cm, pure water removes only 3 % of red, so at pond
  scale the color is set by particles, not by the water. Phytoplankton absorb blue (about 440 nm) and red (about
  675 nm) and scatter/transmit green; dissolved organic matter (tea-colored CDOM) absorbs blue strongly and adds
  yellow-brown. Eutrophic green water: a(440) of several /m, a(550) near 0.5 to 1 /m, scattering b of 2 to 8 /m
  [est; consistent with SD 0.2 to 0.5 m]. Net effect to implement: per-channel absorption (R > B > G ordering for green
  water; yellowish-brown when CDOM dominates: B > R > G) plus a strong forward-peaked scattering that adds a
  diffuse "veil" of water color to everything underwater (the veil is what looks like depth, and it is lit by the
  sky/sun, so it is brighter in sun than in shade).
- Standard model (Beer-Lambert absorption plus single-scatter veil), as in Unreal's Single Layer Water and
  in most game water: color = scene * exp(-sigma_t * L) + veil * (1 - exp(-sigma_s * L)), L the path length
  [web: <https://dev.epicgames.com/documentation/en-us/unreal-engine/single-layer-water-shading-model-in-unreal-engine>].
  Suggested starting values for SD about 0.5 m (linear RGB, per meter) [est, tune by eye]: `sigma_t` about (9, 4, 7)
  with veil color about (0.05, 0.10, 0.04) linear at noon sky. This yields a 10 cm koi at about (0.40, 0.67, 0.50)
  of its color plus 0.10 veil weight, i.e. pale and greener, and a 20 cm koi mostly water color.
- Fish lose contrast and shift toward the water color with depth through exactly this equation:
  apparent = fish * T + veil * (1 - T) (the "airlight" model of Koschmieder, applied underwater). A single constant
  veil color does the job; no need for a full in-scatter integral at 15 cm.

### 1.4 Caustics, shadows, light on fish and floor

- A caustic is focused light from a curved surface patch. Thin-lens estimate for a sinusoidal ripple of amplitude a and
  wavelength L: curvature k = a (2 pi / L)^2, focal length in water f = n / ((n-1) k) [calc, thin curved interface].
  - a = 0.5 mm, L = 5 cm: k = 7.9 /m, f = 0.51 m: focuses near the 0.4 m floor.
  - a = 2 mm, L = 5 cm: k = 32 /m, f = 0.13 m: focuses at the koi's depth (5 to 15 cm).
  - a = 0.2 mm, L = 10 cm: k = 0.8 /m, f = 5 m: no caustic, only a gentle mottling.
  So caustics on koi require ripples of about 1 to 2 mm amplitude (a breeze), and the floor needs about 0.5 mm.
  A mirror-still pond has none; a pond with a fountain trickle or wind has them.
- Visibility depends on water clarity, not only the ripple: sun reaching the floor is attenuated by exp(-Kd z / cos)
  (SD 0.4, 40 cm: 18 %), the floor's silt albedo is about 0.05 to 0.1 [est], and what rises back is attenuated
  by the same water. Floor caustics are invisible below SD about 0.6 m. Caustic textures on fish (shallow, within
  10 cm: attenuation under 35 %) are the visible ones, plus on shallow rim stones and pad undersides.
- Intensity of caustics: bright lines reach 3 to 10 times the mean (rough rule from ripple focusing) [est]; averaged
  over a 1 cm koi texel in turbid water the contrast is a factor of about 1.5 to 2.
- The sun enters at 90 - elevation from vertical. At sun elevation 30 deg: `theta_a` = 60 deg, transmitted fraction
  1 - 0.051 = 0.95; at elevation 15 deg: 1 - 0.14 = 0.86 [calc]. Light is refracted to 40.6 deg (elev 30) so
  underwater shadows are steeper than air shadows.
- Fish shadow on the floor: at 30 deg sun elevation, a koi at 10 cm over a 40 cm floor throws its shadow
  0.30 m * tan 40.6 deg = 0.26 m laterally from the koi [calc]; the straight (unrefracted) path would put it at
  0.52 m. Its edge softness: sun's angular diameter 0.53 deg (0.4 deg in water) times 0.3 m = 2 mm geometric, but
  scattering in green water blurs it to centimeters; with SD below 0.5 m the floor contrast is about 2 % anyway.
  Conclusion: a faint, soft, offset smudge, not a shadow.
- Bevy shadow-map shadows do not know about water. The sun shadow lands at the unrefracted location (0.52 m instead
  of 0.26 m in the example), and is not attenuated. If the koi cast shadows (default `StandardMaterial` mesh does),
  the floor shows an unrealistically sharp, wrongly placed shadow. Options in section 4.

### 1.5 A fish near the surface: bow wave, wake, bulge

- Surface waves exist only above a minimum phase speed of 0.23 m/s (see 1.6). A koi cruising at 0.3 to 0.5 m/s
  (about 1 body length/s) is above that, but a body fully submerged by more than about its own height produces no
  surface wave train. Wave pattern strength decays as exp(-k h) with depth h.
- Froude number Fr = U / sqrt(g L) with L = 0.34 m: 0.4 m/s gives 0.22 [calc]. This is the slow regime where
  gravity-wave resistance is negligible. Kelvin's 19.47 deg wedge is a gravity-only deep-water result and the
  apparent angle shrinks at small Fr [web: <https://en.wikipedia.org/wiki/Kelvin_wake_pattern>;
  <https://cambridge.org/core/services/aop-cambridge-core/content/view/956E30D4CE68521965D5002009022198/S0022112021001932a.pdf/div-class-title-kelvin-wake-pattern-at-small-froude-numbers-div.pdf>].
  For small objects where capillarity matters, Moisy and Rabaud find a "Mach-like" wedge set by the minimum group
  velocity over the speed [web: <https://arxiv.org/pdf/1406.0422>]; that applies to objects that pierce the surface
  (a dorsal fin, a bill, a swimming bird), not a submerged fish.
- What a koi at 2 to 6 cm depth does to the surface [est]:
  1. A smooth bulge or dimple riding with it: Bernoulli head U^2 / (2 g) = 8 mm at 0.4 m/s at most, much less
     attenuated through the 2 to 6 cm of water: about 1 to 3 mm, a slope of 0.02 to 0.06, the size of the body.
     It shows as a broad, smooth, slow distortion of the reflection and the refracted fish edge ahead of the head.
  2. A trailing tail-beat disturbance: the beating tail sheds vortices that upwell and flatten the ripple
     ("footprints": smooth round patches surrounded by rings of fine ripples), 5 to 15 cm wide, lasting 1 to 3 s.
  3. If a dorsal fin or the back breaks the surface: a small V wake (capillary-gravity, Mach-like), sharp
     cat's-paw ripples, and a visible meniscus bump.
- For game purposes: moving bump normal map under the fish (item 1), a short ring buffer of "footprint" patches
  (item 2), and a ring/V event when a fish rises within 1 cm (kiss, already modeled by `kiss_rings`).

### 1.6 Capillary-gravity waves at pond scale (for the plop)

- Dispersion (deep water, depth 0.4 m is deep for wavelengths under 0.8 m): omega^2 = g k + (sigma/rho) k^3,
  with sigma = 0.073 N/m, rho = 1000 kg/m^3 (sigma/rho = 7.3e-5 m^3/s^2). Phase speed c = omega/k. Group speed
  cg = (g + 3 (sigma/rho) k^2) / (2 omega). Minimum phase speed (4 g sigma / rho)^(1/4) = 0.23 m/s at
  wavelength 1.7 cm [web: <https://en.wikipedia.org/wiki/Capillary_wave>; <https://arxiv.org/pdf/1406.0422>;
  <https://farside.ph.utexas.edu/teaching/315/Waveshtml/node87.html>]. Minimum group speed about 0.18 m/s at
  wavelength about 4.4 cm [calc].
- Table of the dispersion [calc from the formulas above]:

| wavelength | phase speed c | group speed cg | amplitude decay 2 nu k^2 (nu = 1e-6) |
|---|---|---|---|
| 0.5 cm | 0.32 m/s | 0.45 m/s | 3.2 /s (gone in ~0.5 s) |
| 1.0 cm | 0.25 m/s | 0.31 m/s | 0.8 /s |
| 1.7 cm | 0.23 m/s | 0.26 m/s | 0.4 /s |
| 4.4 cm | 0.28 m/s | 0.18 m/s | 0.04 /s |
| 5 cm | 0.30 m/s | 0.18 m/s | 0.03 /s |
| 10 cm | 0.40 m/s | 0.21 m/s | 0.008 /s |
| 30 cm | 0.69 m/s | 0.34 m/s | 0.0009 /s |

  So no wave group moves slower than 0.18 m/s. A plop's ring system has an inner edge expanding at about 0.18 m/s
  (the strongest, longest-lived ring, wavelength 4 to 10 cm), a long trailing train of longer gravity waves behind
  and a fast, quickly-damped fan of fine capillary ripples (3 to 5 mm, 0.4 to 0.45 m/s) at the leading edge. The
  geometric spreading of ring waves goes as 1/sqrt(r). Rings seen by eye: leading edge 0.3 to 0.45 m/s for the first
  second (fine ripples, soft), a clear main ring about 0.2 to 0.3 m/s, followed by 2 to 4 trailing crests about
  3 to 6 cm apart. After 4.5 s the main ring is 0.8 to 1.3 m out: larger than `RING_REACH` 0.55 m in
  `pond.rs:135`, which expands as a decelerating ease-out. The existing kiss ring (0.55 m in 4.5 s, mean 0.12 m/s)
  is too slow for the model; a gentle koi kiss makes a much smaller wave (wavelengths 1 to 3 cm), where
  cg is 0.26 to 0.3 m/s, so rings should reach 0.5 m in about 2 s and die by 3 s from damping.
- Plop event (stone 5 to 8 cm, 0.2 to 0.5 kg, dropped 0.3 to 1 m: impact speed sqrt(2 g h) = 2.4 to 4.4 m/s) [est]:
  1. t = 0 to 0.05 s: impact flash of foam/aeration (white), a crown (thin raised annular sheet, 3 to 6 cm high,
     radius 1.5 to 2 stone radii) rising and falling over about 0.15 s; spray droplets, a few at up to 20 to 30 cm.
  2. t = 0.05 to 0.3 s: the cavity collapse time scales as sqrt(R/g) = 0.07 s for R = 5 cm [calc], then a vertical
     Worthington jet rises 8 to 15 cm [est] and falls by about 0.3 to 0.4 s, often with a second smaller
     rebound. A stone without a smooth surface makes a "kerplunk" with a pronounced jet.
  3. t >= 0.1 s: ring system as above; amplitude of the first crest 3 to 6 mm at r = 10 cm, falling as 1/sqrt(r)
     and by damping. Bubbles from the entrained air rise and burst for 0.5 to 2 s (tiny rings).
- Sound and the koi signal: the impact makes a sound in water that arrives essentially instantly (c about 1480 m/s),
  and the lateral line senses near-field water motion within about 1 to 2 body lengths (0 to 200 Hz) [est]; koi hear
  to about 3 kHz via the Weberian apparatus [est]. Signal design: emit `Plop { pos, t0, energy }`; koi within the
  pond react at t0 + (distance / 1480) (instant): C-start flee away from pos, weighted by 1/distance; surface-feeding
  koi are also alarmed when the ring arrives (distance / 0.2 to 0.3 m/s: 2 to 5 s later for a 0.6 to 1 m pond), the
  rings give a clear secondary cue for the player. The same event list drives the visual, so there is one source
  of truth.

---

## 2. What Bevy 0.20.1 does

All line numbers are in `bevy_pbr-0.20.1/src/`.

### 2.1 Screen-space transmission, step by step

1. The camera needs `ScreenSpaceTransmission`; materials with `specular_transmission > 0` go in the `Transmissive3d`
   phase after the opaque pass [code] `transmission/mod.rs:44-55`. Before drawing them, the node copies the camera's
   main color texture into `ViewTransmissionTexture` (one full-resolution `copy_texture_to_texture` per step; steps
   default 1) [code] `transmission/node.rs:68-82`. The texture therefore contains every opaque and alpha-mask
   pixel (sky, grass, pads, stones, koi, silt) but not blended (`Transparent3d`) things such as the kiss rings.
2. In the fragment, `specular_transmissive_light()` computes the refracted direction T by Snell with eta = 1/ior
   (`transmission.wesl:29-37`), an exit point `world_position + T * thickness` (`transmission.wesl:40`), projects the
   exit point to screen, and samples the copy there (`transmission.wesl:43-50`). So yes: it does offset the screen
   sample by a refracted ray times `thickness`, which is a constant in meters from the material, not the water
   depth. A planar sheet at thickness t shifts the sample by about t * tan(theta_w) in world units along the view
   direction at the surface plane. At t = 0.06 and 60 deg view that is 5 cm toward the viewer's far side at the
   surface plane, but the content sampled is located at the surface or deeper; for a point on the silt 40 cm below the
   surface the true shift would be 34 cm, so the silt and the fish receive the same small shift.
3. The sample is then tinted and Fresnel-weighted: `F * specular_transmissive_color * background`, where F is
   `1 - fresnel(F0, MinusNdotT)` and the color is `specular_transmission * base_color`
   (`transmission.wesl:65-72`; `pbr_functions.wesl:343`).
4. Tint: after that, `transmitted_light *= pow(attenuation_color, thickness / attenuation_distance)` (Beer's law with
   the constant `thickness`, not the depth behind) [code] `pbr_functions.wesl:838-844`. `attenuation_color` is
   converted to linear before upload [code] `pbr_material.rs:1235`; so `srgb(0.45, 0.52, 0.36)` is linear about
   (0.17, 0.23, 0.11), and with thickness / distance = 0.5 the net multiplier is linear about (0.41, 0.48, 0.33)
   [calc]. It is not view dependent apart from the exit-side Fresnel F (view dependence from the angle that enters
   T and the shift). Every pixel of the water gets the identical tint, whether what it shows is a koi at 3 cm
   or silt at 40 cm. That is the root limitation: there is no depth-dependent attenuation in the stock code.
5. Environment light is refracted with the same `thickness` (`pbr_functions.wesl:775-781`), used where the screen
   sample has `a = 0` (the mix at `transmission.wesl:72`).

### 2.2 Why the lily pads doubled

The sampled point is the water surface point shifted by T * thickness. The pads float at the water level, at or above
the surface, and the shifted lookup lands on pad pixels when the water pixel lies within the shift of a pad.
The built-in guard only rejects samples nearer to the camera than the water fragment
(`prepass_depth(...) > frag_coord.z` in reversed-Z) [code] `transmission.wesl:83-86` (non-rough path) and
`transmission.wesl:171-175` (rough path). A pad at the water's own depth is not nearer, so it is accepted and
appears as a ghost shifted by about t * tan(theta_w): at 0.35 m that is 20 to 30 cm, a clear second pad; at 0.06 m
it is 3 to 5 cm and merges with the pad's edge. This is the "lily pad ghost" in the brief, caused by using a global
thickness against content that lies at or above the surface. The pond comment's fix (thin the water and let the
tint do the work) is why the koi currently show almost no refraction displacement (see table 1.1: expected 9 to
17 cm).

Also note: at roughness 0.05, `ior_corrected_roughness = roughness * clamp(2 ior - 2, 0, 1)` is 0.033 (nonzero,
`transmission.wesl:23-25`), so the code takes the blurred path with 8 spiral taps (Medium quality) and a depth-prepass
load for each tap [code] `transmission.wesl:54-60, 95-176`; `transmission/mod.rs:110-139`. The blur radius is
`roughness^2 / view_z` = about 0.001 / `view_z` (negligible), so the 8 taps buy nothing at this roughness. Setting the
material's transmission roughness to 0 would use the single-tap path (`transmission.wesl:56-58`).

### 2.3 Can Bevy know the water column behind the surface?

Not in the stock material: the only inputs are `thickness` and `attenuation_distance`. But a custom fragment
(our `pond.wesl`) can compute it:

- The main camera has the depth prepass (SSAO requires it) [code] `src/main.rs:946`;
  `bevy_pbr/src/ssao/mod.rs:113`. In the water fragment, `prepass_utils::prepass_depth(in.position, 0u)` returns the
  opaque depth at that pixel [code] `prepass/utils.wesl:4-9`; the water is transmissive and therefore not in the
  prepass [code] `src/main.rs:948`. Convert to linear view depth with `depth_ndc_to_view_z`
  [code] `render/view_transformations.wesl:169-177`. The view-ray length through water to the opaque thing behind it is
  `(z_behind - z_surface) / cos(view angle to the camera axis)`, that is the difference of view-space distances along
  the pixel ray; in world terms, `length(world_position_behind - world_position_surface)` reconstructed from the
  depth. Result: water-column length L per pixel (0 where a pad covers the surface or where land is at the surface;
  0.02 to 0.15 over a koi; 0.4 m over silt). Then Beer-Lambert and the veil use L per pixel.
- The transmission texture is bound in the view bind group at `@group(0) @binding(24)` when the pipeline key
  `VIEW_TRANSMISSION_TEXTURE` is set [code] `render/mesh_view_bindings.wesl:83-84`, so our own shader can sample
  `view_transmission_texture` itself and substitute its own offset instead of using the stock `pbr_input` path.
  That requires the material to keep `specular_transmission > 0` and the camera to keep `ScreenSpaceTransmission`.
- Caveat: the water depth at a pixel is the depth of the first opaque surface along the pixel ray (unrefracted ray).
  For the refracted ray the true depth differs (the ray bends toward the vertical). One correction pass
  (resample the depth at the refracted UV, once) is enough.
- Cost [est]: the copy of the main color target (1 per frame, at 1440p HDR RGBA16F about 30 MB read and write, which is
  under 0.1 ms on a 5070 Ti class GPU), plus per water pixel: 8 transmission taps and 8 depth loads at present, or
  2 to 3 of each with a custom shader. Water covers a small fraction of the screen. Class: cheap to moderate.

### 2.4 Bevy examples and references

- `examples/3d/transmission.rs` (toggles the depth prepass `D` and TAA `T`; the depth prepass option exists to avoid
  refracting pixels in front of the exit point) [web: <https://docs.rs/bevy/0.17.3/src/transmission/transmission.rs.html>,
  <https://github.com/bevyengine/bevy/pull/8015>].
- `examples/3d/ssr.rs` water: `ExtendedMaterial` with `water_material.wgsl`, four overlaid scrolling normal maps for
  ripples (deferred only) [web: <https://docs.rs/bevy/0.17.1/src/ssr/ssr.rs.html>,
  <https://cocalc.com/github/bevyengine/bevy/blob/main/assets/shaders/water_material.wgsl>].
- `examples/3d/mirror.rs` is the source of `reflect.rs`'s oblique near plane [code] `src/reflect.rs:5-9`.
- `bevy_water` crate: dynamic waves; its roadmap lists a dynamic depth buffer for partly submerged objects as not yet
  done [web: <https://github.com/Neopallium/bevy_water>]. Nothing to adopt.

---

## 3. Techniques in games and graphics literature

1. **Depth-based absorption/scattering from the depth buffer** (Unreal Single Layer Water; Unity HDRP water; Crest;
   most shipped water). The water shader reads scene depth behind it, computes the distance through water, applies
   exp(-sigma L) to the refracted scene color, and adds a scattered veil. Unreal: "the volume function reads the depth
   and color below the surface before distorting those samples" [web:
   <https://dev.epicgames.com/documentation/en-us/unreal-engine/single-layer-water-shading-model-in-unreal-engine>].
   Adopt: this is section 4 step 2.
2. **Screen-space refraction with a normal-map offset and depth masking.** Offset the scene-color lookup by the surface
   normal's `xz` times a strength, then re-read depth at the offset UV; if the sample is nearer than the water surface
   (an object in front of or above it), fall back to the undisplaced sample. This is the standard "no refracting
   things above the water" fix [web: <https://github.com/bevyengine/bevy/pull/8015> for the Bevy equivalent;
   Unreal and Unity docs say the same for their refraction]. Our situation is worse than the standard case because pads
   are exactly at surface depth, so a depth difference alone cannot reject them; make the offset proportional to the
   column length L (zero where L is 0, as under a pad) and reject samples whose depth is within about 1 to 2 cm of the
   surface or nearer. Adopt both.
3. **Per-object underwater fog in the object's own shader** (cheap and robust). Each submerged mesh knows the water
   level (uniform), its fragment world y, and the view direction; the shader computes the path through water from
   `max(level - world_y, 0)` along the view ray and applies Beer-Lambert plus veil. It reads no depth buffer, so screen-space
   artifacts cannot occur, and it works in the mirror camera and in the shadow pass, and the fish can be refracted too (see 5 below).
   Used widely for submerged props in Unity/Unreal projects (Unity ShaderGraph "underwater fog" subgraphs, UE
   "water-aware materials" reading the water-level MPC) [web: general practice; no single canonical source]. Adopt.
4. **Projected animated caustics.** Two standard approaches: (a) a tiling animated caustic texture (procedural or
   baked) projected along the refracted sun direction onto receiving surfaces, with the sampled intensity modulated by
   depth and attenuated; the receiver's shader does it [web: GPU Gems ch. 2, "Rendering Water Caustics",
   <https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-2-rendering-water-caustics>;
   Sanchez-Crespo "Inexpensive Underwater Caustics Using Cg"
   <https://gamedeveloper.com/programming/inexpensive-underwater-caustics-using-cg>]; (b) compute the caustic from
   the actual surface heightfield by mapping the area of each refracted patch: Evan Wallace's WebGL Water
   [web: <https://medium.com/@evanwallace/rendering-realtime-caustics-in-webgl-2a99a29a0b2c>,
   demo <https://madebyevan.com/webgl-water>], which also simulates the ripples on the GPU (heightfield, ping-pong
   float targets) and draws the refraction of the pool walls. (b) is the more correct and ties ripples, refraction
   and caustics to the same height field; (a) is the cheap, controllable one. With the geometry here (surface
   heightfield 1 to 2 mm, caustics seen on koi only), (a) is enough and (b) is optional.
5. **Refracting the fish itself:** since the fish mesh is ours, we can move its vertices to their apparent position
   in the vertex shader (per-vertex `dx = d (tan theta_a - tan theta_w)` along the view direction, from the
   unrefracted eye ray). It is exact for a flat surface, costs nothing, and produces correct occlusion by the real
   water surface. The only wrong cases are the fish seen partly through the pond edge, and a rippled surface
   (add the slope term from 1.1). Because the fish is a mesh, the pad ghost cannot occur and the mirror camera can
   skip it with the same trick (render layer) as now. An alternative that avoids moving geometry is the water's
   screen-space offset applied only over the fish via the depth-aware thickness (2 above): visually similar with a few
   artifacts at fish silhouettes. we recommend the vertex approach for the fish and the depth-aware offset for the floor.
   Caution: vertex displacement toward the viewer alters shadow-map and prepass positions unless the same function
   is used in the shadow and prepass vertex shaders (see Risk).
6. **Dynamic ripple normal maps.** Options: (a) the "sum of rings" analytic form, Gerstner-like but radial
   [adopt, section 4]; (b) a small GPU heightfield wave sim at 256^2 with damped wave equation (Evan Wallace's demo;
   Atlas GDC 2019 <https://gpuopen.com/gdc-presentations/2019/gdc-2019-agtd6-interactive-water-simulation-in-atlas.pdf>
   for the spectrum-plus-interaction hybrid; the "Sea of Thieves" talk covers the FFT ocean base,
   <https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf>).
   The plain wave equation is non-dispersive: all rings travel at one speed and do not show the fine ripples running
   ahead and the long swell trailing, which is exactly what makes pond rings look like water. A precomputed
   dispersive impulse response (a radius by time table, section 4) is cheaper than a sim and correct;
   a sim adds interaction with the rim (reflections) which a pond of this size does show.
7. **Sea of Thieves / Ghost of Tsushima:** neither addresses ponds or fish (our search found no fish or
   shallow-refraction detail in the Sea of Thieves talk; Ghost of Tsushima is not a water-rendering reference). The
   relevant mature references are Unreal's Single Layer Water, the Wallace demo and GPU Gems ch. 2; we did not
   find a primary source for a fish-specific technique, so item 3 is community practice.

---

## 4. Ranked plan for our pond

Ranking = realism gained per risk and cost. Costs are GPU classes.

### Step 1. Koi shader: depth-below-surface fog, vertex refraction displacement (cheap)

- New `assets/shaders/koi.wesl` as an `ExtendedMaterial<StandardMaterial, KoiExt>` (or a plain
  `Material` fragment override), replacing `koi_mat` in `src/pond.rs:408-419`.
  Uniforms: water level (already in `PondFrame`; `frame.water`), `sigma_t` RGB, veil color, sun direction in water
  (from the existing light), caustic params. Fragment: path length `L = max(level - world_y, 0)` times
  `1 / cos(theta_w)` for the view ray, `rgb = lit * exp(-sigma_t * L) + veil * (1 - exp(-sigma_s * L))`, wire the
  clarity setting (`panel.rs:143-144`) to sigma. Optionally add the caustic term (step 4).
- Vertex: displace each vertex by the apparent-position shift of 1.1 (compute from the camera ray and surface
  normal 0,1,0 at the vertex's exit point). Needs a matching vertex path in the prepass and shadow variants; the simplest
  safe form is to apply it only in the main pass (accept a small mismatch for SSAO, which uses prepass depth) or to
  disable prepass participation for the koi.
- Risk (medium): (a) the water sheet's existing tint (0.5 power of `attenuation_color`) is applied on top. Fix: set the
  water material's `attenuation_distance` large (or its color white) once the fish and floor carry their own fog;
  otherwise fish are double-tinted. (b) The mirror camera must still skip the koi or draw them above the oblique
  near plane: `reflect.rs:205` clips them; the new shader must not read prepass textures, which the mirror camera
  lacks, and it should use only uniforms. (c) The vertex displacement moves fish toward the viewer, which can
  intersect the surface; clamp the shifted depth below 0 for the water level.
- Files: `src/pond.rs`, new `assets/shaders/koi.wesl`, `src/panel.rs` (feed the clarity), optionally `src/reflect.rs`
  (types only).

### Step 2. Depth-aware water column in `pond.wesl` (moderate)

- In `assets/shaders/pond.wesl`: read `prepass_depth`, convert to a column length L as in 2.3 (one extra depth load),
  then own the refraction: `offset = refract_dir.xz * L * k` (k less than 1 to taste), with a ripple normal added to
  the surface normal for the direction; reject samples whose prepass depth is at or above the surface depth plus a
  margin (the pad ghost); fall back to the unshifted sample; sample `view_transmission_texture` directly; apply
  `exp(-sigma_t * L)` and the veil per pixel (so the floor reads as green depth while koi at 5 cm stay visible).
  The material keeps `specular_transmission > 0` (so the copy and bind group stay) but the stock refraction result
  is discarded: set `thickness` 0 in `pond.rs:244`, drop the constant `attenuation_*` so Bevy's tint is 1.
- Replace the existing wobble in `pond.wesl:57-59`, which perturbs only the mirror UV, with the shared ripple normal.
- Risk (medium-high): (a) `thickness = 0` changes the stock environment-light refraction (`pbr_functions.wesl:775-781`):
  the transmitted environment term then comes straight down; since the camera has an atmosphere sky and no
  `clear_color` alpha 0, the sample alpha is 1 anyway. (b) Depth prepass is main camera only: mirror camera has none;
  fine, since the water is not seen in the mirror. (c) `view_transmission_texture` is available only if the pipeline
  key is set; verify at build time the shader compiles when the key is off (it will be on, steps 1). (d) Edge cases:
  where the opaque depth is the silt's far rim, L grows large at grazing view (clamp L to about 1.2 m).
  (e) Without TAA, the 8 taps' noise disappears but small edge artifacts remain at pad edges.
- Files: `assets/shaders/pond.wesl`, `src/pond.rs` (material fields), `src/reflect.rs` (add bindings if sigma /
  ripples uniforms go in `PondExt`; `#[uniform(103)]` etc.).

### Step 3. Ripple normal field: ring table plus event list (cheap)

- A CPU `Ripples` resource holding up to 8 to 16 live events `{pos, t0, amp, kind}` (plop, kiss, fish footprints).
  Upload as a uniform array in `PondExt` (a `vec4 [16]` plus count). Precompute at startup a 2D lookup of the radial
  impulse response eta(r, t) = integral A(k) J0(k r) cos(omega(k) t) k dk using the dispersion in 1.6 (dispersive:
  fine ripples lead, long waves trail, inner edge at 0.18 m/s). Store as an R16F/R32F 256 x 256 image over
  r in [0, 1.5 m] and t in [0, 6 s] and sample bilinearly; the normal comes from finite differences of two taps, or from
  a second channel storing d eta / d r. Fragment cost: N events, 2 taps each: cheap.
- Add the idle wobble sum (the existing sine) as the background; moving bump and wake patches for each koi from
  the 1.5 list.
- Driven by the same `Ripples` data: the `kiss_rings` mesh annuli can go; the existing alpha rings were a
  stand-in, and the unified normal also distorts the reflection and refraction (the thing they cannot do).
- Risk (low-medium): (a) the pond is about 1 to 2 m across, so rim reflections of rings are missed (ring waves
  reaching the rim should reflect/damp; apply an edge fade or add a mirrored image event per edge). (b) Slope
  magnitude must stay small (under 0.08) to avoid the mirror texture swimming. (c) A 256-wide table at 4 mm
  resolution is aliasing-prone for the finest capillary ripples; pre-damp with exp(-2 nu k^2 t) which already kills them.
- Files: `src/pond.rs` (event resource, replace `kiss_rings`), `src/reflect.rs` (uniform and texture bindings),
  `assets/shaders/pond.wesl`, a new `src/ripple.rs` (table generator and events).

### Step 4. Caustics on the koi and the shallow rim; faint floor smudge for shadows (cheap)

- A tiling animated caustic texture (procedural in the shader: two warped Voronoi or a baked 256^2) projected along
  the refracted sun direction onto koi fragments in `koi.wesl`; intensity scaled by exp(-Kd z), and by the ripple
  amplitude (so a still pond has none). Skip floor caustics unless SD is above about 0.6 m.
- Koi shadows on the silt: either set the koi `NotShadowCaster` and paint one soft dark blob per koi on the silt at
  the refracted offset (1.4 above; 0.26 m shift) via a shared sprite/decal, or leave the shadow-map shadow and
  attenuate the floor under water (the bowl's silt material needs its own water fog and sun attenuation anyway).
  The blob is the safer choice: the shadow-map one is mispositioned and unattenuated.
- Risk (low): caustic texture shimmer vs TAA/SMAA; keep amplitude under 30 % so it reads as dappling, not strobing.
- Files: `assets/shaders/koi.wesl`, `src/pond.rs` (blob entities), silt material (`spawn_pond` lines after 258).

### Step 5. Cleanup of the stock transmission cost (cheap, small win)

- Set the water's `perceptual_roughness` to 0 only for its transmission term (not possible per-term in
  `StandardMaterial`; with step 2 the stock transmission output is discarded, so drop to single tap by roughness 0 in
  the material and handle surface glint in `pond.wesl`), saving 7 taps and 8 depth loads per water pixel
  [code] `transmission.wesl:54-60`. If kept stock, no change needed.
- Risk: low; the reflection and sun glint come from `apply_pbr_lighting`, which uses roughness 0.05; check the glint
  after any change.

### Step 6 (optional, expensive-ish). GPU heightfield sim for interaction with the rim

- Only if rim-reflected rings and swimmers disturbing each other are wanted. 256^2 R16F ping-pong with a
  damped dispersive-ish kernel; cost moderate; a lot of new code (compute pipeline in Bevy's render graph). Defer.

### Interactions to watch (all steps)

- Mirror camera (`reflect.rs`): it renders the scene minus things under the oblique plane; any new shader on objects
  it draws must not rely on prepass textures, transmission textures or the `view_transmission_texture` bind.
  The water sheet itself is on a layer it does not draw (confirm in `reflect.rs:74-90` before changing layers).
  A custom koi vertex displacement and a mirror camera: the mirror camera sees the koi clipped away by the oblique
  plane, so there is no conflict.
- Transmission: stays `> 0` so the copy and bindings persist; only the constants change. The copy is of the
  main-pass color, which holds the koi after their shader runs: so the koi's own fog is inside what the water then
  samples. That is the right order (no double fog) only if the water's own tint is removed.
- Fog/atmosphere: the project's `DistanceFog` and `AtmosphereSettings` apply to everything including the water sheet and
  the koi (`main.rs:64, ~937`), at pond distances (under 10 m) negligible against `HAZE_VISIBILITY`.
- Exposure/HDR: the pond reflection uses HDR untonemapped light at main-camera exposure (`pond.wesl:7-9`); the
  veil color in step 1/2 must be in the same units (lit by the sun or sky: scale by the sky/sun illuminance, not a
  constant, or the pond glows at dusk, the failure the existing `light` factor on the rings guards against,
  `pond.rs:493`).

### Suggested order

Step 1 + the 1.1 vertex shift (biggest visible win; also fixes the third-of-a-body-length error), Step 2 (fixes the
ghost by construction and gives depth-correct tint), Step 3 (ripples, plops, and the koi reaction hook), Step 4,
Step 5. Re-tune `clarity`/`tint` in `panel.rs` after Step 2, because the constant `attenuation_*` goes away.

---

## 5. Source index

- Snell's law and refraction: <https://en.wikipedia.org/wiki/Snell%27s_law>
- Schlick approximation: <https://en.wikipedia.org/wiki/Schlick%27s_approximation>
- Secchi depth guidance: <https://extension.psu.edu/murky-waters-getting-to-the-bottom-of-pond-clarity-issues>,
  <https://haywood.ces.ncsu.edu/carp-pond-management/secchi-disk-and-phytoplankton-bloom-management/>,
  <https://hgic.clemson.edu/factsheet/recreational-pond-chemistry/>, <https://en.wikipedia.org/wiki/Secchi_disk>
- Pure water absorption (Pope and Fry 1997): <https://omlc.org/spectra/water/abs/pope97.html>
- Capillary waves: <https://en.wikipedia.org/wiki/Capillary_wave>, <https://arxiv.org/pdf/1406.0422>,
  <https://farside.ph.utexas.edu/teaching/315/Waveshtml/node87.html>
- Kelvin wake: <https://en.wikipedia.org/wiki/Kelvin_wake_pattern>, <https://arxiv.org/pdf/1309.6751>,
  <https://cambridge.org/core/services/aop-cambridge-core/content/view/956E30D4CE68521965D5002009022198/S0022112021001932a.pdf/div-class-title-kelvin-wake-pattern-at-small-froude-numbers-div.pdf>
- Unreal Single Layer Water: <https://dev.epicgames.com/documentation/en-us/unreal-engine/single-layer-water-shading-model-in-unreal-engine>
- GPU Gems ch. 2 caustics: <https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-2-rendering-water-caustics>;
  Game Developer caustics article: <https://gamedeveloper.com/programming/inexpensive-underwater-caustics-using-cg>
- WebGL Water: <https://madebyevan.com/webgl-water>,
  <https://medium.com/@evanwallace/rendering-realtime-caustics-in-webgl-2a99a29a0b2c>
- Sea of Thieves (SIGGRAPH 2018): <https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf>
- Atlas GDC 2019: <https://gpuopen.com/gdc-presentations/2019/gdc-2019-agtd6-interactive-water-simulation-in-atlas.pdf>
- Bevy: <https://docs.rs/bevy/0.17.3/src/transmission/transmission.rs.html>,
  <https://github.com/bevyengine/bevy/pull/8015>, <https://docs.rs/bevy/0.17.1/src/ssr/ssr.rs.html>,
  <https://github.com/Neopallium/bevy_water>

Not verified: the exact Pope and Fry coefficients, Poole-Atkins Kd = 1.7 / SD constant, koi hearing and lateral-line
ranges, Worthington jet heights, and the claim that exact Fresnel at 80 deg is about 35 %; all are labeled [est].
Pages were read as search-result summaries, not fetched in full.
