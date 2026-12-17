# Garden materials: photoreal reference pass (2026-12-13)

Scope: stone lanterns, tsukubai, azumaya, karikomi shrubs, sakura/maple/black pine bark, raked gravel, moss. The bridge and the bamboo are researched elsewhere.

## How to read the confidence tags

Every number carries one tag.

- **[chart]** comes from a published chart or database page we read.
- **[measured]** comes from a measurement in a paper or a dataset. We found only one such number for the gravel (grain size, depth).
- **[est]** is our estimate from material knowledge and PBR practice. No source we could reach lists a value for these.

Honest limit: physicallybased.info lists no granite, gravel, moss, wood, bark, leaf or thatch entry (it lists marble, concrete, brick, sand, clay, grass, asphalt and a few others). No public PBR database we could open gives roughness for these materials. Most rows below are therefore estimates, bracketed by the chart limits for non-metals. Treat them as starting points and judge them against the reference photographs in section 5.

Anchors from charts we did read:

| Anchor | Value | Tag | Source |
|---|---|---|---|
| Concrete, linear base color | 0.51, 0.51, 0.51 (about sRGB 188) | chart | physicallybased.info |
| Grass, linear | 0.105, 0.133, 0.041 (about sRGB 89, 100, 56... see note) | chart | physicallybased.info |
| Sand, linear | 0.44, 0.386, 0.231 | chart | physicallybased.info |
| Marble, linear | 0.83, 0.79, 0.75 | chart | physicallybased.info |
| Fresh asphalt, linear | 0.043, 0.041, 0.040 | chart | physicallybased.info |
| Non-metal base color should stay above about 30-50 sRGB and below about 240 sRGB | limits | chart | Adobe Substance PBR Guide part 2, Polycount/ArtStation albedo-chart posts |
| Dielectric F0 around 0.04 (Bevy `reflectance` 0.5) | default | chart | standard PBR; physicallybased.info lists IOR 1.5 for all of these |

Note on the grass row: the page does not label the color space of its values. We read them as linear, since the page offers a color-space switch and the numbers for concrete match a 0.5 linear mid-gray. Converting 0.105, 0.133, 0.041 gives about sRGB (89, 99, 56). Unverified.

## 1. PBR values

sRGB values are 8-bit. Linear is the value to feed Bevy `base_color` through `Color::linear_rgb`, or what a baked sRGB texture decodes to. Roughness is Bevy `perceptual_roughness`. Reflectance is Bevy `reflectance` (0.5 equals F0 4 percent). All rows are **[est]** unless marked.

| Material | Base color sRGB | Base color linear | Roughness | Reflectance | Normal detail | Notes |
|---|---|---|---|---|---|---|
| Granite (mikage-ishi), clean dry | 150, 148, 142 | 0.30, 0.30, 0.27 | 0.80 on a honed face, 0.90 on a bush-hammered face | 0.5 | Grain speckle at 1 to 3 mm, strength 0.6 to 1.0. Hammer marks 3 to 8 mm, strength 1.0 to 1.5 | Salt-and-pepper speckle of near-white feldspar, clear quartz and black mica. Keep the speckle in the base color at high contrast (values 110 to 190). |
| Granite, wet | 0.6 to 0.7 times dry | 0.15 to 0.20 | 0.35 to 0.5 | 0.5 | same | Wet stone is darker and glossier. Do the whole darkening in the shader with a wetness parameter. |
| Granite lichen (crustose patches) | 170, 172, 150 | 0.40, 0.41, 0.31 | 0.95 | 0.4 | Raised 0.3 to 0.5 mm blobs, strength 0.5 | Gray-green, pale, circular rosettes 1 to 6 cm, edges slightly darker. |
| Moss on stone or ground | 65, 95, 40 (range 45 to 85 red, 75 to 120 green) | 0.05, 0.11, 0.02 | 0.9 to 1.0 | 0.3 | Fine hair-like noise at 0.5 to 1 mm, strength 0.8 | The tips are lighter and yellower than the base (sRGB about 110, 140, 60). Sheen is a rim brightening at grazing angles. Bevy StandardMaterial has no cloth lobe, so bake the rim into vertex color or an emissive-free fresnel tint in an extension. Unverified that Bevy 0.20 adds a sheen term. |
| Raked gravel (shirakawa-suna), dry | 190, 186, 178 | 0.51, 0.49, 0.45 | 0.85 to 0.95 per grain | 0.5 | Each grain is a faceted 5 to 15 mm lump. Normal map carries the grain shape, rake ridges carry the shading | Grain mix: white feldspar and quartz, a minority of gray and black mica specks. The surface reads near-white in sun and light gray in shade. |
| Raked gravel, wet (after rain) | 120, 117, 112 | 0.19, 0.18, 0.16 | 0.30 to 0.45 | 0.5 | same, plus tiny specular glints per facet | Wet gravel darkens by roughly 35 percent and shows sparkle on facets. Puddles collect only in the furrows. |
| Thatch (kaya, miscanthus), aged | 118, 104, 82 (aged gray-brown) | 0.18, 0.14, 0.085 | 0.85 to 0.95 | 0.35 | Individual stalks 3 to 6 mm wide, strength 1.0 to 1.5, plus layer-edge relief at the eaves | Fresh kaya is golden: 190, 160, 95 (linear 0.51, 0.35, 0.115). After 3 to 5 years it turns silver-gray and darkens in the lower layers. Algae greening on the shaded side and at the eaves. |
| Peeled cedar log (migaki-maruta, sugi) | 190, 140, 100 | 0.51, 0.26, 0.127 | 0.35 to 0.5 (polished) | 0.5 | Very low: grain only, strength 0.2 to 0.4 | The wood has a faint satin sheen. Visible ring and burl figure. Natural sugi heartwood is pink-brown, sapwood cream. |
| Weathered sugi board | 125, 115, 105 | 0.20, 0.17, 0.14 | 0.85 to 0.95 | 0.4 | Raised grain 1 to 2 mm, strength 1.0 to 1.5 | Silver-gray, with the soft summerwood eroded deeper than the hard latewood so the grain stands in relief. Check cracks at the ends. |
| Weathered hinoki board | 160, 145, 125 | 0.35, 0.28, 0.205 | 0.85 | 0.4 | Same as sugi, finer | Fresh hinoki is pale yellow-cream: 225, 200, 160. |
| Boxwood leaf (waxy) | 45, 85, 35 | 0.026, 0.09, 0.017 | 0.35 to 0.45 | 0.5 | Midrib only, strength 0.3 | Glossy cuticle gives a visible highlight on the upper surface. Underside paler and matte. Clipped surface shows many small leaves, so use leaf-scale noise in the roughness map, not one flat value. |
| Azalea leaf (satsuki and kurume) | 50, 90, 40 | 0.03, 0.10, 0.02 | 0.55 to 0.65 | 0.4 | Light hair texture, strength 0.3 | Smaller, softer, slightly fuzzy. Duller than boxwood. |
| Azalea flowers | white 235, 232, 225; pink 225, 120, 160; coral 235, 90, 80 | white 0.83, 0.81, 0.76; pink 0.75, 0.19, 0.35; coral 0.83, 0.10, 0.08 | 0.6 | 0.4 | none | Petals are thin and translucent. If the engine has a diffuse-transmission option, set it to 0.3 to 0.5. |
| Sakura bark (Prunus) | 70, 55, 48, lenticel bands 140, 120, 105 | 0.06, 0.04, 0.03 and 0.26, 0.19, 0.14 | 0.85 | 0.4 | Horizontal lenticel bands raised 1 to 3 mm, strength 1.0 | Smooth dark gray-brown with a faint purple cast. Horizontal lenticels, shallow peeling in thin horizontal strips. Moss collects on the shaded side. |
| Black pine bark (kuromatsu) | outer plates 55, 45, 40; fissure floor 120, 80, 55 | 0.04, 0.03, 0.02 and 0.19, 0.08, 0.035 | 0.9 | 0.35 | Deep plates 1 to 3 cm, strength 1.5 to 2.0 | Thick, dark, scaly plates separated by orange-brown fissures. The plates on mature trunks are 2 to 5 cm across. |
| Tsukubai basin granite, wet rim | as granite, then ×0.6 | 0.18 | 0.3 at the waterline, 0.8 dry above | 0.5 | as granite | A band 2 to 4 cm wide above the water stays wet. A thin film of green algae (sRGB 70, 100, 50) grows just below the waterline and on the basin floor. |
| Lantern firebox soot | 40, 36, 32 | 0.021, 0.018, 0.014 | 0.9 | 0.3 | none | Dark smoke staining on the interior roof of the light chamber, above the opening. |

Calibration rules that hold for all rows (from the PBR guides above): keep base colors inside sRGB 30 to 240 for non-metals; avoid pure black; use the full roughness range inside one texture rather than one flat value (chart limit, plus common practice).

### Specifics worth stating

- **Gravel grain size [measured].** A field survey of 166 Kyoto temple gardens found a most common grain size of about 9 mm and a most common gravel depth of 2 to 5 cm (J-STAGE, JILA 78(5), 2015). Other sources give a wider range of 2 mm to 20 mm or more, with sharp corners rather than rounded pebbles, which helps rake ridges hold. Retailers sell graded lots of 5 to 10 mm and 10 to 20 mm. Rake patterns in the same survey: line, wave, scroll and check.
- **Composition [chart-level, secondary source].** Shirakawa-suna is weathered granite debris from the Kitashirakawa area of Kyoto (Nara National Research Institute for Cultural Properties, Japanese Garden Database). It contains quartz, white feldspar and black mica (Garden Guides). The source pages do not state a color, so the sRGB value above is our estimate from the mineral mix.
- **Granite name.** Shirakawa-ishi and mikage-ishi (Kobe, Mikage) are both white to light gray biotite granites. The JAANUS entry covers Shirakawa-ishi. Lantern makers often use both. Our values use a mid-gray weathered look, because new-cut stone is lighter than anything in a garden.

## 2. Weathering and where it sits

All placement notes below are practitioner knowledge and our reading of the reference photographs; none of them is a measured study. Mark as [est].

| Object | What grows or stains, and where |
|---|---|
| Kasuga-doro lantern | Moss and lichen grow thickest on the **top faces**: the cap (kasa) top, the ledge of the light chamber (hibukuro) base, and the top of the base (kiso). Rosettes of lichen sit on the shaded, north-facing faces and on rough surfaces first. Rain streaks run down from the lip of every ledge and leave darker vertical stains below. The bottom of the post and the base darken from splash and ground damp, with moss running up 5 to 15 cm from the ground. A 1912 garden book notes that lantern makers deliberately encouraged moss and white lichen to make new lanterns look old, keeping them shaded and wet. |
| Yukimi-doro | The wide umbrella cap holds the most moss, and the legs show a green band at the bottom. Rain splash darkens the lower third of each leg. The cap underside stays clean and pale. |
| Lantern firebox (hibukuro) | Soot on the inner roof and rear wall of the opening. Light cobwebbing. Otherwise the same stone as the rest. |
| Tsukubai | A permanently wet band on the rim and the water-facing wall. A film of algae, dark green to near black, inside below the waterline and where the bamboo spout (kakehi) drips. The stone floor around the basin (the front stone, mae-ishi) is darker and glossier than other stones. Moss spreads over the basin's outer, shaded half. |
| Azumaya | Posts: darker at the foot (splash and damp), silvering up the sunny face, green algae on the north side. Thatch: darkest and greenest at the eaves and on the north slope, with moss on old thatch, silver-gray on the sunny slope. Bench boards: gray with raised grain. Footing stones: moss on the north and bottom edges, a darker rain band at the base of the post. |
| Karikomi | The clipped outer surface is dense and even. Inner layers are brown and open. Light falls off fast through the shrub, so the lower and shaded surfaces look darker and bluer, not just darker. |
| Sakura and maples | Moss and lichen on the north side of the lower trunk, brightest on the lowest 1 to 2 m and around root flares. Maple bark is a smooth gray-green with fine vertical streaks. |
| Black pine | Lichen on the upper side of horizontal limbs and on the north side of the trunk. Plates are dark and slightly wet-looking after rain. |
| Gravel | Rake ridges drift flat over weeks. Leaves and needles collect against stones. Moss creeps at the gravel edge near shade. Rake furrows hold shadow, so the contrast in raking comes from lighting, not from a color difference. |

Climate note [est]: the humid Japanese climate (annual rain about 1500 to 2000 mm in Kyoto) keeps shaded stone damp most of the year, which is why moss covers 30 to 70 percent of the upper faces on old lanterns in shade. A garden under direct sun shows much less.

## 3. Free textures

Poly Haven publishes all assets under CC0. ambientCG publishes under CC0 too (we did not open its license page; we believe CC0 from its site policy, so confirm before shipping). Asset IDs below were read from the Poly Haven and ambientCG APIs. Resolutions are not listed per asset by the APIs we could reach; Poly Haven offers 1K to 8K or higher and ambientCG 1K to 8K. Check each page before download.

| Use | Best choice | Alternatives | Page URL | Why |
|---|---|---|---|---|
| Lantern granite | ambientCG Granite001A, Granite003A, Granite005A (Granite001 to 007 A/B) | Poly Haven `japanese_stone_wall` (8192 px, ashlar stone blocks, authors Rico Cilliers, Charlotte Baglioni, Dario Barresi) | https://ambientcg.com/view?id=Granite001A ; https://polyhaven.com/a/japanese_stone_wall | True granite speckle. Poly Haven has no granite tag, which we confirmed through the API. |
| Lantern and basin moss overlay | Poly Haven `lichen_rock` (tags lichen, moss, cliff) | `mossy_rock`, `rock_pitted_mossy`, `rock_wall_05`, `mossy_stone_wall`; ambientCG Moss001, Moss002, Rock064, Rock059 | https://polyhaven.com/a/lichen_rock ; https://polyhaven.com/a/mossy_rock ; https://ambientcg.com/view?id=Moss002 | Moss and lichen layers to blend through a mask on top faces. |
| Tsukubai basin | Granite003A or Granite005A (dark variants), blended with Moss001 on the shaded half | `dark_rock`, `gray_rocks` from Poly Haven | https://ambientcg.com/view?id=Granite003A | Basin needs a fine, tight grain. |
| Gravel | Poly Haven `gravel_ground_01`, `ground_grey` | `coast_sand_05`, `gravel_road`, `rocks_ground_05`; ambientCG Gravel022, Gravel023, Gravel040, Gravel041, Gravel043 | https://polyhaven.com/a/gravel_ground_01 ; https://ambientcg.com/view?id=Gravel040 | Most real photographed gravel is wider than 9 mm and not white, so tint toward 190, 186, 178. Our procedural karesansui maps stay the base; scans are a grain source for the normal map. We have not seen these scans, so check their grain scale first. |
| Thatch | ambientCG ThatchedRoof001A, 001B, 002A, 002B (and ThatchedRoofSubstance001) | none CC0 found; other thatch results were paid or non-CC0 | https://ambientcg.com/view?id=ThatchedRoof001A | The only CC0 thatch we found. Real kaya is straighter and tighter than European straw thatch, so desaturate and tint toward 118, 104, 82. |
| Peeled cedar logs | Poly Haven `japanese_cedar_planks` | `bark_brown_01` for unpeeled bark | https://polyhaven.com/a/japanese_cedar_planks | Real Japanese cedar grain. It is planks, so use it for the benches and a stretched version for log grain. |
| Weathered boards | Poly Haven `hinoki_planks`, `brown_planks_09` (weathered, unsanded), `raw_plank_wall`, `weathered_brown_planks` | `rough_wood`, `planks_brown_10`, `moss_wood` | https://polyhaven.com/a/hinoki_planks ; https://polyhaven.com/a/brown_planks_09 | `moss_wood` gives green growth on old boards. |
| Sakura bark | Poly Haven `sakura_bark` | `japanese_zelkova_bark`, `japanese_sycamore`, `japanese_hackberry_bark` | https://polyhaven.com/a/sakura_bark | Directly the right species. Our tree already has bark maps; compare ours to this scan first. |
| Black pine bark | Poly Haven `pine_bark` | ambientCG Bark001 to Bark016 (we did not check which are pine) | https://polyhaven.com/a/pine_bark | Plated, weathered, rough. |
| Boxwood and azalea leaves | ambientCG Leaf001 (material), LeafSet017, 019, 022 to 030 (atlas sets) | none for boxwood specifically | https://ambientcg.com/view?id=Leaf001 | We did not look at the sets, so we do not know which leaf shapes match. Boxwood leaves are small and oval; confirm before use. |
| Moss ground and edges | ambientCG Moss001, Moss002; Poly Haven `mossy_rock` | `brown_mud_leaves_01`, `forest_leaves_02` | https://ambientcg.com/view?id=Moss001 | |

Vendored Poly Haven rock scans we already have stay as stones. Use them with a wetness parameter and a moss mask.

## 4. Reference photographs

Only link to the page. All pages are on Wikimedia Commons unless noted. Licenses were read from the Commons API. Do not reproduce the images.

| # | Subject | Page | License | What matters for the model |
|---|---|---|---|---|
| 1 | Tsukubai, Fushimi Inari-taisha | https://commons.wikimedia.org/wiki/File:Fushimi_Inari-taisha_Tsukubai.jpg | CC BY-SA 4.0 | Basin shape, water level, the wet dark rim and moss on the surround. |
| 2 | Chozubachi, Sanzen-in | https://commons.wikimedia.org/wiki/File:Ch%C5%8Dzubachi_in_Sanzen%27in,_20_September_2009_a.jpg | CC BY 2.1 jp | Basin, bamboo spout and the stone surround in mossy shade. |
| 3 | Tsukubai, Bishamondo | https://commons.wikimedia.org/wiki/File:Bishamond%C5%8D_05.jpg | CC BY 2.1 jp | A second tsukubai in damp shade with moss. |
| 4 | Tsukubai, Ryoan-ji | https://commons.wikimedia.org/wiki/File:Tsukubai2.JPG | CC BY-SA 2.5 | The famous four-sided coin basin. Shows how a wet interior reads against dry gray stone. |
| 5 | Kasuga-doro line drawing and parts | https://commons.wikimedia.org/wiki/File:Kasuga-d%C5%8Dr%C5%8D_parts.jpg ; https://commons.wikimedia.org/wiki/File:Kasuga-d%C5%8Dr%C5%8D.jpg | CC BY-SA 3.0 | Proportions and the names of the stacked parts. Illustration, not a weathering reference. |
| 6 | Yukimi-doro, Golden Gate Park | https://commons.wikimedia.org/wiki/File:Florent_thomas-penette,_Lanterne_Yukimi-d%C5%8Dr%C5%8D,_Jardin_japonais.jpg | Public domain | Sunlit umbrella cap, lighter stone, little moss: the clean end of the weathering range. |
| 7 | Yukimi-doro, UC Berkeley Botanical Garden | https://commons.wikimedia.org/wiki/File:H20140331-1212%E2%80%94Yukimi_doro%E2%80%94UCBG_(13593292513).jpg | CC BY 2.0 | Three-legged shape against vegetation. |
| 8 | Azumaya, Baba Kaboku-en, Yokohama | https://commons.wikimedia.org/wiki/File:Baba_kabokuen_2026-06-23_02.jpg | CC0 | Rustic pavilion in a garden. Post proportions and thatch or board roof. |
| 9 | Azumaya, Keitaku-en, Osaka | https://commons.wikimedia.org/wiki/File:Keitaku_Azumaya.jpg | CC BY-SA 4.0 | A second pavilion with a view of the roof edge. |
| 10 | Trimmed azaleas on a lawn, Rikugi-en | https://commons.wikimedia.org/wiki/File:Tokyo,_Rikugi-en_(2005)_11.jpg | CC BY-SA 4.0 | Rounded karikomi mounds, even outer surface, shadow under the overhang. |
| 11 | Karikomi, Okayama | https://commons.wikimedia.org/wiki/File:Karikomi_Okayama_jardin.jpg | CC BY-SA 4.0 | Layered clipped shrubs with a soft sheen. |
| 12 | Moss-covered Kasuga-doro lanterns, Nara (stockarch, not Commons) | https://stockarch.com/images/places/japan/moss-covered-kasuga-doro-lanterns-5727 | listed as CC BY 3.0, unverified | The densest moss: confirms moss on top faces and a pale lichen on the shaded face. |

Gap: we found no Commons file that shows Ryoan-ji gravel close up under a clear license. The one close-up we found is on Flickr (https://flic.kr/photos/derodeolifant/49458639976, license not checked). Search Commons categories such as Ryoan-ji and Zen gardens by hand to fill the gap (https://commons.wikimedia.org/wiki/Zen_garden).

## 5. What real garden photographs look like, and what a game can match

This section is practitioner knowledge and observation of the photographs above; it is **[est]**, not from a measured source.

| Look | Why it reads as real | Can a game match it |
|---|---|---|
| Soft overcast light | A cloud layer gives low contrast and soft shadows, so moss greens and gravel whites stay readable. Many shrine and temple photographs choose this light. | Yes. Lower the sun's illuminance to roughly 10 to 20k lux, raise ambient/IBL, and use soft shadows. |
| Low sun, golden hour | Long raking shadows make gravel ridges and moss texture pop. | Yes, with directional light angle near 10 to 20 degrees. Cheap and high payoff for the dry garden. |
| Wet stone after rain | Everything darkens 30 to 40 percent, saturates, and gets a glossy skin with sharp reflections of sky. Moss turns vivid green. | Partly. A wetness parameter that lowers albedo and roughness is easy. Real reflections need screen-space reflection or probes. |
| Exposure and contrast | A real photograph keeps highlights from clipping on pale gravel and lanterns, with deep but not black shadows. A mild S-curve tone map, slight vignette, white balance toward cool in shade. | Yes. Use a filmic tone map with auto-exposure limited to 1 to 2 stops. |
| Depth of field | Telephoto shots (85 to 200 mm equivalent) compress the scene and blur the background strongly. Close-ups blur everything but the focus plane. | Yes, with a bokeh or gaussian DoF pass. Use it sparingly in gameplay, since it costs readability. |
| Atmospheric haze | A light mist in the distance, especially in morning shots in valley temples. | Yes: distance fog with a slight blue-white tint, or volumetric fog if the budget allows. |
| Shade color | Shade is cooler and bluer than direct light, so moss and stone separate by hue as well as value. | Yes: set ambient color blue-white, sun color warm. |
| Dappled light under maples | Leaves cast small bright patches on moss and gravel. | Yes with a cookie texture or real foliage shadows. |

What we cannot match cheaply: true subsurface light through thin leaves and petals (approximate with a transmission term or a baked tint), wet-gravel facet sparkle (approximate with a high-frequency normal map and low roughness), and detailed moss fur (approximate with a layered shell, a card scatter or a noisy fuzz normal map).

## 6. What to build

1. **Add a wetness and moss layer to every stone.** One shader parameter pair: `wetness` (darken 0.6 to 0.7 and roughness toward 0.35) and a moss mask by world-up and by height above the ground. Moss on top faces (normal.y greater than 0.6) and low edges (under 15 cm). One material then covers lanterns, tsukubai, footing stones and the vendored rocks.
2. **Replace the numpy granite and flat tsukubai color with a real granite scan** (ambientCG Granite003A or 005A) plus a normal map. Add a rain-streak mask from every ledge, a soot patch in the lantern firebox, and a wet band at the waterline of the basin.
3. **Improve the gravel normal map** with per-grain shapes at 5 to 12 mm and a color mix of white, gray and black specks. Lower roughness to 0.35 to 0.45 when `wetness` goes up. Use `gravel_ground_01` or `ground_grey` as a grain-size reference.
4. **Give the azumaya real wood and thatch.** Use `japanese_cedar_planks`, `brown_planks_09`, `hinoki_planks` and ThatchedRoof001A, tinted toward kaya values. Add the algae green at the eaves and the north post faces.
5. **Separate the leaf materials.** Boxwood at roughness 0.4 and azalea at 0.6, with texture variation inside each. Pink and coral flowers get a small transmission term.
6. **Compare tree bark** to `sakura_bark` and `pine_bark` before spending more time on them.

## Top three changes for realism

1. A shared wetness and moss layer driven by orientation and height. Real lanterns and stones read as old because of where the moss sits.
2. Real granite and gravel scan data plus per-grain detail, so stone stops looking like a flat tint at close range.
3. Light and post-processing that match garden photography: soft overcast or low sun, cool shade, filmic tone map, restrained depth of field.

## Sources

- physicallybased.info (material table) https://physicallybased.info/
- Adobe Substance 3D PBR Guide part 2 https://www.adobe.com/learn/substance-3d-designer/web/the-pbr-guide-part-2
- Substance PBR guide PDF https://cgvr.cs.uni-bremen.de/teaching/cg_literatur/PBR%20Guide%20-%20Wes%20McDermott,%20allegorithmic,%202018.pdf
- ArtStation PBR albedo chart post https://shinsoj.artstation.com/blog/Q9j6/pbr-color-space-conversion-and-albedo-chart
- Polycount sRGB question thread https://polycount.com/discussion/201926/srgb-values-in-substance-painter-questions
- Unity believable-visuals chart (redirected, not read) https://learn.unity.com/tutorial/creating-believable-visuals
- J-STAGE, JILA 78(5) 497-500, Kyoto temple gravel survey https://www.jstage.jst.go.jp/article/jila/78/5/78_497/_article
- Nara National Research Institute for Cultural Properties, Japanese Garden Database, Shirakawa sand https://www.nabunken.go.jp/org/bunka/jgd/pages/ShirakawaSand.html
- JAANUS, Shirakawa-ishi https://projects.mcah.columbia.edu/jaanus/node/1220
- Garden Guides, gravel for a Japanese garden https://gardenguides.com/info_12199085_kind-gravel-use-japanese-garden.html
- Bonsai Plaza, shirakawa gravel 5 to 10 mm and 10 to 20 mm https://bonsaiplaza.com/en/shirakawa-gravel-5-10-mm.html ; https://bonsaiplaza.com/en/08010006-japanese-shirakawa-gravel-10-20-mm.html
- Landscape Gardening in Japan (1912), patination of stone lanterns https://www.gardenvisit.com/book/landscape_gardening_in_japan_1912/chapter_3_garden_lanterns/patination_of_stone_lanterns
- Wikipedia, Japanese dry garden https://en.wikipedia.org/wiki/Karesansui
- Poly Haven API, rock, wood and terrain lists https://api.polyhaven.com/assets?t=textures&c=rock ; https://api.polyhaven.com/assets?t=textures&c=wood ; https://api.polyhaven.com/assets?t=textures&c=terrain
- Poly Haven assets: https://polyhaven.com/a/japanese_stone_wall ; https://polyhaven.com/a/lichen_rock ; https://polyhaven.com/a/mossy_rock ; https://polyhaven.com/a/rock_pitted_mossy ; https://polyhaven.com/a/rock_wall_05 ; https://polyhaven.com/a/gravel_ground_01 ; https://polyhaven.com/a/japanese_cedar_planks ; https://polyhaven.com/a/hinoki_planks ; https://polyhaven.com/a/brown_planks_09 ; https://polyhaven.com/a/sakura_bark ; https://polyhaven.com/a/pine_bark
- ambientCG API lists https://ambientcg.com/api/v2/full_json?q=granite ; https://ambientcg.com/api/v2/full_json?q=straw ; https://ambientcg.com/api/v2/full_json?q=moss&type=Material ; https://ambientcg.com/api/v2/full_json?q=gravel&type=Material
- ambientCG assets: https://ambientcg.com/view?id=Granite001A ; https://ambientcg.com/view?id=ThatchedRoof001A ; https://ambientcg.com/view?id=Moss001 ; https://ambientcg.com/view?id=Gravel040 ; https://ambientcg.com/view?id=Leaf001
- Wikimedia Commons file pages listed in section 4, read through https://commons.wikimedia.org/w/api.php (category Tsukubai, Kasuga-doro, Karikomi, Azumaya, Yukimi-doro)
- Stockarch moss-covered Kasuga-doro lanterns https://stockarch.com/images/places/japan/moss-covered-kasuga-doro-lanterns-5727
- Flickr close-up of Ryoan-ji gravel https://flic.kr/photos/derodeolifant/49458639976
