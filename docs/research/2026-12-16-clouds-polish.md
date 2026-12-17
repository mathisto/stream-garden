# Clouds polish: flat far cumulus, a rain deck with relief, sky motion for TAA, and cost (2026-12-16)

This note covers the second pass on the clouds: items 9 and 20 of the ranked plan in `2026-12-15-night-and-next.md`,
after the first pass recorded in `2026-12-16-clouds.md`. The code is `src/clouds.rs` and
`assets/shaders/clouds_v2_clouds2.wesl`, copied from `clouds_v2.wesl`, which no code loads now.

## What we read

- **The WMO Cloud Atlas**, cumulus species
  ([page](https://cloudatlas.wmo.int/en/species-cumulus-cu.html)): cumulus humilis have "only a small vertical
  extent" and appear "generally as if flattened". Fair-weather cumulus toward the horizon are mostly these, and the
  ones overhead are the same clouds seen from below.
- **The WMO Cloud Atlas**, nimbostratus ([page](https://cloudatlas.wmo.int/en/nimbostratus-ns.html)): a gray,
  often dark base that looks diffuse through the falling rain, thick enough to hide the sun, with low ragged
  clouds (pannus, the scud) often below it, joined to the layer or apart from it.
- **Schneider 2015**, through the earlier note: the cheap light samples once the view is half hidden, and the
  march that takes long steps through clear air and steps back on finding cloud.
- **Bevy 0.20.1's TAA** (`bevy_anti_alias/src/taa/taa.wesl`, read in the crate source): it reprojects each pixel
  by the motion vector of the nearest depth among five samples, clips the history to the 3 by 3 neighborhood's
  mean plus or minus one standard deviation in YCoCg, and where the motion is under a hundredth of a pixel it
  raises its confidence by 10 a frame, so a still pixel keeps more and more of its history. A pixel with no
  motion vector counts as still.
- **Bevy 0.20.1's prepass** (`bevy_pbr/src/prepass/mod.rs` and `material.rs`): a material's `specialize` runs for
  its prepass pipeline too, labeled `prepass_pipeline`, and the default prepass shader writes the motion from the
  mesh's previous transform and the previous view.
</content>
</invoke>

## What we built

**Flat far cumulus.** At dusk the cumulus 5 to 8 km off stood in rows of narrow teeth. Three causes: every cloud
grew to its cell's full height whatever its size; the far ones were thinned by scaling their density, which left only
the tall cores; and the weather map's cells sat near the middle of a regular 16 by 16 grid. Now a cloud's top follows
its local cover, from a quarter of the height the map allows where the cover barely holds (a small cloud, or a big
one's edge) to all of it at a big one's middle (`HUMILIS`), so small clouds come out flat and big ones dome over
their middles. Toward the horizon the cover's threshold rises (`FAR_SHRINK`) and the tops lose a third of their height
(`FAR_FLATTEN`), so the far clouds shrink and flatten into a low band that fades into the haze. The weather map's
cell centers now fall anywhere in their cells, and a sparser lattice of 11 laid over the 16 gives clouds of mixed
sizes at uneven spacings. The shadow bake on the CPU uses the same rules, so the shadows still match.

**A rain deck with relief.** At full rain the cover is 85% and the deck was one flat gray. The weather map's spare
blue channel now holds a field of swells a few kilometers across: where it is high the deck's base sags up to 280 m
(`DECK_SAG`) and the sky light on the base falls to 60%; where it is low the base is higher and the light rises to
135%. Since the base's shading also rises with height through the slab, the low swells read darker and the high
ones paler, the way a nimbostratus base shows thicker and thinner parts. Under the deck a thin layer of scud at 1 km
(`SCUD`) is drawn from the shape volume as ragged fragments a few hundred meters across, at most half opaque, a
little darker than the base and drifting 1.4 times as fast, faded by the haze toward the horizon.

**Sky motion for TAA.** The cloud dome is transparent, so it never wrote motion vectors, and the sky behind it has
none: Bevy's TAA treats such a pixel as still and keeps raising its confidence in the history, so as the camera
turned, each sky pixel kept the cloud that had been there and only the variance clip held the smear back. A second
dome now writes the motion (`SkyMotion` in `clouds.rs`): an extension of `StandardMaterial` whose `specialize`, on
the pipeline labeled `prepass_pipeline`, turns off culling and depth writes. It follows the camera, so the motion
the default prepass shader writes from its previous transform and the previous view is the camera's turn alone, the
right motion for a sky kilometers away; the wind (4 m/s at 1.5 km) and the camera's walk move the clouds by a few
hundredths of a pixel a frame and are left out. It writes no depth, so the garden drawn in front overwrites its
motion and the atmosphere still finds open sky; in the main pass its faces are seen from inside and culled. It is
hidden except under TAA. `RILL_SPIN=D` turns the camera D degrees a frame in a scripted run, and
`RILL_SKY_MOTION=N` holds the dome back until frame N, so one run shows the turn without it and with it.

**Cost.** We kept the single pass. Four changes cut the march's texture fetches without a new render target:

- The march toward each light reuses the wide look into the shape volume taken at the point it starts from: that
  look's features are kilometers across, longer than the light march, and fetching it at every light sample took a
  third of the light march's fetches.
- Past 4 km along the line of sight (`LIGHT_FAR`) the light march takes Schneider's three cheap samples from the
  start, as it already did once the view was half hidden: there a cumulus is a few pixels across.
- Through clear sky the march takes double steps, which the weather map alone decides, and on finding cloud it steps
  back one step and goes on at the full rate.
- The four octaves' phase functions, eight `pow` calls, are taken once per light per pixel instead of at every
  step, as they depend only on the angle to the light; and the garden's lighting for the sky's light on the clouds,
  `apply_pbr_lighting`, runs only for pixels the march found cloud in: the march sums the sky light as a weight and
  multiplies it in at the end.

## Measured

The GPU was shared with four other lanes and Satisfactory, so frame times swung threefold between runs; the
transparent pass's GPU time, which holds the clouds (under 0.09 ms with `--no-clouds` in the first pass's
measurement), is the number to read. One run each, on the sky view
(`--view 20,4.5,6,60,22,-30 --bench 1 --passes --after 400`):

| Build | Transparent pass, Dusk 0 (ms) | Transparent pass, Dusk 0.85 (ms) |
| --- | --- | --- |
| Live tree before this pass | 1.649 | 2.246 |
| This pass | 1.103 | 1.364 |

The two builds' skies differ: the new weather map puts fewer clouds overhead in this view, which lowers the march's
cost by itself. To separate the march's savings from the new sky, the CPU preview test (`preview` in `clouds.rs`,
ignored by default) runs the shader's march on the CPU over the same view at 480 by 270 and counts texture fetches
per pixel, counting a 3D fetch as two 2D ones. On the new sky at Dusk 0.85 the previous march took 305 and this
one takes 202, a third fewer; the rain deck takes 85, as the march stops once the deck turns opaque. The GPU's
39% at dusk agrees with that third plus the shorter `pow` work. At Dusk 0 the pass reaches about 1.1 ms; at dusk
it is 1.36 ms, still above the 1 ms we aimed for. The cost pass (`2026-12-16-cost.md`) brought it to
0.81 ms by day and 1.0 ms at Dusk 0.85, with longer steps through the far ramp and 96 steps near the horizon.

The motion dome is 2,256 triangles, drawn in the prepass only under TAA.

## Adopted and rejected

- **Adopted:** cumulus tops that follow the local cover, as the WMO describes humilis as small and flattened; shrinking and
  flattening the far cloud rather than thinning its density; a sagging, patchy deck base and pannus under rain, from
  the Cloud Atlas's nimbostratus; Schneider's cheap light samples for far cloud and long steps through clear
  air; motion vectors from a prepass-only dome.
- **Rejected: a half or quarter resolution march with a depth-aware upscale.** The clouds sit behind everything
  in the garden, so the main pass's own depth test at full resolution would draw their edges against the bamboo
  and the pine without any depth-aware filter. The cost is the render target: in Bevy 0.20 a second camera
  rendering only the dome would bring its own cascaded shadow maps of the whole garden for each directional light,
  its own atmosphere tables and environment map, and its own pass graph, likely more than the 0.7 ms it could save;
  a render-graph node outside the material system would avoid that, at the cost of rewriting the march's lighting
  (`apply_pbr_lighting`, the transmittance table) without the PBR bindings. Not in this pass.
- **Rejected: a checkerboard march that TAA resolves.** SMAA is the default; without a history the half of the
  pixels not marched in a frame would have to come from their neighbors, a visible loss on cloud edges.
- **Rejected for now: fewer steps along the line of sight.** The CPU count showed the light march, not the main
  march, held two thirds of the fetches; the main march's steps already measure 30 to 90 m against billows of 190 m.

## Weak points left

- The cumulus 4 to 5 km off at dusk come out as rounded mounds with dark bases, flatter than the towers before but
  not yet the flat-based band of humilis seen in photographs; the far ramp now starts at 3.5 km for that.
- The new weather map changes which clouds stand where: from the up view the sky overhead holds fewer cumulus than
  before, and the wind's start is chosen again from the new field.
- The rain deck's march ends 12 km out and a flat gray takes over; on the up view a faint, wavy line marks where.
- The motion dome writes the camera's turn alone; the wind's drift and the camera's walk move the clouds by a few
  hundredths of a pixel a frame and are left out.
