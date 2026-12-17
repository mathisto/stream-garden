# rill: characters, animation, kit, and sword duels (research)

Date: 2026-12-17. Scope: research only. No code, downloads, or installs.

Confidence labels: **Verified** means a primary or official page was read or quoted. **Secondary** means a forum, retailer, blog, or search excerpt. **Unknown** means no source was found.

## Summary of recommendations

- Base body: Quaternius Universal Base Characters (CC0, glTF) is the lowest-risk starting mesh. Kenney Modular Characters (CC0) is the second option. Both are hand-made, so they fit "no hand modeling" only as a base that Blender scripts re-skin, pose, and dress.
- Generated body: MakeHuman/MPFB2 can make parametric bodies from Blender Python. Exported models are CC0 per MakeHuman's FAQ, but the code is GPL (MPFB2) and AGPL (MakeHuman). Keep this path if the project wants fully code-generated bodies.
- Avoid for shipping: SMPL (non-commercial research terms; commercial license needed) and Mixamo raw files (no redistribution; the game-use grant covers embedded use only).
- Mocap: CMU is the most usable free set, but its license is ambiguous across sources and derived FBX conversions are CC BY-NC. Bandai Namco Research data is CC BY-NC (one source says CC BY-NC-ND), so it is non-commercial only. Neither has a verified sword or iaido subset.
- Bevy 0.20: glTF skinned meshes and AnimationGraph blending existed from 0.14 onward. I could not verify the 0.20 release notes for animation changes. No IK crate was confirmed compatible with 0.20.
- Sword duels: the design references (Ghost of Tsushima standoffs, Sekiro posture, Bushido Blade body damage, Half Sword and Exanima physics) are documented at the design level. Hit detection internals were not found in sources and are marked as engineering practice below.

## 1. Human base meshes and rigs

### MakeHuman and MPFB2
- MakeHuman's FAQ says the exported models are CC0 and may be used in closed-source games. Source: https://static.makehumancommunity.org/oldsite/faq/can_i_sell_models_created_with_makehuman.html (Secondary: FAQ text as surfaced in search; the license file itself should be read directly).
- MakeHuman's license page says the source code is AGPL. Targets, proxies, and the base mesh count as graphical assets under CC0 since the 2020 change. Source: https://static.makehumancommunity.org/about/license.html and https://static.makehumancommunity.org/oldsite/faq/what_changed_regarding_the_license_in_2020.html (Secondary: search excerpts; the license text was not fetched in full).
- A 2017 license-discuss thread debated whether CC0 can attach to exports from a modified build. The CC0 option applies to exports from an official, unmodified build. Source: https://lists.opensource.org/pipermail/license-discuss_lists.opensource.org/2017-October/019976.html (Secondary, dated).
- MPFB2 (the Blender add-on) is GPL-3.0-or-later for code. Its bundled assets are separately licensed, and a third-party mirror points to a LICENSE.ASSETS file. Sources: https://extensions.blender.org/add-ons/mpfb/ and https://github.com/makehumancommunity/mpfb2 (Secondary: listing text; check the repo's LICENSE and LICENSE.ASSETS directly).
- Scripting: MPFB2 is a Blender add-on, so it can be driven from Blender's Python. The exact operator names for creating a human and exporting it were not verified in this session.

### Quaternius
- Universal Base Characters: CC0 (Creative Commons Zero v1.0), free for personal, educational, and commercial use, in OBJ, FBX, and glTF. Source: https://quaternius.com/packs/universalbasecharacters.html and https://quaternius.itch.io/universal-base-characters (Secondary on the page text; Verified that the sites state CC0).
- Modular Character Outfits - Fantasy: CC0, designed for the base characters. Source: https://quaternius.com/packs/modularcharacteroutfitsfantasy.html
- Caveat: some Quaternius content is paid or behind Patreon. Check each pack. Source: same pages.

### Kenney
- Kenney's FAQ says all game assets on the asset pages are CC0 (public domain). Attribution is not required. Source: https://kenney.nl/support (Verified for the FAQ wording as surfaced; open the page to quote directly).
- Relevant packs: Modular Characters (https://kenney.nl/assets/modular-characters), Roguelike Characters (https://kenney.nl/assets/roguelike-characters), Toon Characters 1 (https://www.kenney.nl/assets/toon-characters-1). Each is listed as CC0 by the search result.

### Mixamo (Adobe)
- Secondary: Adobe community posts quote an FAQ saying characters and animations can be used royalty-free in personal, commercial, and non-profit projects including video games. Source: https://community.adobe.com/t5/mixamo-discussions/mixamo-faq-licensing-royalties-ownership-eula-and-tos/td-p/13234775
- Redistribution: raw FBX files may not be redistributed, even inside a sold game. Use is allowed when embedded. Source: https://community.adobe.com/t5/mixamo-discussions/characters-and-animation-for-commercial-use/td-p/14782095 (Secondary).
- Mods and shared files: a gray area. No official answer found. Source: https://community.adobe.com/questions-696/mixamo-animations-licence-game-mods-589976 (Secondary).
- A post from November 2026 says AI and ML training on Mixamo content is restricted. Source: https://community.adobe.com/questions-696/commercial-use-of-mixamo-characters-in-ai-generated-videos-grok-imagine-1656292 (Secondary).
- Unknown: current official Mixamo terms. The search did not reach Adobe's terms page. Read https://www.adobe.com/legal/terms.html and the Mixamo FAQ directly before shipping.

### Rigify
- Rigify is GPL and ships with Blender. Source: https://docs.blender.org/manual/en/latest/addons/rigging/rigify (Verified: the Blender manual lists the license as GPL).
- Whether rigs Rigify generates are GPL-covered: no official source found. Forum opinion says the GPL does not restrict output, and one reply notes the question would be decided by a court. Source: https://blenderartists.org/t/rigify-can-i-sell-products-if-i-use-it-to-generate-my-rigs/654042 (Secondary, informal). Treat as unknown for shipping.

### SMPL family
- SMPL-Body (the subset) is CC BY 4.0, with patent notes. Source: https://smpl.is.tue.mpg.de/license.html (Secondary: search excerpt).
- The full SMPL model requires registration. Commercial use needs a separate license from Max Planck Innovation. Source: https://smpl.is.tue.mpg.de/register.php and https://smpl.is.tue.mpg.de/ (Secondary).
- SMPL-X and related Max Planck models are limited to non-commercial research, education, or artistic projects, and restrict using the model to train commercial methods. Source: https://smpl-x.is.tue.mpg.de/modellicense.html (Secondary).
- Recommendation: do not use SMPL for rill unless the project is non-commercial and the terms are read in full.

### Summary table (base meshes)

| Source | License | Shippable in a game | Scriptable from Blender Python | Confidence |
|---|---|---|---|---|
| MakeHuman exports | CC0 (per FAQ) | Yes, if unmodified official build | Via MPFB2 (GPL) | Secondary |
| Quaternius base characters | CC0 | Yes | Import glTF/FBX | Secondary |
| Kenney characters | CC0 | Yes | Import | Secondary |
| Mixamo | Adobe terms | Embedded use only | Import, no redistribution | Secondary |
| Rigify | GPL (tool) | Rig output: unknown | Yes, bundled | Verified tool license |
| SMPL | Non-commercial research | No, without license | Yes | Secondary |

## 2. Animation sources

### CMU Graphics Lab Motion Capture Database
- Sources disagree. One listing says free for research only. Another (Papers With Code) says free for all uses and asks users not to crawl. Sources: https://mocap.cs.cmu.edu/resources.php and https://paperswithcode.com/dataset/cmu-motion-capture (Secondary; the official FAQ was not read).
- The 4TU FBX conversion of the CMU data is listed as CC BY-NC 4.0, which restricts commercial use of that derivative. Source: https://data.4tu.nl/datasets/0448aab2-3332-449f-a8e2-d208cb58c7df (Secondary).
- Recommendation: check the CMU site's terms directly. Assume the derivative FBX is non-commercial.
- No sword or iaido subset was confirmed.

### Bandai Namco Research Motion Dataset
- The GitHub README lists CC BY-NC 4.0 for both datasets. The Blender script is MIT. Source: https://github.com/BandaiNamcoResearchInc/Bandai-Namco-Research-Motiondataset/blob/master/README.md (Verified as the repo README; read it to confirm).
- A 2022 article says CC BY-NC-ND 4.0 and describes the data as for AI research and development. Source: https://automaton-media.com/en/news/20220430-12213/ (Secondary). The two sources conflict on ND. Non-commercial applies either way.
- Content: more than 2,900 BVH clips. Source: https://digitalproduction.com/2022/05/20/ueber-2-900-mal-motion-capturing.md (Secondary).
- Unknown: whether any clip is a sword or seated pose. Check the clip index in the repo.

### Procedural animation
- Walk cycles, seiza sitting, and bowing are feasible as code-driven bone poses or procedural curves. No source was consulted for a specific method. Engineering practice, not sourced.

### Bevy 0.20 support
- Bevy 0.20 release notes list: Solari and DLSS, BSN syntax, WESL shaders, mesh shaders, and others. The page has no section on animation, AnimationGraph, skinned meshes, or IK. Source: https://bevy.org/news/bevy-0-20/ (Verified by fetch: section list; no animation entries). The page does mention glTF once, in the Ready Event section.
- Background from earlier releases: Bevy 0.14 introduced the low-level animation graph with blending. Source: https://bevy.org/news/bevy-0-14/ (Secondary: search excerpt). Bevy 0.16 added GPU-driven rendering for skinned meshes. Source: https://bevy.org/news/bevy-0-16/ (Secondary). Bevy 0.19 made culling account for skinned animation. Source: https://bevy.org/news/bevy-0-19/ (Secondary).
- AnimationGraph API: `AnimationGraph::new()` and `add_blend`. Each AnimationPlayer must be paired with a Handle<AnimationGraph>, and AnimationTransitions manages crossfades. Sources: https://docs.rs/bevy/0.14.2/bevy/prelude/struct.AnimationGraph.html and https://bevy.org/examples/animation/animation-graph/ (Verified: official example).
- Unknown: whether the 0.20.x API still matches. The 0.19-to-0.20 migration guide was a stub in the search. Check https://bevy.org/learn/migration-guides/0-19-to-0-20/ before writing code.
- IK: no crate was confirmed compatible with Bevy 0.20. Candidates: bevy_fabrik (last release 0.1.1, Nov 2024, https://docs.rs/bevy_fabrik), bevy_mod_inverse_kinematics (latest 0.8.0, Feb 2025, https://docs.rs/bevy_mod_inverse_kinematics), bevy_ik (marked WIP, https://github.com/gschup/bevy_ik). Each needs a check of its Bevy dependency. Expect to write a small two-bone solver for seated arms or the sword hand, which is standard practice but not sourced here.

## 3. Kimono and kit

### Garments
- Juban: the under-robe worn beneath the kimono to protect silk from sweat and oils. Its collar shows at the neck. Source: https://www.tokyoweekender.com/art_and_culture/fashion/complete-guide-to-japanese-kimono/ (Secondary, search excerpt).
- Kosode and obi: the kosode was held closed with a small belt, the obi, and the obi widened when sleeves grew in the Edo period. Source: https://en.wikipedia.org/wiki/Obi_(sash) (Secondary: excerpt) and https://www.Wikipedia.com/wiki/Kimono (Secondary).
- Hakama: a pleated divided skirt worn over the kimono. Men wear it at the waist. Source: https://en.wikipedia.com/wiki/Hakama (Secondary). A costume blog says standard samurai hakama have seven pleats (five front, two back). Treat as costume convention, not history. Source: https://the-garment-atlas.vercel.app/blog/anime-cosplay-kimono-hakama-styling-guide (Secondary, low trust).
- Yukata versus kimono (white or plain): not resolved in these sources. A yukata is a casual cotton robe. Source: https://japan-dev.com/blog/kimono-vs-yukata-vs-hakama?lang=jp (Secondary).
- Unknown: exact obi width and tie for samurai hakama dress. The search found only commercial and costume blogs. Use a museum or textile source.

### Katana
- Blade length (nagasa): Wikipedia's Katana infobox gives 60 to 80 cm (about 24 to 31 in), with 60 cm as the classic threshold for a katana. Source: https://www.wikipedia.org/wiki/Katana (Secondary: mirrored on Wikiwand and search excerpts). Retailers give 60 to 73 cm for traditional blades. Source: https://katana-sword.com/pages/nagasa-katana-length (Secondary). A 70 cm blade is within range.
- Mass: Wikipedia lists 1.1 to 1.5 kg. Retailers give 1.1 to 1.3 kg, and one gives 0.95 to 1.25 kg for a 100 cm blade. Source: same Wikipedia link and https://www.sword-buyers-guide.com/nagasa.html (Secondary). Use 1.0 to 1.3 kg for a 70 cm katana.
- Worn edge up, thrust through the obi. Tachi were worn edge down, suspended. Source: https://www.truekatana.com/blog/268/how-to-wear-a-katana-the-complete-guide-to-traditional-sword-carry (Secondary) and https://romanceofmen.com/blogs/katana-info/why-is-katana-wear-and-display-with-edge-upward (Secondary).
- Daisho: the katana and wakizashi are both worn on the left side, the wakizashi in front and the katana further back. Source: https://toyamaryu.org/WearingKatana.htm (Secondary, a dojo page; the search also returned it for the daisho placement claim).
- Seated carry, right side, edge in: no source for a seated samurai in seiza. One search excerpt describes laying the sword on the right side, edge toward the body, when visiting a home. That is a guest etiquette source, not a wearing rule. Treat as unverified for a samurai in pavilion. Ask a martial arts or museum source.
- Saya, tsuka, and tsuba dimensions: not verified in this session. The Japanese sword page on Wikipedia is a starting point. Source: https://wikipedia.com/wiki/Nihonto (Secondary).

### Seated posture
- Seiza is the formal kneel. Samurai used seiza for worship or before a lord, and agura (cross-legged) or one knee up in daily use. Source: https://www.wikipedia.org/wiki/Seiza (Secondary: mirror excerpt) and https://japanese-wiki-corpus.github.io/culture/Seiza.html (Secondary). Agura is considered casual, and a kimono-wearing woman is advised against it. Source: https://en.wikipedia.org/wiki/Agura (Secondary, search excerpt).
- Etiquette guide: nippon.com's basic guide covers seiza and kiza (raised heels). Source: https://nippon.com/en/guide-to-japan/gu020002 (Secondary).
- Unknown: where the katana sits when seated in the pavilion. Sources were not found.

### Footwear
- Zori: flat slip-on sandals, the formal choice with a kimono, almost always worn with tabi. Source: https://en.wikipedia.com/wiki/Zori (Secondary, search excerpt).
- Geta: wooden clogs with a raised base and a fabric thong. Paired with yukata. Source: https://www.theculturetrip.com/asia/japan/articles/8-types-of-traditional-japanese-footwear (Secondary).
- Waraji: tie-on straw sandals, the older common-people footwear. Source: https://www.Wikipedia.org/wiki/Waraji (Secondary). Sources disagree on wearing waraji with tabi.
- Tabi: split-toe socks, not footwear. Jika-tabi are sturdier with rubber soles. Source: https://en.wikipedia.com/wiki/Tabi (Secondary).

## 4. Sword duel design

### Ghost of Tsushima standoff
- Standoffs are duels started by pressing up on the D-pad and inspired by samurai films. Source: https://primagames.com/tips/how-master-standoffs-ghost-tsushima (Secondary).
- The design intent: duels split into phases separated by sword clashes so each phase has reasonable HP and the fight stays a set length. Source: https://blog.playstation.com/?p=344024 (Secondary, search excerpt; it covers the lethality contract).
- The heavy-attack build-up meter works like Sekiro's posture, and breaking it triggers a large impact animation. Source: https://knowll.com/g/765/ghost-of-tsushima-combat-guide (Secondary).

### Sekiro posture
- Posture is a stagger meter. Sekiro's posture rules were not read from a primary source here. The Ghost meter comparison above is the sourced link.

### Bushido Blade
- Single hits to the head or torso are usually fatal. Hits to the arm or leg disable the limb. Source: https://tvtropes.org/pmwiki/pmwiki.php/Videogame/BushidoBlade (Secondary; low trust) and https://www.gamespot.com/ps/action/bushidoblade/review.html (Secondary, review).
- It uses a "Body Damage System" with no health bars. Source: https://en.Wikipedia.com/wiki/Bushido_Blade_(video_game) (Secondary).
- Developer: LightWeight, published by Square for PlayStation. The "Lunar Software" credit in the search was not confirmed. Source: same Wikipedia link (Secondary). Treat the credit as unverified.

### Half Sword and Exanima
- Half Sword: physics-based combat with armor, including stabbing through helmet eye slits. Source: https://store.epicgames.com/news/how-half-sword-makes-bloody-brutal-medieval-combat-feel-real (Secondary, developer feature). Active ragdoll is not documented in this source.
- Exanima: developer Bare Mettle Entertainment (the Lukas Ruck attribution was not confirmed). Source: https://www.giantbomb.com/wiki/Games/Exanima (Secondary). Steam describes an advanced damage model with locational protection. Source: https://store.steampowered.com/app/362490 (Secondary). A patch note lists physics for weapon parts and damage by part. Source: https://www.gogdb.org/product/1470768488/releasenotes (Secondary).
- Euphoria middleware: not found in these sources. Unknown whether Half Sword or Exanima uses it.

### Hit detection and wounds (engineering practice, not sourced)
- Blade capsule sweeps against body capsules, with per-region hit boxes mapped to wound locations, is a common approach. The search did not return a source for this. Verify in a design doc or a talk before relying on it.
- Active ragdoll without a physics engine: a small project would need a custom rigid-body solver or a bone-level spring model. No verified source was found for this scale.

## Unknowns and risks

1. Current official Mixamo and CMU terms were not read directly. Adobe's terms page and the CMU FAQ need a manual check.
2. The Bandai Namco ND conflict and the CMU research-only versus all-uses conflict are unresolved in the sources.
3. Rigify output licensing is unknown for shipping.
4. No sword or iaido mocap with a permissive license was found. Expect to author or procedurally animate the sword forms.
5. Bevy 0.20 animation and IK status is unverified. Read the 0.20 migration guide and the bevy_animation docs.
6. Seated katana placement in the pavilion has no sourced answer.
7. Blender 5.3 and Bevy 0.20.1 version numbers in the brief were not checked against release pages beyond the Bevy 0.20 announcement.
8. Blood and wound placement rules are not sourced.

## Next steps (proposed, not done)

- Read the license files directly in the official repos (MakeHuman, MPFB2, Quaternius, Kenney, CMU, Bandai Namco).
- Fetch the Bevy 0.20 migration guide and the bevy_animation source.
- Ask a martial arts or museum source for seated katana placement and obi tying.
