# The full-moon night, dawn and photo mode (2026-12-16)

What we built from the ranked plan in `2026-12-15-night-and-next.md`: items 1 to 6, 12, 19 and 23. Other lanes
took the clouds (7 to 9, 11, 20), the soundscape (13), wind (16), the yozakura and moon-viewing corner (10, 15)
and the water (17, 18, 24); their notes are dated 2026-12-16 beside this one.

## How the night is lit

The Night slider (`--night 0..1`) takes the garden from the blue hour just past sunset to a full moon. The sun
goes on down from where the evening left it to 18 degrees below the horizon, astronomical night, and its light
falls along a twilight table (400 lux at sunset, 3.4 at the end of civil twilight, 0.008 at the end of nautical
twilight, 0.0007 at astronomical night, log-linear between; the first two are Bevy's `DirectionalLight` table).
Bevy's sky keeps scattering a sun far below the horizon brighter than a real twilight, since its multiple
scattering does not see the planet's shadow, so we scale the sun's illuminance by the table's ratio and the
sky dims with it. Bevy's default ambient light (80 cd/m2) fades with the same ratio: with the exposure opened
for the night it had lit the garden like an overcast afternoon.

The moon (`src/moon.rs`) is a second `DirectionalLight` with shadows, color (1.0, 0.94, 0.86), rising upstream
from 6 to 15 degrees through the night so it stays in the frames of cameras 1, 4, 5 and 8. Its disc is a
billboard with the near side's maria (positions and sizes from the IAU gazetteer, overlapping patches blended
as one plain), Tycho's, Copernicus's, Kepler's and Aristarchus's rays, and almost no darkening at the rim, as a
full moon shows. We drew it in code: the NASA CGI Moon Kit was the better source, but its terms needed
checking and the overnight rules allowed no downloads.

The pond reflects the moon (item 5) through its mirror camera, at the water's reflectance, about a fifth at the
angles the garden is seen from. The disc we draw is a few times the screen's white so its maria survive tone
mapping, where the real moon is far brighter, so its reflection came out a faint gray disc. The mirror sees a
copy four times brighter (`REFLECTED_GAIN`, on a render layer only the mirror camera draws), and the moon in the
pond is the brightest thing on the water, as it is on real night water.

## Exposure: day for night

Our first night followed the real light. A full moon gives about 0.3 lux, some 1,300 times less than the blue
hour; following it 62 percent of the way opened the exposure about seven stops, and the frame was black apart
from the lanterns and their pools. Following it 78 percent made the lanterns, the fireflies and the mist,
all set in physical units for the blue hour, bloom thousands of times too bright, and the moonlit ground was
still invisible. Lighting the garden with the real moon and an exposure that reveals it cannot keep the
lanterns right.

So we did what films shooting day for night do. The exposure follows the real light 62 percent of the way
(`NIGHT_EXPOSURE_FOLLOW`), about seven stops, and the moon lights the garden 160 times brighter than the real
one (`MOON_GAIN`, 48 lux on a face turned to it). The ratios that read as moonlight hold: hard shadows from a
single low source, the moonlit gravel against its shade, a sky brighter than the ground near the horizon, and
warm lanterns as the brightest things in the frame.

The gain itself follows the exposure. With all of it from moonrise, the exposure (which opens with the real
light) left the moonlit garden about four stops darker at Night 0.3 than at Night 1, so the blue hour went
black before the moon took over. The moon's light now carries the gain less as many stops as the exposure has
still to open (`moon::gain`): its light on screen holds steady from the moment it clears the hills, as the
moon's brightness barely seems to change to an eye adapting through twilight, and the garden darkens smoothly
from dusk to full night. Kirk and O'Brien (2011) and Patry (2021) supply the rest:
as the light falls, a night grade drains color from the dark and middle tones first (shadows to 40 percent
saturation, midtones to 62), keeps it in the highlights (95), and slides the white point toward 4000 K, which
turns the moonlit garden blue while the candles stay warm. The haze dims to moonlit slate, and the far ridges
darken with it.

## Stars

`src/stars.rs` draws about 900 stars to magnitude 4.6, the few hundred a full moon leaves visible, on a dome at
800 m (past the farthest ridge at 380 m and the moon at 500 m, inside the 1,000 m far plane), so the hills hide
the low ones. The sky is generated with the real sky's counts by magnitude (Allen's Astrophysical Quantities:
about 15 brighter than magnitude 1, rising about 3.3 times a magnitude), faint ones crowding a tilted Milky Way
plane, colors from B-V. We generated it rather than draw a catalog: none with clear terms was on the machine,
and nobody in the garden is looking for Orion. Extinction dims stars near the horizon a quarter magnitude per
air mass and makes them twinkle harder. They come out between Night 0.15 and 0.6.

## Light shafts

Bevy's volumetric fog scatters light only inside a `FogVolume`, so the garden's only shafts were in the river
mist. A thin haze now fills one box over the whole garden (`mist.rs`, `Air`), its density fading toward the
box's sides and falling with an 8 m scale height into the crowns. It is thickest in the golden hour (0.024 per
meter at the ground, ramping in from Dusk 0.3 to 0.9), thinner by day (0.004) and under the moon (0.009): at
0.03 the night lost its crispness and turned to a gray veil without gaining shafts, since a low moon lights
nearly all the air in view evenly. Forward scattering (asymmetry 0.7) puts the glow where one looks toward the
light.

At 0.012, and with the ramp starting only at Dusk 0.5, the golden hour itself (Dusk 0.6 to 0.75, the sun 4 to
7 degrees up) had a third of that. Distinct beams between the bamboo stems never showed, nor did the 0.03 night
haze gain shafts, and the cause was neither the march nor the haze: Bevy 0.20.1 sorts directional lights so that
one without shadow maps comes ahead of the shadowed ones, and its fog stops at the first light it cannot march.
Through the evening the moon, its shadows off until Dusk 1, hid the sun from every fog volume, and at night the
shadowless sun hid the moon, so the haze only dimmed the scene. `2026-12-16-light-shafts.md` has the trace and
the fix (`mist::keep_shafts_lit`), which hides the light without shadows while the other casts them; the
moon's shadows now come on at Dusk 0.85.

## Dawn

The Dawn slider (`--dawn 0..1`) retraces the evening's light from the other side of the sky: it runs Night and
Dusk back down so the sun climbs from 18 degrees below the horizon to 8 above, and everything that follows those
two values (the exposure, the haze, the lanterns going out, the stars, the frogs) follows the dawn too. The sun
rises 30 degrees round from where the moon rose, so a camera that watched the moon rise upstream watches the
sunrise beside where the moon went down. Dawn's haze is a pale rose instead of the evening's amber, and the
valley mist is thickest around sunrise, up to 2.3 times the evening's, before the sun starts to lift it. Moving
Dusk or Night by hand ends the dawn. "Let time pass" runs Dusk, Night and Dawn, five minutes each.

## Photo mode

O hides the panel and the readout and puts Bevy's bokeh depth of field on the camera, focused where the middle of
the frame meets the ground (a march over the garden's height field; the trees and the bridge are not in it).
Comma and period step the aperture by thirds of a stop from f/1.4 to f/11, and minus and equals the focal length
from 18 to 135 mm on Bevy's Super 35 sensor. The garden's own camera is a 22.5 mm lens, which keeps nearly
everything sharp even wide open, as a real wide-angle does, so the blur comes with the longer lenses.
`--photo F` and `--lens MM` start a scripted shot in photo mode.

## Rejected

- Exposure that follows the real moonlight all the way: black frames or blown lanterns, as above.
- Raising the moon higher for more light on the ground: it leaves the cameras' frames above 17 degrees.
- A catalog star field or the NASA moon albedo map: no downloads overnight. Both are worth a look later.
- A thick garden haze at night for moon shafts: see Light shafts.

## Sources

- Kirk and O'Brien, "Perceptually based tone mapping for low-light conditions," SIGGRAPH 2011.
- Patry, "Real-Time Samurai Cinema," SIGGRAPH 2021 Advances in Real-Time Rendering.
- IAU Gazetteer of Planetary Nomenclature (mare centers and diameters): <https://planetarynames.wr.usgs.gov/>
- Allen's Astrophysical Quantities, 4th ed., star counts by magnitude.
- Bevy 0.20.1 source: `bevy_light` (`DirectionalLight` lux table, `FogVolume`), `bevy_pbr` atmosphere and
  volumetric fog, `bevy_post_process::dof`.
