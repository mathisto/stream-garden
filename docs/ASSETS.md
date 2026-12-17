# Third-party assets

The third-party assets behind the walker's body, where they came from and under what license. The fetched copies live
in `downloads/` (gitignored), each in its own folder with a `LICENSE.txt` beside it; what the game loads is generated
from them by a script in `tools/` and committed under `assets/`. The rocks, textures and recordings that
`tools/fetch_assets.py` fetches into `assets/vendor/` keep their provenance in `assets/PROVENANCE.csv`.

| Asset | Source | License | Fetched | Local copy | Used for |
| --- | --- | --- | --- | --- | --- |
| MPFB 2.0.18, the MakeHuman add-on for Blender | <https://extensions.blender.org/add-ons/mpfb/> (code at <https://github.com/makehumancommunity/mpfb2>) | Code GPL-3.0-or-later; the meshes it exports are CC0 | 2026-12-17 | `downloads/mpfb2/` (sha256 `c075b3e9…2dad`, matching the platform's) | Building the body in Blender (`tools/blender/body.py`); installed into a scratch Blender user folder only |
| MakeHuman system assets (base mesh targets, skins, eyes, eyebrows, hair, rigs) | <https://static.makehumancommunity.org/assets/assetpacks/makehuman_system_assets.html>, file from `files2.makehumancommunity.org` | CC0 1.0 | 2026-12-17 | `downloads/makehuman-system-assets/` | The body's mesh, skin texture, eyes, eyebrows, hair and skeleton |
| `assets/models/body/body.glb` | Made here from the two rows above by `tools/blender/body.py` | CC0 1.0 (a MakeHuman export) | 2026-12-17 | `assets/models/body/` | The walker's body (`src/body.rs`) |
| Quaternius Universal Base Characters, Standard (free) | <https://quaternius.itch.io/universal-base-characters> | CC0 1.0 | 2026-12-17 | `downloads/quaternius-ubc/` | Not used: compared against MakeHuman and set aside (see below) |

## Why MakeHuman over Quaternius

We rendered both at the same pose and light (`.scratch/cloth/phase1/candidates.png`). The MakeHuman man has an adult's
proportions, a face that reads as a person, and skin with a photographic diffuse map; it is also parametric, so a
second figure with other proportions comes from the same script with other settings. Quaternius's free male is a
stylized hero, with a V-shaped trunk, large hands and feet and a cartoon face, its head is part of the body's mesh
(the first-person view needs it apart), and the free pack lacks the paid version's normal maps. Both use Unreal's
bone names.
