# Yozakura and a moon-viewing corner (2026-12-16)

Items 10 and 15 of the ranked plan in `2026-12-15-night-and-next.md`: the cherry trees lit at night, as at Kyoto's
spring light-ups, and a corner for watching the moon, with a sand cone after Ginkakuji's kōgetsudai, clumps of
susuki and a seat from which the moon stands over the pond and in it. The code is `src/yozakura.rs`,
`src/tsukimi.rs` and `src/susuki.rs`; the cone is raised in the gravel's field from `src/scenery.rs`.

## How Kyoto lights its cherries

- **Maruyama Park.** The Gion weeping cherry (ichijū shirohigan shidarezakura, the second tree, grown from seed of
  the first) is lit with LED floodlights during the blossom, with bonfire baskets (kagaribi) lit beside it at peak
  bloom ([Kansai Walker](https://www.walkerplus.com/article/225821/),
  [Kyoto City Tourism Association](https://ja.kyoto.travel/event/single.php?event_id=4081)). The light-up runs from
  about 18:00 to 22:00, from dusk into the night.
- **What the fixtures are.** Panasonic's 2016 trial on the Araida River cherry avenue in Sakata used nine LED
  spotlights, five of them its color-enhancing type, with different beam angles, and tested 3000 K against 5000 K
  ([Panasonic](https://news.panasonic.com/jp/topics/144351)). The trial's report gives no result for the two color
  temperatures. Old light-ups were lantern-lit; today's are electric, many disguised as paper lanterns
  ([Muza-chan](https://muza-chan.net/japan/index.php/blog/yozakura-hanami-special-night-illumination-kyoto)).
- **How landscape lighting uplights a flowering tree.** Trees with light foliage, and flowering trees, are lit best from a
  fixture close to the trunk; heavy canopies from outside the drip line. A small tree gets one 35 degree accent, two
  if it is seen from two sides; the beam grazes the trunk on its way up into the canopy. Narrow beams bring out bark
  and shadow, wide ones soften. The advice in every guide is "less is more"
  ([Kichler](https://kichler.com/tips-guides/landscape-lighting-guide/tree-lighting),
  [CAST Lighting](https://cast-lighting.com/blog/post/landscape-lighting-ideas-for-trees),
  [Dazuma](https://dazuma.us/blogs/question-about-lighting/how-to-use-uplighting-for-trees-and-landscaping)).
  CAST suggests 140 to 180 lm for a medium tree and 230 to 270 lm for a big one.
- **Glare and spill.** Iwasaki's floodlighting notes set the aim by the effect and by glare, ask for clear outlines
  with fine variation of light within the object, and prefer many small low-wattage fixtures to a few big ones, to
  cut spill ([Iwasaki Electric](https://www.iwasaki.co.jp/documents/jp/lighting/support/tech-data/plan/view.pdf)).
  Kyoto's landscape guideline shows temple eaves lit from fixtures hidden from view
  ([City of Kyoto](https://www.city.kyoto.lg.jp/tokei/cmsfiles/contents/0000296/296747/14-19.pdf)).

We found no source giving the fixtures, their power or their positions used at Maruyama, Daigo-ji, Hirano Shrine or Nijo
Castle; the choices below rest on the general practice above and on how those light-ups look in photographs we know.

## How Ginkakuji's sand is shaped

- **Kōgetsudai.** A flat-topped, symmetrical cone of white sand with smooth sides, 180 cm high, raked and reshaped
  every four to six weeks; it was much lower when first made. Its name is read as a platform facing the moon, and the
  moon is the Buddhist figure of enlightenment
  ([MLIT multilingual description R1-00462](https://www.mlit.go.jp/tagengo-db/en/R1-00462.html)). Other sources give
  two meters ([World History Encyclopedia](https://www.worldhistory.org/Ginkakuji/)). None gives its diameter.
- **Ginshadan.** The "sea of silver sand" beside it, a low raked plateau about two feet high, raked in wave lines
  (samon) and kept close to its early 1600s form; its sand throws moonlight into the main hall
  ([MLIT R1-00461](https://www.mlit.go.jp/tagengo-db/en/R1-00461.html),
  [Traditional Kyoto](https://traditionalkyoto.com/gardens/ginkaku-ji/)).
- **Katsura's tsukimidai.** A bamboo platform jutting from the broad veranda of the Old Shoin toward the pond. A
  modern architect's calculation has the moon seen twice from it, in the sky and on the pond, from 8 to 10 PM
  ([Japan Travel](https://en.japantravel.com/kyoto/kyoto-katsura-imperial-villa/13027),
  [Wikipedia](https://www.wikipedia.com/wiki/Katsura_Villa)).

## Tsukimi and susuki

The harvest-moon viewing (jūgoya) sets out five or ten stems of susuki, whose plumes stand in for ripe rice and are
held to keep evil away, with 12 or 15 dango on a sanbō offering stand
([nippon.com](https://www.nippon.com/en/features/jg00115/tsukimi-the-japanese-tradition-of-autumn-moon-viewing.html),
[Kikkoman](https://www.kikkoman.com/en/culture/foodforum/close-up-japan/35-2.html)). Miscanthus sinensis plumes open
in September, reddish at first, then silvery, and persist into the winter; the clumps are cut back in late winter or
early spring, as the new blades come ([NC State Extension](https://plants.ces.ncsu.edu/plants/miscanthus-sinensis/)).

Tsukimi is an autumn custom and rill is in cherry-blossom time. A spring garden that keeps susuki for the moon has
last year's clumps still standing, straw-colored, with silver-buff plumes and the first green blades at the heart.
We built that.

## What we built

- **Uplights (`src/yozakura.rs`).** Five fixtures under four of the nine sakura: two under the lone tree past the
  bridge, which the dry garden and the downstream views look at, as Maruyama lights its weeping cherry from more than
  one side; one each under the pair across the channel at the head of the alley; and one on the pond side of the tree
  between the pond and the river. Each stands 0.4 to 0.55 m from its trunk and aims at the heart of the crown, so the
  beam grazes the trunk and limbs on its way up. They are Bevy `SpotLight`s, warm white near 3000 K, with a soft beam
  (full to 18 degrees off axis, nothing past 41) and a 5.5 m range that ends just past the crown tops. They fade in
  between Dusk 0.55 and 0.95, as the halos round the lanterns do, and stay on through the night. The housings are a
  bronze bullet on a knuckle and a stake, 7 cm across, with a cowl past the lens, a hand above the ground in the grass.
- **The cone (`src/tsukimi.rs`).** A flat-topped cone 30 cm high, 80 cm across at the foot and 52 cm at the top, in
  the back half of the dry garden between the large stone and the two small ones. It is part of the gravel's height
  field, so it is the same gravel under the same light and texture. It began as walls the rake could not enter; since
  the owner's review it is packed sand (see "Packed sand" below), and the gravel round its foot is raked in five rings that meet the stones' rings on a line between,
  as the starting pattern from `tools/karesansui.py` does round the stones.
- **Susuki (`src/susuki.rs`).** Three clumps round the pond, built at startup: 200 arching leaves each, about
  seven in ten of them last year's straw-colored ones up to 1.15 m long and the rest short green blades at the heart,
  14 to 21 stalks 1.2 to 1.65 m tall, and plumes of 14 to 21 racemes, 18 to 28 cm long, that open and nod the way
  their stalk leans. A first pass with 70 leaves and smaller, upright plumes read as a few wisps in a Blender
  preview, so we tripled the leaves and made the plumes fuller. Each raceme is a ribbon
  cut from a drawn feather texture whose mips keep its alpha coverage, as `src/needles.rs` does for the pine. The
  plumes let 55 percent of the light through from behind, so the moon behind them makes them glow. Leaves, stalks
  and plumes carry the trees' wind attribute and sway on `trees::SwayMaterial` in the same breeze, so the wind lane
  can drive them with everything else.
- **The seat (`--cam 12`, `tsukimi::moon_view`).** On the meadow downstream of the pond, on the line from the moon
  through the pond's middle, a seated eye 0.9 m above the ground, set back so that the full-night moon, 15 degrees up,
  falls on the water as its reflection. The line runs 0.55 m to the far-shore side of the pond's middle, so the moon
  itself clears the bamboo behind the snow-viewing lantern. One clump stands in the seat's right foreground, one on
  the far shore under the moon, and one beside the snow-viewing lantern at the head of the pond. A test keeps every
  clump out of the foreground of the other eleven camera presets, after the first layout put one in front of
  `--cam 6`.

## Adopted and rejected

| Option | Decision | Reason |
|---|---|---|
| Fixtures close to the trunk, aimed up through the limbs | Adopted | The guides' advice for open, flowering trees; the limbs show dark against the lit blossom |
| Floodlights from outside the crown | Rejected | The guides keep that for dense canopies; it flattens a cherry's crown and lights the meadow round it |
| Warm white near 3000 K | Adopted | The warmer of Panasonic's two trial colors; it keeps the blossom pink-gold against the blue night grade, and the candles stay warmer still |
| Colored or projected light (Nijo Castle's recent shows) | Rejected | A festival effect, out of keeping with a garden's quiet |
| Spot shadows | Rejected | Each would redraw the crown and the meadow into its own map; the crowns' bent normals already darken their tops |
| Paper bonbori lanterns or kagaribi under the trees | Deferred | True to Maruyama and Hirano, but a second warm light source competes with the stone lanterns |
| Cone modeled in Blender as a separate mesh | Rejected | A separate mesh would need its own grain and rake marks matched by hand; in the height field it matches for free |
| A ginshadan (raised, raked plateau) | Rejected | The dry garden is 5 by 2.6 m; a plateau would fill it |
| Autumn susuki in fresh silver plumes | Rejected | Wrong for the season; last year's clumps, uncut, are what a spring garden has |
| Susuki from Blender as a glTF | Rejected | Built in Rust like the meadow grass, the clumps need no file round trip and the plume texture gets its mips at startup |
| A copy of `sway.wesl` | Not needed | The existing shader and material carry the clumps unchanged, so the wind lane's rebuild reaches them too |
| Tsukimi offerings (dango on a sanbō) | Deferred | Small props that read only close up |

## Numbers

- Susuki: each of the three variants has about 7,700 leaf and stalk triangles and 3,500 plume triangles, so the three
  clumps add about 34,000 triangles. The plume texture is 64 by 256 with a full mip chain.
- Uplights: five spot lights with shadows off, plus a few hundred triangles of housings.
- Cost from `--cam 4 --night 1`, alternating the old and new builds with `--bench 1 --passes`, median of 3: the main
  opaque pass took 3.25 ms against 3.53 ms before, the shadow pass 3.03 ms against 3.56 ms and the early prepass 1.61
  ms against both. Frame times were 61.8 ms against 57.8 ms, with one 147 ms outlier. Every one of those differences
  is within the noise of a GPU shared with a running game and several other lanes, so we measured no cost from this
  view. A second bench from the moon-viewing seat, where the clumps are close, was still queued when we wrote this.

## Weak points

- The spot lights cast no shadows, so a beam lights blossom on the far side of its crown that a real crown would
  shade, and lights anything it reaches past the tree.
- At night the housings show only as a lens glow, and in daylight they are small enough to miss.
- The clumps have no level of detail, and the moon-viewing seat's right-hand clump fills the top right of the frame
  with dark leaves; its plumes are out of the frame.
- We checked the cone in a shaded-relief render of the gravel field but not yet in a dusk or day shot from the game.
- The moon's reflection comes from the water code, which this lane did not touch.

## Packed sand (2026-12-16, after the owner's review)

The owner found the cone fake: the rake passed into it and dragged none of its sand, because its cells were walls.
Ginkakuji's cone is sand that the gardeners wet and tamp so it holds its steep sides, so ours is now the same
gravel with a packed core (`gravel::Field::core`). Below the core the sand holds any slope; above it, loose sand
slides as before. Where the rake or a foot shapes the sand below the core, the core drops to the new surface, and
what was cut rides on the tines and is set down where the stroke ends, where it slumps like any raked gravel. Cut
faces stay steep, as damp packed sand does. This extends Sumner, O'Brien and Hodgins (1998), whose sand, mud and
snow differ in their angles of repose: the core is a material with no angle at which it slides.

- **Slumping.** Each pair of points still computes one transfer, from both sides, and each side caps it at an
  eighth of the giver's loose sand, so the core is never dug into and the volume still holds exactly. Loose sand
  thinner than 0.01 mm stays put, so a slide down a cut face ends instead of trickling on.
- **The rake.** Its head and the cursor follow the sand's real surface (`Gravel::pick`, `Gravel::height_at`), not
  the flat rest level, so the head rides on the cone instead of sinking into it. A tine follows the mean level of
  the sand it crosses over 15 cm, so a stroke into the cone digs a ramp into its side and cuts across its top: in
  the test (`packed_sand_holds_until_the_rake_cuts_it`) one stroke through a 15 cm mound cuts its top to 8 cm.
- **Reshaping.** The panel's "Reshape the cone" (rake brush) builds the cone again with fresh packed sand, as the
  gardeners rebuild Ginkakuji's every four to six weeks. The loose sand raked off it stays where it lies.
