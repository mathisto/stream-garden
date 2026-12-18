# Karesansui border research (rill)

Date 2026-12-15. Current geometry: `KERB = (0.09 wide, 0.05 high)` over `GRAVEL_LIFT = 0.025` in `src/scenery.rs` (line 76), a flat-topped strip with a skirt dropping 0.08.

Sourcing note: web search returned thin material on this exact topic. English and Japanese searches found no page that documents roof tiles (kawara) set on edge as karesansui edging, no page on bamboo path edging with stake spacing, and none on shuro rope for edging. Those points are marked [unsourced] and come from general knowledge. Everything with a link was read or returned by a search or API call.

## 1. How Japanese gardens edge raked gravel

What the sources support:

- Ryoan-ji's gravel is bounded by a low clay wall (abura-bei, clay boiled in oil) on three sides and the Hojo verandah on the fourth, and moss grows around the rocks. No stone curb is mentioned. https://smarthistory.org/ryoanji-peaceful-dragon-temple , https://worldhistory.org/Ryoanji/ , https://wikipedia.com/wiki/Ryoanji
- Under building eaves the traditional edge is heri-ishi (also katsura-ishi): natural stones about 12 cm across, set in one or two straight rows on packed ground, leveled with a string (mizuito). Smaller round stones of 6 to 10 cm (gorota-ishi) are sometimes used. https://projects.mcah.columbia.edu/jaanus/record/heriishi
- Amaochi is the strip under the eaves that catches roof runoff. It is covered with stones (amaochi-ishi) or gravel (amaochi jari), sometimes with a drain ditch. This is a drip-line treatment, not a gravel-bed edge. https://projects.mcah.columbia.edu/jaanus/node/5246
- Western and modern guides recommend framing gravel with flat stones set on a compacted base, hidden metal or plastic edging, or wood planks or stone curbing. Treat these as adaptations, not Japanese tradition. One guide also says kawara tile is "traditional" but hard to find, which I could not corroborate. https://www.nbcnews.com/shopping/home-and-kitchen/japanese-zen-garden-n1268351 , https://issuu.com/pegasuspublicationsinc/docs/canadaslocalgardener_vol1_no4_digital/s/13385872
- Tofuku-ji's Hojo gardens were designed by Shigemori Mirei in 1939. Wikipedia gives no edge details. https://en.wikipedia.org/wiki/T%C5%8Dfuku-ji
- Bamboo in gardens is documented mainly as fences (yotsume-gaki, sodegaki, misugaki, Katsura-gaki) bound with black palm-fiber rope. Knots include ibo-musubi, maki-musubi, kaku-musubi. Nothing found describes bamboo as a gravel-bed edge. https://www.gltjp.com/en/directory/item/17445/ , https://projects.mcah.columbia.edu/jaanus/node/1036 , https://projects.mcah.columbia.edu/jaanus/node/2449

From memory, all [unsourced]:

- Temple karesansui at Ryoan-ji, Daisen-in, Ginkaku-ji (Ginshadan, Kogetsudai), Zuiho-in and Tofuku-ji mostly have no distinct border. The sand meets a wall, a veranda, a moss bed, a stepping-stone line or a narrow gutter of cobbles (the amaochi) directly. Ginkaku-ji's sand mounds are shaped sand with no edge.
- Moss against gravel with a crisp line, sometimes with a small step down, is the commonest "edge". Tofuku-ji's Hasso garden shows moss squares and stones in sand, again without kerbs.
- Cut granite kerb strips (roughly 10 to 15 cm wide, 10 to 12 cm deep, 30 to 90 cm long, dressed or flame-finished) are a 20th-century and modern urban-garden detail, seen at hotels and new Japanese gardens, and common in Western adaptations.
- Kawara on edge (roof tiles half-buried in a line or saw-tooth) is a real vernacular edging for paths and beds in Japan, but rare for temple karesansui. [unsourced]
- Wood boards: cedar (sugi) or hinoki boards are normal for engawa, fences and raised walks. A board as the container of a karesansui is a modern or Western adaptation. Yakisugi is siding, not garden edging, in tradition.

Classification:

| Option | Traditional for karesansui? | Notes |
|---|---|---|
| Moss directly against gravel | Yes (the usual case) | No edge object |
| Wall or veranda boundary | Yes (Ryoan-ji, sourced) | Architecture does the edging |
| Natural stone row (heri-ishi) | Yes under eaves (sourced) | 12 cm stones, in a line |
| Cobble drip line (amaochi) | Yes at eaves (sourced) | Not a bed edge |
| Cut granite kerb | Modern and Western [unsourced] | Reads fake when uniform |
| Kawara on edge | Vernacular, rare [unsourced] | |
| Wood board | Western adaptation [unsourced] | |
| Bamboo edging | Rare, mostly fences [unsourced] | |

## 2. Wood and bamboo details

Cedar and sugi:

- Japanese cedar (sugi) and hinoki scans exist as textures (section 5). Species fit the bench and pavilion.
- Board size [unsourced, from general practice]: 18 to 25 mm thick, 90 to 120 mm tall, of which 20 to 35 mm shows above gravel, the rest buried or held by stakes. Length 1.2 to 2.4 m with butt joints on a stake.
- Fixing [unsourced]: 25 x 25 mm or round pegs of 30 mm driven behind the board every 60 to 90 cm, nailed or pegged through, or a cedar-board-on-edge with no fasteners wedged between stakes.
- Weathering [unsourced]: untreated cedar goes silver-gray in a year or two outdoors, then grows green algae and moss at the base in shade. Lichen takes many years.
- Life: no sourced figure for ground contact. In siding use, charred cedar is claimed to last 40 to 100 years with an estimated 80 to 100 in typical sources, but that is above ground and historic examples rot where siding touches masonry. https://nakamotoforestry.com/knowledge/how-long-does-shou-sugi-ban-last/ , https://www.livingetc.com/us/features/what-is-shou-sugi-ban . Untreated cedar in ground contact: expect about 10 to 15 years [unsourced].
- Charred (yakisugi): surface is black, alligatored, soot rubs off, fades to brown over time, re-oil every 10 to 15 years in one source. Gardening Know How claims rot resistance for raised beds with no year figure. https://gardeningknowhow.com/garden-how-to/info/shou-sugi-ban-raised-beds

Bamboo:

- Culm sizes [unsourced]: madake, 30 to 60 mm for low edging, or split halves 40 to 60 mm.
- Fixing [unsourced]: driven stakes or short whole culms set vertical in a line (close-set), or horizontal rails lashed to stakes with shuro-nawa (black palm-fiber rope). Palm rope is stiff, shrinks tight when wet, and is a standard binder for fences, with a caveat that black rope can bleed color. https://www.komeri.com/contents/smt/howto/knowledge/00310.html , https://www.monotaro.com/g/05027080/
- Weathering: green fades to yellow-brown then gray, a cosmetic change. https://pmc.ncbi.nlm.nih.gov/articles/PMC7225348/table/T1 (via search summary)
- Life: bamboo fences may last around 5 years outdoors, and faster in contact with soil or water. https://japanesegardens.jp/?p=6232 (search summary). Untreated bamboo in ground contact is under 3 years, and above ground 0.5 to 4 years in one construction table. https://jtfs.frim.gov.my/jtfs/article/download/653/521/746 . Split bamboo and poles on a cut slope showed only fading and fine cracks after 5 years. https://www.pref.tottori.lg.jp/secure/1110161/2018220-1.pdf
- Implication: bamboo edging is a short-lived, replace-every-few-years element, which is itself traditional for fences. In a real-time scene this does not matter, but it argues against bamboo as the permanent frame.

## 3. Ranking for this garden

1. Natural stone row, small and irregular, or moss lip with no object at all. Best fit to sourced tradition (heri-ishi, Ryoan-ji boundaries). Keeps the gravel the star. Cheapest to make read as real, if stones vary in size, tilt and spacing. Not what the owner asked for, so offer it as the baseline.
2. Weathered cedar board on edge (gray, with moss at the base). Matches the pavilion benches and the bamboo fence's palette, and a board is the easiest of the wood and bamboo options to make read real. Western adaptation, so keep it low, thin and a little irregular.
3. Charred cedar. Strong contrast with pale gravel, which fits a modern garden but clashes with the weathered pavilion. Do this only if the garden leans modern.
4. Bamboo, split halves or whole culms as a short staked edge with shuro lashing. Echoes the fence, but the tradition is fences, not edges, and it weathers fastest. Good as a small accent (for instance, one short run near the fence) rather than the whole border.
5. Cut granite kerb and kawara. Granite is what we have now in spirit and what reads fake when uniform. Kawara is attractive but needs a tile style that matches nothing else in this scene.

Up close, gravel to moss to edge, from memory [unsourced]: raked gravel ends in a soft, slightly crumbled line a few cm from the edge object, with a 2 to 4 cm band of unraked gravel; the edge object stands 2 to 3 cm proud with its top uneven; soil and fine grit have drifted against its foot; moss starts as a fringe on the outer side, pushes tendrils onto the face, and leaves the top bare; on the moss side the ground rises a little, so the moss meets the object at about the same height as the gravel.

## 4. Reference images (links only, none downloaded)

All are Wikimedia Commons file pages: `https://commons.wikimedia.org/wiki/` + the title. Licenses were read from the API. I could not view the images, so "edge visible" is not verified: check each before using it as a target. Descriptions are from the file metadata.

Gravel and moss edges (checked in Commons categories):

1. File:Dry-Garden-Ryoanji-3355.jpg (Public domain). Ryoan-ji dry garden.
2. File:Moss_Garden_in_Ryoanji_Temple.JPG (CC BY-SA 3.0). Moss at Ryoan-ji.
3. File:Gravel_in_Ryoanji_Temple.JPG (CC BY-SA 3.0). Gravel path at Ryoan-ji.
4. File:Ryoan-ji_10.JPG (CC BY-SA 3.0). Ryoan-ji, no description.
5. File:Ryoan-ji_13.JPG (CC BY-SA 3.0). Ryoan-ji, no description.
6. File:Weg_im_Ryōan-ji_Garten.jpg (CC0). Path in Ryoan-ji garden.
7. File:Honbo_Garden,_Tofukuji_13.jpg (CC BY-SA 4.0). Tofuku-ji Hojo garden.
8. File:Honbo_Garden,_Tofukuji_20.jpg (CC BY-SA 4.0). Tofuku-ji Hojo garden.
9. File:Kyoto_Tofuku-ji_Honbo-Garten_3.jpg (CC BY-SA 4.0). Tofuku-ji Hojo garden.
10. File:Sand_Garden_at_Tofukuji_Temple.jpg (CC BY-SA 2.0). Sand garden at Tofuku-ji.
11. File:Daitokuji-Zuihoin-Zuihotei-M1827.jpg (Public domain). Zuiho-in garden.
12. File:Zuiho-in_Daitokuji_(Kita-Ku_Kyoto)_SubTemple_hdsr_S5_12.jpg (CC BY 4.0). Zuiho-in.
13. File:Zuiho-in_Daitokuji_(Kita-Ku_Kyoto)_SubTemple_hdsr_S5_17.jpg (CC BY 4.0). Zuiho-in.
14. File:Garden_of_Ginkaku-ji_16.jpg (CC BY-SA 4.0). Ginkaku-ji garden.
15. File:Ginkaku-ji_Kyoto_124.jpg (CC BY-SA 4.0). Ginkaku-ji moss garden.
16. File:DaitokujiRyugeninHojyoSekitei.jpg (CC BY-SA 3.0). Ryugen-in Hojo stone garden, Daitoku-ji.
17. File:Zen_garden_at_Zenrinji_Eikando.jpg (CC BY-SA 4.0). Zen garden, Eikando.

Bamboo and charred wood:

18. File:Bamboo_fence,_Katsura_Rikyu_(3264746290).jpg (CC BY-SA 2.0). Bamboo fence, Katsura.
19. File:JapaneseBambooFence_YotsumeGaki.jpg (CC BY-SA 4.0). Yotsume-gaki, showing the lashings.
20. File:Ryōan-ji_treillis_bambous.jpg (CC BY-SA 4.0). Lashed bamboo lattice at Ryoan-ji.
21. File:竹囲い_(24775024077).jpg (CC BY 2.0). Bamboo enclosure.
22. File:ReSAWN-shou-sugi-ban.jpg (CC BY-SA 4.0). Burning wood, the shou sugi ban process.

Not found: no Commons image in any browsed category was labeled as gravel edging, kawara edging or wood-board edging. Sources worth a manual look: Flickr and Wikimedia searches for "yakisugi garden", "kawara edging", "take-gaki base". Wikimedia search was overloaded when I tried.

## 5. Free textures

All CC0 (https://polyhaven.com/license , https://docs.ambientcg.com/license/).

Poly Haven (asset list from https://api.polyhaven.com/assets?t=textures&c=wood ):
- japanese_cedar_planks, raw sawn vertical boards, up to 8192 px, https://polyhaven.com/a/japanese_cedar_planks (data from https://api.polyhaven.com/info/japanese_cedar_planks )
- hinoki_planks, knotty, up to 16384 px, https://polyhaven.com/a/hinoki_planks
- bamboo_wall_02 (culms), up to 16384 px, https://polyhaven.com/a/bamboo_wall_02 ; also bamboo_wall, bamboo_wall_03, bamboo_veneer
- weathered_brown_planks, https://polyhaven.com/a/weathered_brown_planks ; also raw_plank_wall, roof_planks, old_planks_02, moss_wood (a promising base for silvered wood with moss)
- Also in the list: japanese_hackberry_bark, japanese_zelkova_bark, sakura_bark.

ambientCG (query via https://ambientcg.com/api/v2/full_json ):
- Bamboo001A, B, C and Bamboo002A, B, C (green, beige, brown/old), 1K to 8K, https://ambientcg.com/a/Bamboo001C
- RoofingTiles011A through 015B (clay, some old, dirty or grey), https://ambientcg.com/a/RoofingTiles014B ; resolutions not returned by the API.
- Granite001A to 007A, Granite004B tagged rough/natural, https://ambientcg.com/a/Granite004B ; resolutions not returned.
- Charred wood: an ambientCG "burnt" search returned 0 results, and no Poly Haven asset is charred. Charred cedar has to be made, see section 6.

## 6. Build recipe

Principle: a believable edge is irregular, low, uneven in height, weathered, and grounded by moss and grit at the foot. Everything below is from general practice [unsourced] except the CC0 textures.

Recommended: weathered cedar board edge, 2 variants (bamboo accent optional).

Board piece (Blender Python, one mesh per piece, 6 to 10 variants):
- Length 0.8 to 2.4 m (random per piece), height 0.10 m, thickness 0.022 m.
- Sits 0.025 to 0.035 m proud of the gravel; vary +/- 0.006 m per piece along the run; slight tilt of up to 1.5 degrees in both axes.
- Bevel the top edge 2 mm; add 4 to 8 cm of random lift on one end of some boards for the "settled" look.
- Subdivide along the length with 3 cm noise on the vertex positions (0.8 mm amplitude) to break the straight line.
- Butt joints with a 1 to 4 mm gap and a visible stake (0.03 x 0.03, 2 cm proud of the top at only every second joint, or hidden).
- Corners: mitre, or one board over-runs and the next butts it (more natural than a perfect mitre).

Materials (bake in Blender, 1024 or 2048 px per piece set):
- Base: Poly Haven japanese_cedar_planks or weathered_brown_planks desaturated toward silver gray (hue near neutral, value 0.45 to 0.55). Roughness 0.8 to 0.9.
- Weathering mask baked from curvature plus a noise: darker end grain, lighter face.
- Moss and grit at the base: vertex color or second UV along height, 0 at the top to 1 at the buried 3 cm, driving a green-brown tint with noise. Mud and gravel flecks on the lowest 2 cm.
- Optional charred variant: base the same texture, multiply with a near-black (value 0.05 to 0.08), alligator-crack pattern from a Voronoi crack mask, with the cracks showing brown, roughness 0.55 on the plates and 0.9 in the cracks.

Ranked details that matter most for realism:
1. Irregular height and straightness (per-piece offset and tilt, noise on the top edge, small gaps).
2. Soft ground contact: moss fringe and grit drift at the foot, a small dark gap where gravel meets wood, gravel slightly piled against the board.
3. Weathered color variation between pieces (not one texture repeated): 6 to 10 variants with different hue and value, plus end-grain darkening.
4. Edge profile: rounded, slightly chipped top; thickness not perfectly uniform.
5. Gravel edge: a 2 to 4 cm unraked band and a few stones that stray over the line.
6. A few fixings (stakes, rope-bound bamboo stake tops) at some joints.
7. Normal and roughness maps at a modest resolution. These matter far less than 1 to 3 at the camera distance of the garden.

Rust-side alternative: build the strip procedurally from the same `perimeter()` loop in `src/scenery.rs` (around lines 240 to 250), adding per-segment height offsets from the existing `noise`, and sample the baked board texture with UV scaled to meters. This keeps one pipeline, but the Blender route gives better bevels and chips.

Bamboo accent (optional):
- Half-round culms 0.045 m diameter, 0.6 m long, set vertical side by side with 1 to 3 mm gaps, 0.04 m proud, tops cut at a slight angle, with a horizontal rail of the same bamboo and a lashing every 0.6 m: 4 wraps of palm rope, 6 mm, near-black, with a knot (ibo-musubi) as the visible detail.
- Material: Poly Haven bamboo_wall_02 or ambientCG Bamboo001B. Fade green toward yellow-gray as the age.

If the owner stays with stone: replace the strip by a row of 0.10 to 0.16 m irregular stones with 2 to 5 cm gaps and tilts, from the Granite004B ambientCG texture on a displaced icosphere-cut box, sized per heri-ishi (about 12 cm).

## Open items

- No sourced size for modern granite kerbs or wood-board edging; the numbers above are from general practice.
- No reference photo was verified for edge visibility. Pick final targets by eye.
