# Bridge materials: vermilion arched garden bridge (research, 2026-12-13)

Purpose: reference for a photoreal rework of `tools/blender/bridge.py` (6 m span, vermilion lacquered frame and rails, deck planks, four giboshi caps). Research only; nothing was downloaded. Every value is tagged **M** (measured in a published study or on a source page), **C** (from a published chart or catalogue entry) or **E** (our estimate, reasoned from sources; verify by eye against the reference photos before locking).

Evidence quality, stated up front: primary Japanese sources on this exact topic are thin online. The best hard facts are the Japanese Wikipedia article on Shinkyo (which cites shrine and repair records), the MLIT multilingual guide pages, the Tottori City giboshi-bridge restoration material, and general conservation literature (Getty, USDA Forest Products Laboratory, urushi photoaging papers). Pigment colors below are estimates, because we could not find a colorimetric measurement of an aged shu-urushi bridge. We did not view the photographs or texture previews as images; what each "shows" is taken from captions, categories and page text, so confirm visually.

## 1. What these bridges are built of

| Fact | Detail | Source tag |
|---|---|---|
| Shinkyo (Nikko), main timber | Zelkova (keyaki) per the Japanese Wikipedia article: the three cantilever "chi-no-ki" beams are zelkova logs; for the 1636 rebuild eleven 7-ken (about 12.7 m) zelkova beams were cut. The same article names no cypress. | C (secondary, cites records) |
| Shinkyo, finish by part | Beams finished in black lacquer, other wood in vermilion (shu) lacquer; painting began in 1792. A second source says the underside of the deck boards is black lacquer and everything else vermilion. Lacquer was renewed in 1918. | C |
| Shinkyo, metalwork | Decorative metal fittings added in 1636, described in 1901 as plated with a nanako-bori (fish-roe punch) pattern; fittings completed 1906. There are 10 newel posts (oya-bashira), each with a giboshi. In 1904 one Kan'ei-era giboshi was kept and nine were cast new by a Kanuma craftsman. | C |
| Shinkyo, repairs | Washed away 1902, rebuilt 1904 on the 1636 design; disassembly repair 1950-1956 replaced all timber except the three cantilever beams; major overhaul 1997-2005 for peeling paint and damage. | C |
| Sorihashi at Itsukushima (Miyajima) | The MLIT page for the Sumiyoshi Sorihashi says the modern bridge is a steel frame with hinoki (cypress) boards, about 21 m long, 5 m high, 6 m wide, slope over 40 degrees at the steepest point. The metalwork on the railings has been kept since the Edo period. The page does not mention paint. (Itsukushima's own Sorihashi is a separate bridge; one search summary conflated them, so treat the "hinoki over steel" statement as applying to Sumiyoshi per MLIT's page R3-00129 and verify before citing for Itsukushima.) | M (page text) |
| Kintaikyo (Iwakuni), unpainted timber bridge | Uses several species by drawing: sources disagree between 3 and 6 species (pine, hinoki, zelkova, chestnut, oak). Handrail is hinoki. Useful as a model of species assigned by function, not as a painted example. | C (travel/secondary) |
| Garden bridges generally | Wood allows the most forms, from log bridges to arched taiko-bashi. The Japanese Gardens Database says red bridges are now rare in gardens "maybe because you have to paint them frequently." | C |

Species by function, for the model (a mix of sourced fact and E): structural arch members and posts in zelkova or hinoki (zelkova is the sourced choice for Shinkyo; hinoki is the usual choice for boards and rails in modern builds); deck boards in hinoki or sugi (cedar) on modern rebuilds; modern garden bridges often use a steel or glulam frame under painted timber. Which parts are bare: the model should paint the stringers, posts, rails, mid rail, piles and beams; leave deck-board top surfaces bare or oiled and weathered (Sumiyoshi's boards are described as plain cypress), and treat the underside of boards as black lacquer on Shinkyo. Deck construction: boards laid across the arch with gaps; at Sumiyoshi, stair cleats were added in 1955 because before that "the only footholds were the gaps between the wooden boards." Posts rise from the stringers or a cap beam; rails run through them; giboshi sit on the newel posts at the ends, with metal fittings (kazari-kanagu) at joints. Exact joinery (mortise-and-tenon vs. through-bolted) was not found in primary sources; model it as visible rail-through-post with small metal collars at the ends (E).

What to build from this: keep the lacquered frame, but add (a) a black lacquer underside, (b) bare deck planks with a distinct color from the frame, (c) small bronze/copper joint plates at post-to-rail junctions, which Shinkyo and Sumiyoshi both have.

## 2. The red finish

### Pigment and binder facts

- Shu (vermilion, mercuric sulfide HgS, from cinnabar) is the costly traditional red; bengara (ferric oxide) is a duller red-brown; red lead (entan, Pb3O4) is orange. At Kasuga Taisha the main hall is repainted in real shu while other buildings use red lead; shrines painted wholly in "hon-shu" are rare. A Japanese source says shu is very stable and did not blacken in air, unlike red lead. (C, Japanese-language search summaries of academic PDFs; verify.)
- Counter-evidence on stability: vermilion is known to darken over decades. A 2021 Communications Chemistry study ties it to oxidation to mercury sulfate then reduction to elemental mercury at organic sites; chlorine impurities speed it. (M, literature.)
- Urushi photodegrades: UV causes photo-oxidation, pinholes, then microcracking and gloss loss. In a 2025 Coatings paper on pigmented urushi films, gloss loss ranged from about 55% (the best pigment) to over 60% (orpiment), with surface roughness up 27% to 70%. The summary we read did not confirm which pigment was best; treat the 55% number as "cinnabar-like, unconfirmed". (M, partial.)
- Real urushi is slow, thin and expensive; modern garden bridges are usually synthetic enamel or polyurethane "shu-iro" paint over primer. Lacquer is renewed on a cycle of years to decades (Shinkyo: 1792, 1918, then a 1997-2005 overhaul "to address peeling paint").

### Colors (estimates, E, sRGB 0-255 then linear 0-1)

| State | sRGB | Linear (Bevy base color) | Roughness | Notes |
|---|---|---|---|---|
| Current model | (222, 97, 49) | (0.72, 0.12, 0.03) | 0.42 | Reads orange and plasticky: the green channel is too high. |
| Fresh shu-urushi, high gloss | (205, 50, 32) | (0.61, 0.032, 0.014) | 0.18-0.25 (clearcoat 0.6, clearcoat roughness 0.08) | Wet, deep, slightly darker in recesses. Wikipedia's vermilion swatch #E34234 (227, 66, 52) is a mid-point for reference (C). |
| Fresh modern synthetic paint | (214, 62, 40) | (0.67, 0.048, 0.021) | 0.30-0.40 | Satin, uniform, less depth. |
| Aged, 5-15 years, sun side | (180, 62, 45) | (0.46, 0.048, 0.026) | 0.45-0.60 | Chalky satin, light fade toward salmon on top faces (lighter, lower saturation), darker in rain-streak lines. |
| Aged, shaded or wet side | (130, 38, 30) | (0.22, 0.019, 0.013) | 0.30-0.50 | Darkened toward maroon; microcrazed. |
| Flaking edge reveal | substrate color (see below) or a dull red-brown undercoat (110, 50, 35) | (0.16, 0.032, 0.017) | 0.7-0.9 | Appears first at arrises, joints, end grain and rail tops. |
| Handrail wear | rail top lightened toward bare wood (150, 90, 70) with a bright sheen | (0.31, 0.10, 0.06) | 0.25 | Wear polishes rather than dulls where hands slide. |

Distribution: gloss loss first on south-facing and horizontal faces (rail tops, post tops, stringer tops); flaking at edges, joints, and anywhere wood moves; dirt and algae streaks run down from post bases; rail tops polish where touched; the black-lacquered underside stays dark and glossy longer because it is shielded. Build as a roughness map plus a small damage mask, not just a color change.

## 3. Weathering of bare and underside wood near water

- Gray: UV breaks down lignin; the surface browns within about 0.01-2 mm, then rain leaches the brown products and a silver-gray layer 0.08-0.2 mm thick forms. Softwoods erode about 5-10 mm per century, denser hardwoods 2-5 mm. (M, FPL Feist 1983 and review summaries.)
- Water and fungi (E, general conservation knowledge, not found in a Japan-specific source): dark staining and mildew in damp spots; moss and algae on shaded wet horizontals; rot starts at end grain, joints and where water pools, and at the splash zone of piles at the waterline; checking (cracks) at end grain and along boards after repeated wetting.
- Distribution to paint on the model: gray-silver on sun-exposed bare deck tops; darker brown-black wet stain in the lower 15 cm of piles and along the stringer bottoms; green algae on the shaded lower faces and on the pile waterline band; moss in gaps between deck boards; dripping lines under post bases and rail ends; the arch underside is dark and damp with black lacquer where it exists, and shows white salts or pale mildew in the shade; end grain is darker (more absorption) and checked.

| State | sRGB | Linear | Roughness |
|---|---|---|---|
| New hinoki, honey | (225, 190, 145) | (0.75, 0.51, 0.28) | 0.55-0.65 |
| Weathered deck, dry gray | (120, 112, 104) | (0.188, 0.162, 0.138) | 0.80-0.90 |
| Damp or stained wood | (60, 52, 45) | (0.045, 0.034, 0.026) | 0.45-0.60 (wet is glossier) |
| Algae and moss | (70, 90, 40) | (0.061, 0.102, 0.021) | 0.85 |
| Black lacquer underside | (25, 22, 22) | (0.010, 0.008, 0.008) | 0.15-0.30 |

All E. The current plank base (0.12-0.19 linear, brown-gray) is in the right zone for dry gray, but the deck is missing the stained, mossy, grain-textured look; add a grain normal map and wet-edge variation.

## 4. Giboshi (post caps)

- Facts: giboshi are onion-bulb (jeweled-onion) caps on newel posts of old Japanese bridges. At Shinkyo they were cast (a Kanuma craftsman made nine in 1904). Bronze is the standard, per the Tottori castle restoration, where new giboshi were given a "nikurome" (boiled-black) finish to reproduce the Edo-period surface, i.e. a deliberately dark oxide, not shiny gold. At Shinkyo the fittings are plated and engraved, so some caps may be brighter. (C.)
- Aging outdoors (Getty bronze guidelines, general): patinas are usually green, with black areas where sulfur and soot deposit; rain-washed areas stay lighter and protected recesses keep black crusts; water pooling changes color and texture locally; handled high points can rub back to bare metal, then re-oxidize to a dull color. The brown to black to green sequence is the standard copper-alloy progression (from the GSA/Getty-style summaries): brown cuprite, then black sulfide, then blue-green carbonates/chlorides. In a Japanese garden setting with little soot, brown-black "nikurome-like" is the likely look for decades, with green streaks at the base and under the knob where water runs. (M for the progression, E for timing.)
- PBR: patina is non-metal, so it must switch off metallic. Metal is only visible on polished wear spots.

| State | Base color sRGB | Linear | Metallic | Roughness |
|---|---|---|---|---|
| Fresh cast bronze, bright | (190, 130, 80) | (0.515, 0.223, 0.080) | 1.0 | 0.28-0.35 |
| Nikurome/brown-black patina (default look) | (65, 48, 36) | (0.053, 0.030, 0.018) | 0.15-0.35 (oxide is mostly dielectric, keep a little) | 0.50-0.60 |
| Green verdigris streaks | (110, 150, 125) | (0.156, 0.305, 0.205) | 0.0 | 0.65-0.80 |
| Polished by touch or rain, on high points | (185, 135, 85) | (0.49, 0.25, 0.09) | 0.9-1.0 | 0.30-0.40 |

All E. The current material, metallic 0.85 plus a flat olive-brown (0.32, 0.27, 0.12), shows as a mid-gray, uniformly shiny metal; it needs a mask. Also the current shape is a lathe profile with a point; real giboshi have a flared base ring, a necked waist, the onion bulb, and a small tip.

What to build: one metallic/roughness/base-color texture set for the caps with a dark patina base, green streaks projected down from the bulb's underside and the base ring, and a worn bright zone on the shoulder; keep metallic near zero in streaks.

## 5. Free textures (check licenses before shipping)

Poly Haven and ambientCG are CC0. All entries below were read from catalogue pages or API responses; we have not seen the previews.

| Use | Asset | URL | Resolutions | License | Notes |
|---|---|---|---|---|---|
| Peeling dark paint on wood, best for flaking edges | Wood Peeling Paint Weathered (Poly Haven; Dimitrios Savva photos, Rob Tuytel processing) | https://polyhaven.com/a/wood_peeling_paint_weathered | 1K-8K | CC0 | Described as dark paint chipped to warm stained timber. Not red: use the alpha/mask pattern and swap in a red base. |
| Painted planks, weathered | Distressed Painted Planks (Rob Tuytel) | https://polyhaven.com/a/distressed_painted_planks | up to 16K | CC0 | Tags: weathered, painted, distressed. Good for rail and post paint wear. |
| Weathered planks | Weathered Planks, Weathered Brown Planks, Wood Planks Grey | https://polyhaven.com/a/weathered_planks , https://polyhaven.com/a/weathered_brown_planks , https://polyhaven.com/a/wood_planks_grey | 1K-8K+ | CC0 | Deck boards. Wood Planks Grey is the closest to gray weathered cypress. |
| Hinoki grain | Hinoki Planks (Charlotte Baglioni) | https://polyhaven.com/a/hinoki_planks | up to 16K | CC0 per Poly Haven policy (not re-confirmed on page) | Honey tone, straight grain, satin sheen; use as the "new hinoki" grain, tinted gray. |
| Japanese cedar | Japanese Cedar Planks | https://polyhaven.com/a/japanese_cedar_planks | not read | CC0 per Poly Haven policy | Alternative for deck boards. |
| Mossy planks | Moss Wood (Rob Tuytel) | https://polyhaven.com/a/moss_wood | up to 8K | CC0 | Tags: moss, planks, rough, old, green. For pile bases and underside. |
| Mossy beams | Beam Wall 01 (tags weathered, mossy), Brown Planks 07 | https://polyhaven.com/a/beam_wall_01 , https://polyhaven.com/a/brown_planks_07 | not read | CC0 | Optional. |
| Wood siding with moss (ambientCG) | Wood Siding 005, Wood Siding 008 | https://ambientcg.com/view?id=WoodSiding005 , https://ambientcg.com/view?id=WoodSiding008 | 1K-8K typical | CC0 | Tags dark, grunge, moss, planks. |
| Painted rough planks (ambientCG) | Planks 010 | https://ambientcg.com/view?id=Planks010 | 1K-4K | CC0 | Search summary: painted rough planks. |
| Bronze, dark and eroded | Metal 013, Metal 015, Metal 017 | https://ambientcg.com/view?id=Metal013 , https://ambientcg.com/view?id=Metal015 , https://ambientcg.com/view?id=Metal017 | up to 8K | CC0 | Tags: bronze, dark, eroded. Closest to a brown-black cast bronze. |
| Copper oxidation | Metal 058 C (also 058 A, B) | https://ambientcg.com/view?id=Metal058C | 1K-8K (JPG), PNG too | CC0 | Tags: copper, oxidation; procedural, 2024-08-10. Use for green or brown streak mask. Look not confirmed. |
| Red scratched/painted wood | None CC0 found on either site | | | | Paid or non-CC0 options exist (Texturecan Wood 0024, AITextured free but restrictive). Better to tint a CC0 peeling-paint set red. |

Gap: neither site has a CC0 copper-verdigris texture explicitly tagged "patina." Plan: use Metal 013/015 for the dark bronze base, Metal 058 C as a green mask source, or paint the streaks procedurally in Blender (noise driven by up-facing normals and downward gradient).

## 6. Reference photographs (links only; do not copy into the repo)

License notes are from each file page. "Shows" is inferred from captions and known bridge features; open them to confirm.

| # | Page | License | What it should show for the model |
|---|---|---|---|
| 1 | https://commons.wikimedia.org/wiki/File:NikkoShinkyo5593.jpg | Public domain (Fg2), 1500x1150 | Shinkyo, whole-bridge view of the vermilion lacquer, black underside contrast, shape of rails and posts. |
| 2 | https://commons.wikimedia.org/wiki/File:Japan_-_Tochigi,_Nikko_Shinkyo_-_may_2025.jpg | CC BY-SA 4.0 (Linedwell), 2048x1536 | Recent (2025) condition of the lacquer after the overhaul; fresh gloss and color. |
| 3 | https://commons.wikimedia.org/wiki/File:Sumiyoshi-taisha,_Sorihashi.jpg | CC0 (Saigen Jiro), 5728x3796 | Sorihashi at Sumiyoshi, steep arch, plain boards against vermilion rails, water reflection. High resolution, so useful for sampling color. |
| 4 | https://commons.wikimedia.org/wiki/File:Soribashi,_Itsukushima_Shinto_Shrine,_20240816_1721_4069.jpg | CC BY 4.0 (Jakub Halun), 5076x3388, Quality image | Itsukushima Sorihashi, rail and post detail, newel posts and caps at high resolution. |
| 5 | https://commons.wikimedia.org/wiki/File:Itsukushima_(Miyajima_Hiroshima)_hdsr_Sorihashi_S5_03.jpg | CC BY 4.0 (Hyppolyte de Saint-Rambert), 5328x4000 | Same bridge from another angle; one of five in a series (S5 01-05), so compare deck wear and paint. |
| 6 | https://commons.wikimedia.org/wiki/File:Tsukuda_Small_Bridge_Giboshi_2016_November.jpg | CC BY-SA 4.0 (Morio), 3840x2560 | Giboshi on a Tokyo bridge in the "Ornamental caps" category: the cap shape and color. |
| 7 | https://commons.wikimedia.org/wiki/Category:Shinkyo | per file | About 65 Shinkyo photos; pick close-ups for peeling and wear. Includes Kusakabe Kimbei "753 Sacred Bridge" (old, likely public domain; license not checked). |
| 8 | https://commons.wikimedia.org/wiki/Category:Sorihashi_of_Sumiyoshi_Taisha | per file | About 50 files, mostly wide views; none named as detail shots. |
| 9 | https://commons.wikimedia.org/wiki/Category:Sorihashi,_Itsukushima_Shinto_Shrine | per file | 21 files including "Sori-bashi (arched bridge), built in 1557"; best bet for finding rail and cap details. |
| 10 | https://commons.wikimedia.org/wiki/Category:Japanese_Red_Bridge | per file | Oamaru, New Zealand copy of Shinkyo: a foreign, non-heritage example of the same form. |

Not found: usable Commons close-ups of aged giboshi patina, Ritsurin, Koraku-en or Kenroku-en red arched bridges (those gardens' bridges listed are mostly stone, zigzag or log), or a photo of the underside of an arch. For those, take the photographer's route: a short list of search terms for the owner, "反橋 裏", "擬宝珠 緑青", "神橋 修理".

## What to build (summary recipe)

1. Frame: shu-urushi base (205, 50, 32) linear (0.61, 0.032, 0.014), roughness 0.25 with a clearcoat on rails; roughness map with gloss loss on up-facing surfaces and a flaking mask at edges and joints (based on the Poly Haven peeling paint set).
2. Underside and stringer undersides: black lacquer, linear about (0.010, 0.008, 0.008), roughness 0.2.
3. Deck: gray weathered cedar or hinoki, linear (0.19, 0.16, 0.14), roughness 0.85, with real grain and per-plank tint, moss in gaps.
4. Piles and splash zone: dark stain plus algae band at the waterline.
5. Giboshi: mostly nikurome brown-black (0.053, 0.030, 0.018) metallic 0.25 roughness 0.55; green streaks metallic 0; polished highlights metallic 1.0. Change the mesh to a flared base, neck, bulb and tip.
6. Add small bronze joint plates where rails meet posts.

## Sources

- https://ja.wikipedia.org/wiki/神橋 (Shinkyo: zelkova beams, black and vermilion lacquer, giboshi, repair dates)
- https://en.wikipedia.org/wiki/Shinkyo_Bridge (dimensions 28 m x 7.4 m x 10.6 m high; rebuilt many times)
- https://www.mlit.go.jp/tagengo-db/en/R3-00129.html (Sorihashi at Sumiyoshi: steel frame, cypress boards, dimensions)
- https://www.mlit.go.jp/tagengo-db/en/H30-00269.html (Shinkyo, vermilion, rebuilt 1904)
- https://www.mlit.go.jp/tagengo-db/R2-00004.html (Cedar avenue and Shinkyo)
- https://www.visitnikko.jp/spots/shinkyo-bridge
- https://www.gov-online.go.jp/pdf/hlj/20230901/hlj_202309_06-09_history_of_traditional_japanese_bridges.pdf (could not be fetched; 403)
- https://japanesegardens.jp/bridges-in-the-japanese-garden/ (garden bridge types, red bridges need frequent painting)
- https://www.city.tottori.lg.jp/www/contents/1647329364887/simple/giboshibashi_220311.pdf (Tottori giboshi bridge; nikurome finish)
- https://www.gov-online.go.jp/eng/publicity/book/hlj/html/202309/202309_04_en.html and https://en.wikipedia.org/wiki/Kintai_Bridge (Kintaikyo species)
- https://www.getty.edu/publications/bronze-guidelines/vol-1/8/ (outdoor bronze patina, streaking, wear)
- https://en.wikipedia.org/wiki/Vermilion (swatch #E34234)
- https://www.nature.com/articles/s42004-021-00610-2.pdf (vermilion darkening mechanism)
- https://www.mdpi.com/2079-6412/16/1/31 (pigmented urushi photoaging)
- https://spiral.imperial.ac.uk/bitstream/10044/1/43674/2/Thei%20Rivers%20Taylor%202016%20urushi%20based%20conservation%20of%20photodegraded%20Japan....pdf (urushi photodegradation and conservation)
- https://webharvest.gov/peth04/20041015025813/http:/www.fpl.fs.fed.us/documnts/pdf1983/feist83a.pdf and https://research.fs.usda.gov/treesearch/29235 (wood weathering)
- https://www.env.go.jp/chemi/tmms/husigi/hg_husigi_09.pdf and https://projects.mcah.columbia.edu/jaanus/node/1261 (shu, bengara, red lead usage)
- https://polyhaven.com/a/wood_peeling_paint_weathered , /distressed_painted_planks , /weathered_planks , /weathered_brown_planks , /wood_planks_grey , /hinoki_planks , /japanese_cedar_planks , /moss_wood , /beam_wall_01 , /brown_planks_07 (all under https://polyhaven.com/a/); API: https://api.polyhaven.com/assets?t=textures&c=wood
- https://ambientcg.com/view?id=Planks010 , WoodSiding005, WoodSiding008, Metal013, Metal015, Metal017, Metal058C; API: https://ambientcg.com/api/v2/full_json
- Commons files listed in section 6.
