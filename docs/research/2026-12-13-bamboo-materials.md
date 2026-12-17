# Bamboo materials for rill: culm, dried fence bamboo, cut ends, leaves, twine

Date: 2026-12-13. Research only; no code changed, nothing downloaded. Scope: a photoreal rework of the two groves
(`tools/blender/bamboo.py`), the takegaki fence (`fence.py`), the shishi-odoshi (`shishiodoshi.py`) and the tsukubai kakehi
(`tsukubai.py`).

Evidence labels used throughout: **M** = measured in a published study, **C** = from a published chart, table or
botanical description, **E** = our estimate (derived from the above plus physically based rendering practice; treat as a
starting point to tune against reference photos).

The web has little on this exact subject. Several things we wanted (Flora of China text, a Poly Haven texture preview, a
photo-by-photo look at each Commons file) were blocked or unreadable, and those gaps are named where they matter.

## 1. What we have now

| Asset | Base color (linear) | Roughness | Textures | Source |
|---|---|---|---|---|
| Grove culm | vertex color: base `(0.035,0.085,0.02)`, mid `(0.07,0.12,0.025)`, top `(0.12,0.14,0.035)`; node band `(0.16,0.17,0.11)` | 0.4 | none | `bamboo.py` lines 33-34, 231 |
| Grove leaf | `(0.05,0.12,0.02)` to `(0.11,0.18,0.04)` | 0.6, double sided | none | `bamboo.py` lines 35, 232 |
| Fence pole | `(0.3,0.24,0.1)`, `(0.24,0.2,0.1)`, `(0.2,0.19,0.15)` | 0.55 | none | `fence.py` TONES |
| Fence twine | `(0.035,0.03,0.026)` | 0.95 | none, a small cross block per tie | `fence.py` |
| Kakehi, shishi-odoshi | `(0.26,0.21,0.09)`, `(0.2,0.18,0.12)` | 0.5 | none | `tsukubai.py` BAMBOO |

Geometry notes that affect shading: the grove culm is a 10-sided smooth-shaded tube, with a one-ring 1.1x swelling and a
paler band at each node. The fence and kakehi poles are 10 to 12 sided tubes with a 12% swelling at nodes.

## 2. Why the culm looks shiny

Roughness 0.4 is the main cause, and it is wrong for bamboo. Measured gloss on an untreated round culm of a
*Phyllostachys* species is 8.8 GU at 60 degrees (**M**, [Polymers 2021](https://www.mdpi.com/2073-4360/13/20/3500), steam-treated
five-year-old *P. iridescens*; one study and one species, so a rough guide). 8.8 GU is satin, a long way from a lacquered
surface at 80+ GU. Roughness 0.4 on a smooth tube under an image-based light produces a bright, tight highlight line down
the whole length of every culm. A real culm does reflect more at grazing angles, but with a broad, soft sheen.

Contributing causes, all fixable:

1. **Uniform roughness.** Every vertex has the same value, so the highlight is continuous and clean. Real culms vary
   along the length: the wax bloom is rough and matte, the clean epidermis is satin, damaged or lichen-covered patches are
   rough.
2. **Saturated color.** Our base and mid greens are much more saturated than measured culm color (section 3.1). A strongly
   saturated, dark color makes the white specular highlight read as plastic or wet paint.
3. **No micro-variation.** Smooth normals, no fiber streaks, no bloom, no lichen. The eye reads this as a polished tube.
4. **Facet count.** Ten segments with smooth normals gives a good silhouette at a distance but the highlight stretches
   along the long axis; a normal map with along-axis fibers breaks it up.

**Recommended roughness.** Living green culm: 0.55 to 0.65 on the clean epidermis (**E**, calibrated to the 8.8 GU
measurement), rising to 0.8 to 0.9 on bloom and lichen via a roughness map. Dried and weathered bamboo: 0.65 to 0.8.
Leave reflectance at the default dielectric value (4% specular, Bevy's `reflectance` 0.5; **C**, standard PBR
practice, see [Filament](https://google.github.io/filament/Filament.html)).

**Clearcoat.** A true clearcoat is apt only for young, clean green culms, and a weak one: strength 0.1 to 0.15, clearcoat
roughness 0.45 to 0.55 (**E**). The reason is physical: the surface is a thin wax and silica layer over the epidermis, a
second reflective interface with grazing-angle sheen, which is what clearcoat models. For old, dull, lichen-spotted, dried
or weathered bamboo use none. If we have to choose one control, use roughness variation, not clearcoat.

## 3. Living culm (madake, moso, hachiku, kuro-chiku)

### 3.1 Color

Measured fresh culm color, CIELAB (D65 conversions to sRGB and linear are ours, with the same 40.9 / -6.7 / 17.6 numbers):

| Sample | L\* a\* b\* | sRGB | Linear | Label |
|---|---|---|---|---|
| Fresh moso, *P. pubescens* (= *edulis*) | 40.9, -6.7, 17.6 | `#606343` (96,99,67) | `(0.118,0.124,0.057)` | **M**, [J Wood Sci](https://jwoodscience.springeropen.com/counter/pdf/10.1007/BF01171226.pdf) |
| Fresh makino, *P. makinoi* | 36.0, -5.7, 19.6 | `#575635` (87,86,53) | `(0.095,0.094,0.035)` | **M**, [NCHU thesis](https://www.for.nchu.edu.tw/uploads/file/thesis/9a9d39a4-acec-46da-9f1e-8305bf54811d.pdf) |
| Fresh ma, *Dendrocalamus latiflorus* | 32.7, -5.3, 16.7 | `#4E4F32` (78,79,50) | `(0.077,0.077,0.032)` | **M**, [NCHU thesis](https://for.nchu.edu.tw/uploads/file/thesis/959fa9aa-4772-449e-89b2-31a0922d3b4d.pdf) |
| Outer epidermal layer of a flattened-bamboo board | L\* 30.2 | about `#4A4834` | about `(0.068,0.065,0.035)` | **M** (L\* only; a\* b\* guessed) |

Reading: measured fresh culm is a low-chroma olive-green, a\* only -5 to -7, much less saturated than a leaf. Our current
mid green `(0.07,0.12,0.025)` has green about 1.7x red and almost no blue; measured moso has red about equal to green.
**Our culm is too green.** The measured values are for the dried-then-measured outer surface, so a live culm in garden light
reads a little more saturated; the right target is between the measured olive and what we have.

**Recommended living culm albedo (linear, E, bracketed by M):**

| Role | Linear RGB | sRGB | Notes |
|---|---|---|---|
| Young culm (first summer), madake/moso | `(0.075,0.115,0.04)` | `#4D6339` | slightly yellow-green, fresh |
| Mature culm (2 to 6 years) | `(0.095,0.105,0.045)` | `#5C6A43` | olive, closest to measured |
| Old culm (7+ years) | `(0.14,0.13,0.06)` | `#695F3D` | yellower, duller, scarred |
| Node ring and ridge | multiply albedo by 1.25 and desaturate 30% | | nodes are paler, buff-olive |
| Internode wax bloom | blend toward `(0.30,0.30,0.26)` | | see 3.2 |
| Kuro-chiku (black), 2-3 years | `(0.03,0.028,0.025)` base, spots to `(0.012,0.01,0.01)` | | see 3.3 |

Fairchild (USDA, 1903) says culms of madake (his *P. quilioi*) reach 30 to 40 ft (9 to 12 m) at about 4 in (10 cm)
diameter, with internodes proportionally longer than moso; moso is over 50 ft with culms over 6 in; hachiku
(his "tachiku", *P. henonis*) 20 to 30 ft at just over 3 in with a thinner wall; and culms about 20 years old "lose
their beauty" with yellow, scarred stems (**C**,
[Japanese Bamboos, Fairchild 1903](https://archive.org/stream/japanesebamboost00fair/japanesebamboost00fair_djvu.txt),
pp. 15, 27-29).

### 3.2 Bloom, nodes, sheath scars

- **Wax and silica surface (C).** The moso epidermis is hard, multilayered and made of silica cells
  ([moso SEM study, AGRIS](https://agris.fao.org/search/en/records/65de60817c7033e84bead5fa)); the culm surface carries a wax
  layer that makes it resist wetting. Water contact angle on moso is about 70 degrees untreated and drops to about 46
  degrees after alkali wax removal; hachiku 68.8 to 48.7 degrees; giant timber bamboo (madake) 72.8 to 52.6 degrees (**M**,
  [BioResources 15(4) 2020](https://bioresources.cnr.ncsu.edu/wp-content/uploads/2020/09/BioRes_15_4_8202_Ra_Oh_Kim_Optimiz_Alkali_Pretreat_Wax_Removal_Bamboo_Culm_17834.pdf)).
  70 degrees is a mildly wettable, semi-waxy surface, not a glossy hydrophobic one. That fits a satin sheen, not a mirror.
- **White powder.** The best hits are secondary: a Flora of China summary of a *Phyllostachys* species lists young
  internodes "purple-green, becoming gray-green ... white powdery, glabrous"
  ([EOL, from Flora of China](https://eol.org/pages/2907759/articles)), and a USDA germplasm record lists the surface of
  young *P. nigra* culms (under two years) as "waxy". Illustrated Flora of Bambusoideae gives "a ring of white powder below
  the nodes" for related genera. For *P. nigra*, Fairchild describes an ash-gray line just below each node (**C**).
  We found no authoritative measurement of the bloom's thickness or reflectance.
  **Build as:** a pale, matte, low-saturation band on the lower 10% to 30% of each internode of young culms, fading over
  2 to 3 years, plus a faint powdery film over the whole young culm (**E**). Color `(0.30,0.30,0.26)` blended at 35% to 60%,
  roughness 0.85.
- **Node.** Two rings per node, a supra-nodal ridge above and a lower sheath scar ring: Wikipedia for madake, "two
  distinctive rings at the node" (**C**, [Wikipedia](https://en.wikipedia.org/wiki/Phyllostachys_bambusoides)); Kew
  GrassBase for the genus, most species have a distinct supra-nodal ridge and often swollen nodes
  ([GrassBase genus](https://www.kew.org/data/grasses-db/www/gen00485.htm)); for moso, "prominent ring-like sheath
  scars" (**C**, [Guadua Bamboo](https://guaduabamboo.com/blog/phyllostachys-edulis)). Our single 1.1x swelling is
  fine as silhouette. Add a texture: the sheath scar is a thin darker brown ring (linear `(0.08,0.06,0.03)`) with
  roughness 0.9, the ridge above it a paler bevel (**E**).
- **Dark spotting and lichen.** Older culms collect gray-green lichen patches and dark spots (**E**, from photographs we
  could not read here; the kuro-chiku spotting is **C**). Build as sparse, irregular, low-contrast patches on culms older
  than about 4 years: roughness 0.9, albedo `(0.14,0.15,0.12)` for lichen, `(0.03,0.025,0.02)` for dark spots.
- **Internode length and diameter.** Moso internodes 35 to 50 cm, thin-walled, yellow or light green, distally
  pubescent (**C**, [POWO](https://powo.science.kew.org/taxon/urn:lsid:ipni.org:names:415998-1/general-information)),
  shorter near the base and strongly tapered. Moso diameter at breast height averages 11 cm, up to 18 cm (**C**, [MDPI
  Plants 2024](https://www.mdpi.com/2223-7747/13/12/1625)). Madake: height about 20 m and diameter up to 10 cm (**C**, Wikipedia).
  Kuro-chiku: internodes 4 to 30 cm, black, pubescent when young, diameter 20 to 40 mm (**C**, Kew GrassBase; page
  `imp08019` was unreadable here, figures from the search summary). Our model uses 0.24 to 0.32 m spacing; for a
  garden madake grove 0.30 to 0.45 m near mid-height is better, shorter at the base (**E**).

### 3.3 Species cheat-sheet

| Species | Culm | Notes |
|---|---|---|
| Madake, *P. bambusoides* | dark green, very straight, long internodes, two rings per node | Arashiyama grove species |
| Moso, *P. edulis* | green, thickened short internodes at base, strongly tapered; sheaths light brown with dark blotches | 18 m, 11 cm typical |
| Hachiku, *P. nigra* var. *henonis* | thinner wall, straw-green; sheaths straw colored | 6 to 9 m, to 8 cm |
| Kuro-chiku, *P. nigra* | young culms green with dark brown to purple spots that spread until nearly black after 2 to 3 seasons, ash-gray line just below nodes; color depth depends on soil and light | Fairchild p. 29 (**C**) |

## 4. Dried bamboo in fences and water features

### 4.1 Color states

| State | Look | Albedo, linear (E unless noted) | Roughness | Evidence |
|---|---|---|---|---|
| Fresh-cut green | olive-green, satin, pale cream cut ends | `(0.09,0.10,0.045)` | 0.55 | M for color (3.1) |
| Cured straw / "seasoned" (3 to 12 months) | green to yellow-tan, outer skin intact | `(0.20,0.17,0.08)` | 0.6 | E; green chlorophyll fades with exposure ([NCHU thesis](https://for.nchu.edu.tw/uploads/file/thesis/959fa9aa-4772-449e-89b2-31a0922d3b4d.pdf)) |
| Shiratake (white bamboo, oil removed by heat or sun) | pale cream; ages to light amber | `(0.45,0.36,0.20)` aging to `(0.54,0.35,0.17)` | 0.5 | C: shiratake is made by removing the oil and drying in sunlight, and takes "a distinctive, light-amber color as it ages" ([Kyoto Travel](https://kyoto.travel/en/see-and-do/hiroakinakagawa.html)) |
| Susutake (smoked) | deep brown, satin, a century of hearth smoke | `(0.11,0.05,0.024)` | 0.4 | C: from thatched-roof houses, aged over 100 years, "colored a natural brown" by irori smoke ([Pinkoi listing](https://en.pinkoi.com/product/5TVXYSU4)); color value E. It is a rare craft material, not a fence staple. |
| Weathered gray | silver-gray, cracked, fibrous | `(0.32,0.30,0.27)` | 0.8 | C: UV breaks down lignin, washed away to leave "a cellulose-rich greyish surface" ([PMC UV study](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC6030306/)); value E |

**How fast it changes (mixed C and E).**
- A 12-month Korean field study of culms found color change (delta E) rose sharply in the first 3 months and then slowed,
  and the bamboo got lighter (delta L positive), unlike wood, which grays and darkens
  ([J Wood Sci 2016](https://jwoodscience.springeropen.com/articles/10.1007/s10086-016-1562-7); paper not readable
  here, taken from search summaries). Lab UV on moso: reddish-yellow after 28 days, then lighter after 56 days
  ([BioResources 10(1)](https://bioresources.cnr.ncsu.edu/BioRes_10/BioRes_10_1_1617_Yu_FYXY_Surface_Color_Mod_Lignin_Degrad_Fragment_Identification_6536.pdf)).
- Practical rule for the game, estimated: green fades to yellow-tan within one summer, tan to gray over 2 to 5 years
  outdoors. Fresh-cut tubes (the shishi-odoshi) stay green only if kept wet and shaded; a tube in a trickle of water
  grows dark patches and moss within months.
- Fence life: one Japanese-gardens source says in contact with water or soil bamboo weathers fast and a fence may last only
  around 5 years, but ages gracefully (**C**, search summary of
  [Japanese Gardens](https://japanesegardens.jp/?p=6232); that page returned 404 when fetched, so this is thinly
  verified); another gives "green bamboo gradually changes to a sooty brown over several years". Replacement cycles of
  5 to 12 years are common claims from retailers and are unverified.

### 4.2 Cut ends

No authoritative description found; this section is **E**, from what the material is.
- The cut face is a ring: the wall is a thin ring around a hollow, 4 to 10 mm thick for the garden poles we model,
  thicker in madake than hachiku.
- Outer edge: a thin dark green or brown skin line (the epidermis), 0.3 to 0.5 mm wide.
- Wall body: cream to pale yellow-tan fiber with visible fine radial vascular dots, denser toward the outside.
- Inside: smooth, pale ivory, a satin film lining the hollow; at a node cut the diaphragm is a solid pale disc.
- Old cut ends darken to gray-brown, split lengthwise, and fray; fresh ends of hachiku or madake used for fences
  are often capped by cutting just above a node so the end is a solid disc.
- Material values: cut face albedo `(0.45,0.38,0.22)` fresh, `(0.20,0.15,0.09)` after a year, roughness 0.9, no
  clearcoat, hollow with 55 to 65% of the diameter open.

### 4.3 Black palm-fiber twine (shuro-nawa)

- Black twine (some-nawa) binds bamboo fences; brown palm rope binds supports to trees and straw wrappings
  (**C**, [Nara National Research Institute for Cultural Properties](https://www.nabunken.go.jp/org/bunka/jgd/pages/HempPalmRope.html)).
  It is made from the fiber of the hemp palm (*Trachycarpus fortunei*), is water resistant, and was in garden use by the
  Muromachi period. A 1928 garden book lists shuro fibre ropes dyed black as the usual tie
  ([Gardens of Japan, via Gardenvisit](https://www.gardenvisit.com/book/gardens_of_japan_1928/garden_parts_and_accessories/shuro_fibre_ropes)).
- A Kenninji fence is tied with "coarse brown or black palm rope" (**C**,
  [JAANUS](https://projects.mcah.columbia.edu/jaanus/node/3130)). So brown is not wrong, but black is the formal default.
- Look (E): a 3 to 4 ply twisted cord about 3 to 5 mm thick, black dyed, with stray hairy fiber ends making the edge
  fuzzy, and tail ends left uncut and loose in decorative knots. Wrapped two to four turns, then a cross or "bundle" knot.
  Black twine fades to charcoal brown outdoors.
- PBR: albedo `(0.015,0.014,0.012)` fresh, `(0.04,0.036,0.03)` weathered, roughness 0.9, specular 0.3 (fibrous, no
  sheen), a normal map with the twist pitch visible, and fuzz via a thin alpha-tested hair card or a sheen term if the
  renderer has one (**E**). Our current `(0.035,0.03,0.026)` is right for weathered twine; fresh twine should be darker.
- Replace the cross block with a real wrap: a thin tube of 3 to 4 cm length spiraled around both poles plus a
  small knot, or at minimum a normal-mapped band.

## 5. Leaves

| Property | Value | Label |
|---|---|---|
| Blade size, *P. bambusoides* | 8 to 14 (to 20) cm long, 1 to 2.7 (4.5) cm wide, lanceolate, underside glaucescent (grayish-blue) | **C**, [Flora of New Zealand](https://floraseries.landcareresearch.co.nz/taxa/1c4dd88e-1417-478c-b232-2930b9147fe3) |
| *P. nigra* blade | 4 to 13 cm | **C**, [Wikipedia](https://en.wikipedia.org/wiki/Phyllostachys_nigra) |
| Upper side color | rich mid green, albedo linear `(0.045,0.10,0.025)`, sRGB about `#3A5E2C` | **E**, from leaf color ranges |
| Underside | paler, bluish-gray green, `(0.09,0.14,0.07)`, roughness 0.5 | **C** for glaucous, color **E** |
| Roughness | 0.5 to 0.6 upper, 0.7 underside | **E**; epicuticular wax of *P. aurea* leaves (alkyl esters, alkanes) gives a thin satin sheen ([search summary of cuticle study](https://www.degruyterbrill.com/document/doi/10.1515/hf-2025-0110/html)) |
| Translucency | transmission tint `(0.22,0.38,0.08)` at about 20 to 30% strength, thickness map about 0.15 | **E**; leaf reflectance peaks near 550 nm and chlorophyll absorbs blue and red ([Jacquemoud and Ustin, leaf optics](https://sites.bu.edu/cliveg/files/2023/10/leaf-optics-jacquemoud-ustin.pdf)), so transmitted light is yellow-green, never blue |
| Old leaves | yellow-ochre `(0.28,0.23,0.06)`, ending in tan, curled; leaves of odd-year culms turn yellow in spring and drop as new ones flush | **E** for color; **C** for the cycle ([Frontiers in Plant Science 2020](https://www.frontiersin.org/journals/plant-science/articles/10.3389/fpls.2020.00550/pdf), [PMC7225348](https://pmc.ncbi.nlm.nih.gov/articles/PMC7225348)) |
| Posture | blades fold along the midrib, 5 to 8 per branchlet, hanging nearly straight down and fanning from twig tips; foliage clusters at the top third of the culm | **E** |

Our leaf greens (the bracket `(0.05,0.12,0.02)` to `(0.11,0.18,0.04)`) are in range. What we lack:
a paler glaucous underside, 5 to 15% yellow-ochre leaves per grove (more in late spring), a midrib line, and
backlit translucency. Without translucency the grove reads dark in backlit shots, which is the iconic Arashiyama look.

## 6. Free textures (CC0)

All fetched live on 2026-12-13.

| Asset | URL | What it is | Resolutions | License | Verdict |
|---|---|---|---|---|---|
| **Poly Haven, Bamboo Wall** (`bamboo_wall`, by Amal Kumar) | [page](https://polyhaven.com/a/bamboo_wall) | Photo-based PBR of bamboo culms ("bamboo culm", "bamboo pole"), described as organic raw-wood grain, subtle wear, natural matte finish; 2 m wide; released Aug 2026 | 1K to 8K; maps: diffuse, normal (GL and DX), roughness, displacement, AO, ARM | CC0 | Best candidate for culm color, fiber, and roughness reference. Cannot tell from text alone whether the pole surface is the epidermis or sanded; check the preview. |
| Poly Haven Bamboo Wall 02, 03, Bamboo Veneer | [`bamboo_wall_02`](https://polyhaven.com/a/bamboo_wall_02), [`bamboo_wall_03`](https://polyhaven.com/a/bamboo_wall_03), [`bamboo_veneer`](https://polyhaven.com/a/bamboo_veneer) | same family and veneer; not fetched individually | | CC0 (Poly Haven policy) | Look at previews; the veneer is likely flat-sawn strips, not useful for round culms |
| **ambientCG Bamboo 001 A/B/C** | [Bamboo001A](https://ambientcg.com/view?id=Bamboo001A) | Procedural, tags Bamboo, Green, Natural, Wall, Wood, about 1.3 m | 1K to 8K, JPG and PNG | CC0 | Procedural, so ignore for photorealism; the culm and node layout may still help as a layout guide. Could not see what it shows. |
| ambientCG Bamboo 002 A/B/C | [Bamboo002A](https://ambientcg.com/view?id=Bamboo002A) | Procedural, tags Bamboo, Green, Wall, Wood, about 2.6 m; 15,372 downloads | 1K to 8K | CC0 | same caveat |
| ambientCG Rope 001, 002, 003 | [Rope001](https://ambientcg.com/view?id=Rope001) | Procedural rope or string, beige, light | 1K to 8K | CC0 | Use the normal and roughness only; multiply the albedo to near black for shuro-nawa. Not palm fiber specifically. |
| Poly Haven Palm Tree Bark | [`palm_tree_bark`](https://polyhaven.com/a/palm_tree_bark) | Fibrous palm trunk; fiber look but not twine | to 8K | CC0 | Optional source for fuzzy dark fiber detail |

Not found: a CC0 scan of a single weathered or dried bamboo pole, a bamboo fence photoscan, or palm-fiber rope. Other
bamboo textures that surfaced (Poliigon, Texturecan, AITextured) are paid or have a custom license, so we skipped them.
The aitextured.com ones say free for personal and commercial use but are not CC0.

### 6.1 If no scan fits: build a culm texture procedurally

What it must have to read as bamboo (**E**, from the structure above):
1. **Along-axis fibers.** Anisotropic noise: stretch 3D noise 40 to 80 times along the culm axis, two octaves, giving
   fine streaks in color and roughness (fibers run parallel to the axis, which Poly Haven's scan will show).
2. **Per-internode color jitter.** Each internode gets a hue and value offset of about +/-6% so adjacent internodes
   differ, as on a real culm; keep nodes consistent.
3. **Node geometry as a map.** A height ridge about 5 to 8 mm wide at the supra-nodal ridge and a pale buff ring at the
   sheath scar; the ridge pair sets the node look more than the swelling.
4. **Bloom.** A pale matte gradient hugging the lower third of each internode of young culms, with ragged edges.
5. **Roughness.** Satin base 0.55, 0.15 variation, bloom at 0.85, node scar at 0.9, and a thin low-roughness 0.4 streak
   mask for the most polished young internodes only.
6. **Spots and lichen** for age: sparse (1 to 4% coverage) blotches.
7. **Wrap vertically.** UV so U wraps the circumference and V runs along the culm, tiling per internode, not per
   culm. Our current `bamboo.py` writes vertex colors only; the GLB exporter needs UVs (a Blender cylindrical unwrap, or a
   per-ring `u = k/segs`, `v = distance along axis` assignment in the builder).

A Bevy-side alternative: a single shared tiling culm texture (one internode, 512 by 1024, tiled in V with random V offset
per culm via the existing `_WIND` custom attribute channel or a second UV), sampled with triplanar-free UVs. This keeps the grove cheap.

## 7. Reference photographs (Wikimedia Commons)

I could only read file metadata (title, license, description), not view the images, so the notes say what the file is
documented to show plus what to check on it. Open each page and compare against section 3 and 4.

| # | File and page | License, author | What matters for a model |
|---|---|---|---|
| 1 | [Bamboo Forest, Arashiyama, Kyoto, Japan.jpg](https://commons.wikimedia.org/wiki/File:Bamboo_Forest,_Arashiyama,_Kyoto,_Japan.jpg) | CC BY-SA 4.0, Basile Morin | Six-shot long-exposure focus stack, 6558x4372: culm density, spacing, color at distance, how light falls through leaves, whether highlights show as streaks or soft sheen |
| 2 | [Sagano Bamboo forest 16.jpg](https://commons.wikimedia.org/wiki/File:Sagano_Bamboo_forest_16.jpg) | CC0, Immanuel Giel | Sagano grove at 4608x3456; culm base color, mid-height diameter, ground cover. CC0, so reusable if we ever want a backdrop. Siblings 17 to 20 in the same set. |
| 3 | [JapaneseBambooFence YotsumeGaki.jpg](https://commons.wikimedia.org/wiki/File:JapaneseBambooFence_YotsumeGaki.jpg) | CC BY-SA 4.0, user サフィル | Yotsume-gaki ("four-eye"): thin verticals and horizontals, grid proportions, ties at every crossing, bamboo color and twine look |
| 4 | [JapaneseBammbooFence TakeHoGaki.jpg](https://commons.wikimedia.org/wiki/File:JapaneseBammbooFence_TakeHoGaki.jpg) (title misspelled on Commons) | CC BY-SA 4.0, サフィル | Take-ho-gaki, a fence of bamboo twig-tips; reference for the brushy leafed-branch look. Same uploader's MisuGaki (misu-gaki, bamboo blind) is the third of the set. |
| 5 | [光悦垣.jpg (Koetsu-gaki)](https://commons.wikimedia.org/wiki/File:%E5%85%89%E6%82%A6%E5%9E%A3.jpg) | CC BY-SA 3.0, Japanese Wikipedia contributor | Koetsu-gaki at Koetsu-ji, curved, split bamboo on a diagonal frame; shows twine and the aged, weathered-gray tones of a long-standing fence |
| 6 | [Bamboo fence, Katsura Rikyu (3264746290).jpg](https://commons.wikimedia.org/wiki/File:Bamboo_fence,_Katsura_Rikyu_(3264746290).jpg) | CC BY-SA 2.0, KimonBerlin | A palace-grade fence in good repair; compare with the gray fences for weathering range. Category also has Katsura-gaki and Hogaki subcategories. |
| 7 | [Shisendo DSC0507.jpg](https://commons.wikimedia.org/wiki/File:Shisendo_DSC0507.jpg) | Public domain, Fg2 | The shishi-odoshi at Shisen-do, Kyoto, an original; tube proportions, pivot, and the aged bamboo color against stone and moss |
| 8 | [Shishi-Odoshi in Rakushisha.jpg](https://commons.wikimedia.org/wiki/File:Shishi-Odoshi_in_Rakushisha.jpg) | CC BY-SA 3.0, そらみみ | A second Kyoto shishi-odoshi in a poet's house garden; supply, cut end of the spout, weathered finish |
| 9 | [Himeji Gardens 6.JPG](https://commons.wikimedia.org/wiki/File:Himeji_Gardens_6.JPG) | CC BY-SA 3.0, Marionlad | Shishi-odoshi plus lantern, in Adelaide: a younger, greener tube for the fresh-cut look, 1024x768 only |
| 10 | [Kew Gardens Tsukubai.jpg](https://commons.wikimedia.org/wiki/File:Kew_Gardens_Tsukubai.jpg) | CC BY-SA 3.0, Jared Preston | A tsukubai in a Western garden: basin, ladle and bamboo spout (check whether a kakehi is present) |
| 11 | [Chozubachi in Sanzen'in.jpg](https://commons.wikimedia.org/wiki/File:Ch%C5%8Dzubachi_in_Sanzen%27in,_-20_September_2009_a.jpg) | CC BY 2.1 jp, 篁 | A water basin in Kyoto, 3456x2304; check for kakehi shape and moss, and how the bamboo ages next to stone |
| 12 | [Black Bamboo Stems.JPG](https://commons.wikimedia.org/wiki/File:Black_Bamboo_Stems.JPG) | CC BY-SA 3.0, Rob Cowie (assumed) | Kuro-chiku stems from one plant (UK): young green, spotted and fully black culms side by side |
| 13 | [Phyllostachys nigra forma punctata, Huntington](https://commons.wikimedia.org/wiki/File:Phyllostachys_nigra_forma_punctata_-_Huntington_Botanical_Gardens_-_San_Marino,_CA_-_DSC01198.jpg) | CC0, Daderot | 3648x5472 punctata culm: dark spot pattern on olive-green culms |

Gaps: no Commons file turned up for a kenninji-gaki by name (searches for "kenninji" returned nothing relevant;
the JAANUS entry describes it in words), and none for a kakehi over a tsukubai (the Tsukubai category has 100+ files,
so scanning it directly, for example [Category:Tsukubai](https://commons.wikimedia.org/wiki/Category:Tsukubai) with its
Ryoanji subcategory, is the next step). Wikimedia search was intermittently overloaded.

## 8. What to build, in order of payoff

1. **Roughness and clearcoat, 10 minutes:** culm roughness 0.4 to 0.6, drop clearcoat entirely, fence 0.55 to 0.7,
   kakehi and shishi-odoshi 0.5 to 0.55 (fresh) or 0.65 (weathered) (**E**).
2. **Desaturate the culm color** toward the measured olive (section 3.1); keep the top-of-culm brightening.
3. **UV the tubes and add one shared culm texture set** (albedo with bloom and node ring, roughness, normal with
   fibers). Start from Poly Haven `bamboo_wall` if its preview shows a real epidermis; else procedural (6.1).
4. **Per-asset aging.** Grove culms: 70% mature, 15% young (paler, bloomed), 15% old (yellower, lichen). Fence: weathered
   straw to gray. Kakehi and shishi-odoshi: fresh green with darker wet patches near water.
5. **Cut ends** as capped hollow rings with pale fiber (4.2); **twine** as dark fuzzy twisted wraps (4.3).
6. **Leaf upgrade:** paler underside, 10% yellowing, translucency (section 5).
7. **Check:** 390 px and 1280 px renders under backlight, comparing against photos 1 to 3 and 7.

## 9. Open questions and weak spots

- Flora of China, Kew GrassBase and USDA GRIN pages refused or errored, so species descriptions come from search
  summaries; the white-powder claim has no direct botanical quote for Phyllostachys.
- The 8.8 GU gloss value is for steam-treated *P. iridescens*, not a garden madake. It supports "satin", not an exact roughness.
- The J Wood Sci 2016 weathering paper and the Springer link were not readable; weathering rates are from abstracts.
- ambientCG Bamboo 001/002 appearance is unknown (no readable preview), and Poly Haven `bamboo_wall` may be a
  sanded culm panel; open both previews before committing.
- No source found for cut-end appearance, shuro-nawa ply and thickness, or susutake in fences.

## Sources

Botany and forestry
- https://en.wikipedia.org/wiki/Phyllostachys_bambusoides
- https://en.wikipedia.org/wiki/Phyllostachys_edulis
- https://en.wikipedia.org/wiki/Phyllostachys_nigra
- https://archive.org/stream/japanesebamboost00fair/japanesebamboost00fair_djvu.txt (Fairchild, Japanese Bamboos, USDA 1903)
- https://powo.science.kew.org/taxon/urn:lsid:ipni.org:names:415998-1/general-information (read via search summary)
- https://www.kew.org/data/grasses-db/www/gen00485.htm and https://www.kew.org/data/grasses-db/www/imp08019.htm (403 on fetch; search summary)
- https://eol.org/pages/2907759/articles
- https://guaduabamboo.com/blog/phyllostachys-edulis
- https://www.mdpi.com/2223-7747/13/12/1625
- https://floraseries.landcareresearch.co.nz/taxa/1c4dd88e-1417-478c-b232-2930b9147fe3
- https://treesandshrubsonline.org/articles/phyllostachys/phyllostachys-nigra/
- https://agris.fao.org/search/en/records/65de60817c7033e84bead5fa (moso epidermis SEM)
- https://bioresources.cnr.ncsu.edu/resources/further-understanding-of-the-silicon-morphological-fundamentals-of-bamboo-culm/

Surface, wax, gloss, color, weathering
- https://bioresources.cnr.ncsu.edu/wp-content/uploads/2020/09/BioRes_15_4_8202_Ra_Oh_Kim_Optimiz_Alkali_Pretreat_Wax_Removal_Bamboo_Culm_17834.pdf
- https://www.mdpi.com/2073-4360/13/20/3500
- https://jwoodscience.springeropen.com/counter/pdf/10.1007/BF01171226.pdf
- https://for.nchu.edu.tw/uploads/file/thesis/959fa9aa-4772-449e-89b2-31a0922d3b4d.pdf
- https://www.for.nchu.edu.tw/uploads/file/thesis/9a9d39a4-acec-46da-9f1e-8305bf54811d.pdf
- https://jwoodscience.springeropen.com/articles/10.1007/s10086-016-1562-7
- https://www.ncbi.nlm.nih.gov/pmc/articles/PMC6030306/
- https://bioresources.cnr.ncsu.edu/BioRes_10/BioRes_10_1_1617_Yu_FYXY_Surface_Color_Mod_Lignin_Degrad_Fragment_Identification_6536.pdf
- https://www.degruyterbrill.com/document/doi/10.1515/hf-2025-0110/html
- https://www.frontiersin.org/journals/plant-science/articles/10.3389/fpls.2020.00550/pdf
- https://pmc.ncbi.nlm.nih.gov/articles/PMC7225348
- https://sites.bu.edu/cliveg/files/2023/10/leaf-optics-jacquemoud-ustin.pdf
- https://google.github.io/filament/Filament.html

Japanese garden craft
- https://www.nabunken.go.jp/org/bunka/jgd/pages/BambooFence.html
- https://www.nabunken.go.jp/org/bunka/jgd/pages/HempPalmRope.html
- https://projects.mcah.columbia.edu/jaanus/node/818 (takegaki)
- https://projects.mcah.columbia.edu/jaanus/node/3130 (kenninjigaki)
- https://www.gardenvisit.com/book/landscape_gardening_in_japan_1912/chapter_6_garden_enclosures/open_bamboo_fencing_with_climbers_-_yotsume_gaki
- https://www.gardenvisit.com/book/gardens_of_japan_1928/garden_parts_and_accessories/shuro_fibre_ropes
- https://kyoto.travel/en/see-and-do/hiroakinakagawa.html (shiratake)
- https://en.pinkoi.com/product/5TVXYSU4 (susudake, seller page)
- https://japanesegardens.jp/?p=6232 (404 on fetch; search summary only)
- https://www.akiyajapan.com/glossary/irori

Textures
- https://polyhaven.com/a/bamboo_wall , https://api.polyhaven.com/info/bamboo_wall
- https://polyhaven.com/a/bamboo_wall_02 , https://polyhaven.com/a/bamboo_wall_03 , https://polyhaven.com/a/bamboo_veneer , https://polyhaven.com/a/palm_tree_bark
- https://ambientcg.com/view?id=Bamboo001A , https://ambientcg.com/view?id=Bamboo002A , https://ambientcg.com/view?id=Rope001
- https://ambientcg.com/api/v2/full_json?q=bamboo , https://ambientcg.com/api/v2/full_json?q=rope

Photographs (Wikimedia Commons)
- https://commons.wikimedia.org/wiki/Category:Tsukubai , https://commons.wikimedia.org/wiki/Category:Shishi-odoshi
- https://commons.wikimedia.org/wiki/Category:Phyllostachys_nigra
- file pages listed in section 7
