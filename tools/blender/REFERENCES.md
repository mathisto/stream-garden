# Sakura tree references

`sakura.py` builds an original Somei-Yoshino cherry from code. We used these photos only to look at
while tuning parameters. None of their pixels are in the textures or the model; the bark and blossom
textures are drawn procedurally by the script.

| What we took from it | Photo | License |
| --- | --- | --- |
| Tree form: an umbrella crown wider than tall, low scaffold limbs leaning over the water, a red bridge behind | [Cherry trees at the riverbank of Yanagida-gawa](https://commons.wikimedia.org/wiki/File:柳田川の桜_Cherry_trees_at_the_riverbank_or_Yanagida-gawa_2014.4.03_-_panoramio.jpg) | CC BY-SA 3.0 |
| Blossom clusters: five notched petals, pale pink deepening to a red center, stamens | [USMC-120409-M-YE622-039](https://commons.wikimedia.org/wiki/File:USMC-120409-M-YE622-039.jpg) | Public domain |
| Bark: gray-brown with horizontal lenticels and lichen patches | [Somei Yoshino blossoms and bark](https://commons.wikimedia.org/wiki/File:SomeiYoshinoBlossomsBark3881.jpg) | Public domain |
| Petal shape and color, as a botanist drew them | [Somei-Yoshino, K. Tsunoi (Library of Congress)](https://commons.wikimedia.org/wiki/File:Somei-yoshino_K._Tsunoi_LCCN2015651400.jpg) | Public domain |

## How we tuned it

Each pass renders review shots (`--views ref side top under`), compares them with the photos by eye,
and changes the parameter dictionary `P` at the top of the script. The `ref` view matches the
riverbank photo's eye height and lens. Five passes on 2026-12-13 went from a narrow upright tree to
the wide umbrella form, then added a short central leader to fill the crown's middle, then softened
the flower centers and warmed the petals, which read lavender under a blue sky.

## Rebuilding the game models

```sh
blender -b --factory-startup --python tools/blender/sakura.py -- --out assets/models/sakura_a --seed 7 --views
blender -b --factory-startup --python tools/blender/sakura.py -- --out assets/models/sakura_b --seed 19 --views
```

Each build takes about 40 seconds on Blender 5.3 and writes `sakura.glb` and `stats.json`.
