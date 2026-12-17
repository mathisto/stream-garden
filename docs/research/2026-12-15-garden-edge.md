# The dry garden's edge

Date 2026-12-15. Code: `tools/blender/edging.py` builds the pieces, `src/edging.rs` lays and bends them,
`src/scenery.rs` calls it from `spawn_garden`.

The edge before this was a flat strip of dark stone, 9 cm wide and 5 cm above the gravel, with one
color and flat normals. From any distance it read as a plastic tray. The owner asked for a wooden border,
"similar to the stuff we use on the bench", or bamboo, and for research to decide.

## Edging raked gravel in Japan

What the sources support:

- Ryoan-ji's gravel is bounded by a clay wall on three sides and the abbot's veranda on the fourth, with moss
  around the rocks. No stone curb is mentioned
  ([Smarthistory](https://smarthistory.org/ryoanji-peaceful-dragon-temple)).
- The traditional stone edge under eaves is heri-ishi: natural stones about 12 cm across in one or two
  straight rows, leveled with a string. Smaller round stones of 6 to 10 cm are an alternative
  ([JAANUS, heri-ishi](https://projects.mcah.columbia.edu/jaanus/record/heriishi)).
- Amaochi is the strip of cobbles or gravel under the eaves that catches roof runoff, a drip line rather
  than a bed edge ([JAANUS](https://projects.mcah.columbia.edu/jaanus/node/5246)).
- Bamboo appears in gardens as fences (yotsume-gaki, sodegaki, misugaki) lashed with black palm-fiber
  rope. We found nothing describing bamboo as a gravel edge
  ([JAANUS](https://projects.mcah.columbia.edu/jaanus/node/1036)).
- Untreated bamboo lasts under about 3 years in ground contact
  ([Journal of Tropical Forest Science](https://jtfs.frim.gov.my/jtfs/article/download/653/521/746)),
  and bamboo fences around 5 years ([japanesegardens.jp](https://japanesegardens.jp/?p=6232)).

From general knowledge, unsourced: most temple dry gardens have no edge object. The gravel meets a wall,
a veranda, a moss bed or a cobble gutter. Boards and cut granite kerbs are later, garden-made or Western
adaptations.

## What we chose, and why

A weathered sugi board set on edge. Of the options the owner named, it is the one that can be made to read
as real at this camera distance, it shares the azumaya's bench timber (the same `japanese_cedar_planks`
scan retinted to weathered sugi), and it echoes the bamboo fence's palette without copying it.

Rejected:

- A natural stone row (heri-ishi), the best fit to tradition. It stays the fallback if the boards look too
  built, and it would reuse the river's rock scans.
- Bamboo as the whole edge: the tradition uses it for fences, and it would compete with the fence a meter
  behind the gravel. It could work as a short accent.
- Charred cedar (yakisugi): its black would clash with the silvered pavilion.
- A uniform cut kerb, stone or wood: uniformity is what made the old one read as fake.

## The boards

- Eight boards, 1.3 to 2.2 m long, 30 mm thick, standing 40 mm proud of the gravel and sunk 90 mm. The
  research suggested 22 mm and 25 to 35 mm proud. At 24 mm and 30 mm the edge vanished from camera 5,
  so we went slightly bolder.
- Each board's top arrises are worn round (3.5 mm), with two to five chips bitten out. The top wavers by
  about a millimeter, the board bows by up to 4 mm, and its thickness varies by 3 percent.
- The wood: the plank scan's grain with more contrast than the benches, a different gray and warmth per
  board, silvered in patches on top, pale where the arrises are worn, dark at the end grain, damp and
  dirty below the gravel line, gravel dust drifted against the inner foot and soil against the outer, and
  algae and a little dark moss creeping up the outer face. Baked by Cycles to 1024 px color, roughness
  and normal maps per board.
- Stakes, 34 mm square with a low pyramid top, stand behind every second joint on the outer side.

## Laying them

`src/edging.rs` walks the garden's four sides. The long sides run past the corners by a board's thickness
and the short ends butt against them, the way a carpenter would set them. Each side gets as many boards
as fit at about 1.7 m, chosen from 60 random picks for the least stretch, with gaps of 1 to 4 mm.

The garden's long sides follow the river, so they curve, and a straight 2 m board would stand off the
gravel by centimeters at its middle. Each board is bent to its run: the boards load as plain meshes, and
once they have, every placement gets its own copy with its vertices carried along the run's curve, its
normals and tangents turned with them. On top of that each board sits up to 5 mm higher or lower than
its neighbors, slopes up to 6 mm end to end and leans up to 1.1 degrees, as boards do once the ground
settles.

## Checks

- `the_runs_keep_the_boards_right_handed`: the frame each board is carried into is a rotation on every
  run, so faces keep their winding. A mirror would turn the boards inside out.
- `the_sizes_match_the_models`: the board lengths, thickness and stake size in Rust match the
  `stats.json` the Blender script writes.

Two traps cost a round each. Bevy 0.20 loads the materials in a glTF file as `GltfMaterial` assets, so a
`Handle<StandardMaterial>` loaded by the `Material0` label never resolves, and the boards drew nothing.
We now load the whole `Gltf` and convert with `bevy::pbr::gltf::standard_material_from_gltf_material`.
In Blender 5, a material's `diffuse_color` only colors the viewport, so the review render's ground
planes need a Principled base color.

## Weak points

- The gravel is not piled against the boards, and there is no unraked band along the inside edge.
- The moss at the outer foot is faint. The grass meets the board with no fringe of its own.
- All eight boards share one scan, so a sharp eye can find the same grain twice.
