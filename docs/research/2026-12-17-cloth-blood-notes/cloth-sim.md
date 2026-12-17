# Cloth simulation and first-person body for rill

Research date: 2026-12-17. Scope: a kimono (long sleeves, ankle-length robe, obi) simulated as cloth on the player's own first-person body, plus an NPC in a kimono with a katana. Target: rill, Rust with Bevy 0.20.1, custom WGSL/WESL compute shaders, no physics engine.

Confidence labels: **Verified** means we read the source text in this session. **Snippet** means the claim came from a search-result summary and the full text was not read. **Unverified** means we found no usable source and the item is a proposal or a guess.

## 1. Real-time cloth methods

### Adopted practice

- **Position-based dynamics (PBD).** Müller, Heidelberger, Hennix and Ratcliff, Journal of Visual Communication and Image Representation, 2007 (DOI 10.1016/j.jvcir.2007.01.005). Metadata: https://diglib.eg.org/items/deb0a7a1-2ddf-496f-889a-fe0df1feeb73 and https://www.bohrium.com/paper-details/position-based-dynamics/812012792876892161-2631. Snippet: the method works directly on positions, with no velocity layer, which gives controllability. Full text not read.
- **XPBD.** Macklin, Müller and Chentanez, MIG 2016, DOI 10.1145/2994258.2994272. The paper is https://matthias-research.github.io/pages/publications/XPBD.pdf. Snippet: XPBD makes constraint stiffness independent of iteration count and timestep, by treating compliance explicitly. The PDF text could not be extracted in this session, so the update equations are not verified here.
- **Small steps.** Macklin, Müller, Chentanez and Jeschke (author list per the search summary; the full list was not verified), SCA 2019, DOI 10.1145/3309486.3340247. Record: https://diglib.eg.org/handle/10.1145/3309486-3340247 . Snippet: n substeps with one XPBD iteration each beats one large step with n iterations, and it is reported as more stable than explicit integration. This is the basis for running cloth at a fixed substep count, which is how most game cloth is tuned. Benchmark tables not read.
- **Long-range attachments.** Kim, Chentanez and Müller-Fischer, SCA 2012, pp. 305-310, "Long Range Attachments: A Method to Simulate Inextensible Clothing in Computer Games." Record: https://diglib.eg.org/handle/10.2312/SCA.SCA12.305-310?show=full and https://dblp.org/rec/conf/sca/KimCM12 . Snippet: game clothing is usually attached to a few kinematic parts of the character, so the method adds unilateral distance constraints from free particles to distant attachment points (for example, a cape held at the shoulder). This matches the sleeve-to-shoulder and robe-to-obi case. The full text was not retrievable (the diglib page returned a 403 to the fetch tool).
- **Hair and fur.** Müller, Kim and Chentanez, VRIPHYS 2012, "Fast Simulation of Inextensible Hair and Fur": https://matthias-research.github.io/pages/publications/FTLHairFur.pdf . Listed only; not read.

### GPU solving: Jacobi versus colored Gauss-Seidel

- Vivace (Fratarcangeli and Pellacini, JGT 2015): greedy graph coloring splits constraints into independent groups, and each group runs a parallel Gauss-Seidel pass. The paper also states Gauss-Seidel converges faster per iteration, while Jacobi is easier to parallelize. Source: https://mfratarcangeli.github.io/pdf/jgt15_published.pdf (search snippet; not read in full). **Snippet.**
- A coloring pitfall: uneven color-class sizes make each kernel launch do unequal work. Snippet from a search summary of a 2025 scheduling paper that proposes an asynchronous Gauss-Seidel variant. The paper was not located by URL. **Snippet, source unknown.**
- For rill: a Jacobi pass with a damping or over-relaxation factor is the simplest compute-shader fit and needs no coloring. Colored Gauss-Seidel is worth it only if Jacobi needs too many iterations to look stiff. **Unverified recommendation.**

### Cost numbers

- A surgical PBD CUDA solver: 15 ms per frame at 30,000 vertices, 52,000 elements and 150,000 constraints. Cited secondhand from the Vivace work, so the figure is unconfirmed. Source: https://par.nsf.gov/servlets/purl/10189199 (search snippet). **Snippet, secondhand.**
- No primary source with per-frame costs for a shipped character cloth (roughly 1,000 to 5,000 particles, with self-collision) was found. Measure on the target GPU before committing. **Gap.**

### Self-collision and body collision

- Self-collision is expensive and usually limited to a radius of about 1 to 2 cm in character scale. One Unreal forum user reported that self-collision on two-layer meshes costs simulation time. **Snippet, forum.** https://forums.unrealengine.com/t/capsule-borders-dont-collide-with-cloth/464065
- Unreal Chaos Cloth: the official Python API docs say the cloth component is a skinned mesh component, the meshes must match, and the blend weight mixes the skinned pose and the simulated pose. https://docs.unrealengine.com/PythonAPI/class/ChaosClothComponent.html **Verified via snippet of the page text.**
- Unreal community reports say capsule collision has had alignment and scale problems, and that spheres are the most reliable primitive. Several threads are cited in the Unreal forums (for example https://forums.unrealengine.com/t/chaos-cloth-world-capsule-collision-problem/2698269). **Snippet, forum, uneven reliability.**
- Practical rule: use spheres or capsules on the rigged body, and do not feed skinned triangle meshes into the cloth solver at runtime. **Unverified recommendation, consistent with the forum reports.**

### Shipped games

- **Ghost of Tsushima.** The GDC talks we found cover wind (https://gdcvault.com/play/1027350/Blowing-from-the-West-Simulating) and procedural grass, not character cloth. No cloth source found. **Gap.**
- **The Last of Us Part II.** A GDC 2021 character technology session exists (https://gdcvault.com/play/1027376/Character-Technology-of-The-Last), but no cloth content was visible. **Gap.**
- **Assassin's Creed, NVIDIA APEX/NvCloth, Unity.** No primary sources were read in this session. NvCloth documentation: https://docs.nvidia.com/gameworks/content/gameworkslibrary/physx/nvCloth/index.html (described as a low-level real-time cloth solver for games). Latest release per Conan: 1.1.6, dated 2024-03-21, Nvidia Source Code License (not a permissive license): https://conan.io/center/recipes/nvcloth . Whether the GitHub repository is archived was not confirmed. **Partial.**

## 2. Rust and Bevy options (as of 2026-12-17)

| Item | Bevy 0.20 support | Evidence |
|---|---|---|
| Bevy 0.20 | Released. Posted 2026-10-08 | https://bevy.org/news/bevy-0-20/ (**Verified**). The 0.19 to 0.20 migration guide: https://bevy.org/learn/migration-guides/0-19-to-0-20/ (not read) |
| avian3d | Yes: 0.20 maps to avian 0.8, 0.19 maps to 0.7 | https://github.com/avianphysics/avian README table (**Verified**). Avian is the only rigid-body and collision option we found that targets 0.20. |
| bevy_silk | No. Latest is 0.10.0, targeting Bevy 0.17 | https://docs.rs/bevy_silk/latest/bevy_silk/ (**Verified**). CPU Verlet cloth; collision is "experimental, not suited for production." Not a fit for a GPU cloth. |
| bevy_mod_inverse_kinematics | No. Latest is 0.9.0, mapping to Bevy 0.16.x | https://docs.rs/crate/bevy_mod_inverse_kinematics/latest (**Snippet**). The README says the author intends to track Bevy releases. |
| bevy_fabrik | Not checked | https://docs.rs/bevy_fabrik (FABRIK IK; version support **Unverified**) |
| bevy_rapier | Not checked. Avoid unless confirmed | **Unverified** |
| XPBD cloth crate for Bevy | None found that targets 0.20 | **Gap** |

- **Bevy animation.** The 0.20.1 docs cover AnimationClip, AnimationPlayer, AnimationGraph (clip, blend and add node types), AnimationTargetId and AnimatedBy, and a gltf_curves module for loading glTF curves. Source: https://docs.rs/bevy/latest/bevy/animation/index.html and https://docs.rs/bevy/latest/bevy/animation/graph/index.html (**Verified**). The page did not describe skinned-mesh internals or morph weights, so those need a read of the source or the examples before relying on them. **Partial.**
- **Recommendation.** Build the cloth as a compute pass in rill's existing WESL pipeline, as the shallow-water solver is. Feed it a small set of sphere or capsule colliders from the skeleton, updated each frame. Avoid depending on any Bevy cloth crate. **Unverified recommendation.**

## 3. Kimono-specific cloth problems

- **Hem tangling and length.** A traditional kimono is worn long and the excess is folded at the waist, with the hem tied by a koshi-himo (waist tie). Source: https://kimono-bunka.ynu.ac.jp/kitsuke_en_f/03.html (yukata guide, an academic kitsuke site; the source gives a target hem height of about 2 cm off the ground at the back, with the sides covering the ankles). **Snippet.** This points to a sim trick: pin the hem height to the obi tie rather than to the floor, which removes most of the ankle tangle.
- **Furisode sleeves.** Furisode sleeves run from about 85 cm (kofurisode) to 114 cm (ōfurisode), and the ōfurisode hem is padded with weight so it hangs without a sleeve tuck. Source: https://www.wikipedia.com/wiki/Furisode (**Snippet**). Long sleeves are the main case for long-range attachments: pin each sleeve at the shoulder and let the cuff hang on distance constraints.
- **Obi as a rigid band.** No source found. Recommendation: model the obi as a kinematic band with high stiffness (near-zero compliance), skinned to the torso, and attach the robe to it with long-range attachments. **Unverified recommendation.**
- **Seiza (kneeling).** No source found on how sleeves or hems behave when kneeling. The known risk is interpenetration at the knees and shins: the robe is crushed against the legs, and the solver can blow up when a long-range or collision constraint is violated. Mitigations to test: pose-dependent collision on the knee and shin capsules, a temporary weakening of the hem-to-floor constraint, or a per-vertex blend from simulated to skinned near the knees. **Unverified proposals.**
- **Per-vertex skin-to-sim blend.** Unreal's Chaos Cloth exposes this directly (see section 1). Rill can implement the same blend in the shader, with a per-vertex weight stored in the mesh: 0 for skinned, 1 for simulated. **Verified as an engine feature; the rill version is unverified.**

## 4. First-person body rendering

- **Mirror's Edge.** DICE's GDC talk "Creating First Person Movement for Mirror's Edge" (year not verified) (https://gdcvault.com/play/1012171/Creating-First-Person-Movement-for). The abstract stresses a "believable first person full body experience." The DICE slide deck says the first-person arms and hands were a priority, with visible muscles and tendons. Source: https://pt.slideshare.net/DICEStudio/creating-first-person-movement-for-mirrors-edge-3151885 (**Snippet**). Full body geometry, camera and FOV details are members-only on GDC Vault.
- **Half-Life: Alyx.** Valve used floating hands and no arms. A Valve programmer said hands mattered even before a full-body avatar existed. Source: https://uploadvr.com/importance-believable-vr-hands-presence/ and https://www.pcgamer.com/au/alyx-needs-arms (**Snippet**). Fan mods that add arms exist, for example the NoVR animation update (https://wccftech.com/half-life-alyx-novr-mod-gets-fully-modeled-and-animated-arms/). Relevance: rill's body does not need to be a full mesh; hands and forearms alone deliver most of the presence.
- **Shadow-only body and head.** Epic's first-person rendering documentation: https://dev.epicgames.com/documentation/unreal-engine/first-person-rendering . It sets Cast Hidden Shadow to false and Owner No See to true, so the body casts shadows that the owner does not see. **Verified via snippet.** A separate forum thread says that hiding head bones alone leaves a headless body, so the head needs its own mesh (https://forums.unrealengine.com/t/hidden-bones-cast-a-hidden-shadow-request/158520). **Snippet, forum.**
- **Viewmodel clipping.** Rust pulls the first-person viewmodel back when the player crouches and looks down, to keep it from clipping the knees. Source: https://www.pcgamer.com/witness-the-body-horror-that-allows-rust-players-to-look-down-and-see-their-legs (**Snippet**). Relevance: looking at the feet with a robe needs the same pull-back, or the hem clips the near plane.
- **Near-plane and FOV.** No primary source found on separate FOV for the body. Engines commonly render the body with a separate camera or depth range, but no source here confirms the numbers. **Gap.**
- **Motion sickness.** Meta's locomotion guidance ties discomfort to visual and vestibular mismatch: https://developer.oculus.com/resources/locomotion-design-sensory-reinforcement . The guidance is VR-specific and applies only loosely to a flat screen. Stable camera motion, a visible body anchored to the camera, and no body sway at the head are the design points most likely to transfer. **Snippet, VR source, loosely applicable.**

## Gaps (what this research did not establish)

1. No primary source with per-frame costs for shipped character cloth, or for self-collision on a skinned body.
2. Shipped-game cloth practice (Ghost of Tsushima, The Last of Us Part II, Assassin's Creed) is not sourced. The GDC talks found covered wind and grass, not cloth.
3. The Macklin 2016 and 2019 PDFs and the Kim 2012 paper did not yield readable text through the fetch tool, so update equations and benchmark numbers are unverified.
4. No Bevy cloth crate targets 0.20. No IK crate targets 0.20 (bevy_mod_inverse_kinematics stops at 0.16).
5. Kneeling and seiza cloth behavior has no source.
6. The NvCloth GitHub archive status is unconfirmed.

## Next steps

1. Prototype a Jacobi XPBD compute pass on a 1,000 to 2,000 particle sleeve and robe, with sphere colliders on the skeleton, and time it on the target GPU.
2. Test the seiza pose and the walking hem before tuning anything else.
3. Read the Kim 2012 and Macklin 2019 papers directly (ACM and Eurographics full text) for the equations and benchmarks.
4. Keep the first-person body to hands, forearms and the kimono, and test the near-plane pull-back at 0.3 to 0.5 m.
