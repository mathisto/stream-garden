# Third-party assets

The third-party assets behind the walker's body and the kimono's cloth, where they came from and under what license. The fetched copies live
in `downloads/` (gitignored), each in its own folder with a `LICENSE.txt` beside it; what the game loads is generated
from them by a script in `tools/` and committed under `assets/`. The rocks, textures and recordings that
`tools/fetch_assets.py` fetches into `assets/vendor/` keep their provenance in `assets/PROVENANCE.csv`.

| Asset | Source | License | Fetched | Local copy | Used for |
| --- | --- | --- | --- | --- | --- |
| MPFB 2.0.18, the MakeHuman add-on for Blender | <https://extensions.blender.org/add-ons/mpfb/> (code at <https://github.com/makehumancommunity/mpfb2>) | Code GPL-3.0-or-later; the meshes it exports are CC0 | 2026-12-17 | `downloads/mpfb2/` (sha256 `c075b3e9…2dad`, matching the platform's) | Building the body in Blender (`tools/blender/body.py`); installed into a scratch Blender user folder only |
| MakeHuman system assets (base mesh targets, skins, eyes, eyebrows, hair, rigs) | <https://static.makehumancommunity.org/assets/assetpacks/makehuman_system_assets.html>, file from `files2.makehumancommunity.org` | CC0 1.0 | 2026-12-17 | `downloads/makehuman-system-assets/` | The body's mesh, skin texture, eyes, eyebrows, hair and skeleton |
| `assets/models/body/body.glb` | Made here from the two rows above by `tools/blender/body.py` | CC0 1.0 (a MakeHuman export) | 2026-12-17 | `assets/models/body/` | The walker's body (`src/body.rs`) |
| `assets/models/body/guest.glb` | Made here from the same two rows by `tools/blender/body.py --guest`: an older, heavier, more muscular build of 1.70 m with MakeHuman's middle-aged Asian male skin, the `short04` hair and ten face targets (square head, broad chin and cheekbones, a wider nose with a hump, lowered brows) | CC0 1.0 (a MakeHuman export) | 2026-12-17 | `assets/models/body/` | The guest in the pavilion (`src/guest.rs`) |
| `assets/models/body/guest_stats.json` | Written by the same run: the guest's triangle counts, stature, eye height, rest joint positions and collision spheres | CC0 1.0 | 2026-12-17 | `assets/models/body/` | A record of the build, read by no code |
| Quaternius Universal Base Characters, Standard (free) | <https://quaternius.itch.io/universal-base-characters> | CC0 1.0 | 2026-12-17 | None: `downloads/quaternius-ubc/` was deleted after the comparison | Not used: compared against MakeHuman and set aside (see below) |
| Poly Haven "Rough Linen", 2K JPG (color, OpenGL normal, roughness, displacement; a 27 cm tile) | <https://polyhaven.com/a/rough_linen> | CC0 1.0 | 2026-12-17 | `downloads/polyhaven-rough_linen/` | Candidate for the kimono's weave |
| Poly Haven "Stretch Poplin", 2K JPG (the same four maps; a 29 cm tile) | <https://polyhaven.com/a/stretch_poplin> | CC0 1.0 | 2026-12-17 | `downloads/polyhaven-stretch_poplin/` | Candidate for the kimono's weave |
| ambientCG Fabric 082 A, 2K JPG zip | <https://ambientcg.com/view?id=Fabric082A> | CC0 1.0 | 2026-12-17 | `downloads/ambientcg-Fabric082A/` | Candidate for the kimono's weave |
| ambientCG Fabric 036, 2K JPG zip | <https://ambientcg.com/view?id=Fabric036> | CC0 1.0 | 2026-12-17 | `downloads/ambientcg-Fabric036/` | Candidate for the kimono's weave |
| ambientCG Fabric 019, 2K JPG zip | <https://ambientcg.com/view?id=Fabric019> | CC0 1.0 | 2026-12-17 | `downloads/ambientcg-Fabric019/` | Set aside: a knit, not a woven cloth |
| `assets/textures/cloth/weave_linen.png` | Made here from Poly Haven "Rough Linen" (color, OpenGL normal, roughness) by `tools/weave_maps.py`: the 2K maps averaged 2 x 2 to 1024 px, packed as normal x and y, brightness over a 3 cm local mean, and roughness less its mean, in one linear RGBA PNG | CC0 1.0 | 2026-12-17 | `assets/textures/cloth/` | The kimono's weave, the default (`src/cloth_weave.rs`), a 27 cm repeat |
| `assets/textures/cloth/weave_fabric036.png` | Made here from ambientCG Fabric 036 (color, OpenGL normal, roughness) by `tools/weave_maps.py`, the same way | CC0 1.0 | 2026-12-17 | `assets/textures/cloth/` | `--weave fabric036`, a 10 cm repeat (estimated from its thread count) |

Texturelabs' "Fabric 122" (<https://texturelabs.org/textures/fabric_122/>) was also considered. Its terms
(<https://texturelabs.org/terms/>) allow use in a game sold as a game, but forbid redistributing the texture, shipping it
where a player could extract it, and using it to assist AI image generation, so it would need packed assets. We prefer
the CC0 sets above. The owner fetched the large JPG (4240x2828) on 2026-12-17 for comparison; it is in
`downloads/texturelabs-fabric_122/` with its terms in `LICENSE.txt`, and nothing made from it is committed. `tools/weave_maps.py` makes a weave map from it with
plain image filters only (offset and cross-fade for the tiling, a high-passed luminance height, a Sobel normal), as
the terms rule out AI processing, and writes it to the gitignored `assets/vendor/cloth/weave_fabric122.png`; without
that file `--weave fabric122` falls back to plain cloth.

## Why MakeHuman over Quaternius

We rendered both at the same pose and light (`.scratch/cloth/phase1/candidates.png`). The MakeHuman man has an adult's
proportions, a face that reads as a person, and skin with a photographic diffuse map; it is also parametric, so a
second figure with other proportions comes from the same script with other settings. Quaternius's free male is a
stylized hero, with a V-shaped trunk, large hands and feet and a cartoon face, its head is part of the body's mesh
(the first-person view needs it apart), and the free pack lacks the paid version's normal maps. Both use Unreal's
bone names.
