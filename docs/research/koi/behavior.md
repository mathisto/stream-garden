# Koi behavior and swimming research for a 7-fish pond sim

Scope: 7 koi, 34 cm (BL), 2.2 x 1.1 x 0.4 m pond, Rust/Bevy. Research pass of 2026-12-13 (web search plus a few page fetches).
Evidence labels: VERIFIED = number read from a source this session; SNIPPET = from a search-result summary, not read in full; UNVERIFIED = recalled or inferred, no source read; DESIGN = our recommendation, not a measurement.
Honest gap: several primary PDFs (Wakeling 1999, Domenici and Blake 1997, Bainbridge 1958, Eaton 1991) were blocked (403) or unreadable. Their numbers below are marked accordingly. No peer-reviewed study of koi itself (as opposed to common carp, goldfish, crucian carp) turned up for any item.

## 1. Group behavior

- Koi are the domesticated ornamental form of common carp. Carp are a shoaling species; wild adults show more shoaling in winter daytime and smaller groups in summer and at night (36 adult carp tracked in a 25 ha lake). SNIPPET. https://link.springer.com/article/10.1186/s40462-023-00410-4
- Shoaling is defined by consistently small nearest-neighbor distances; a PLoS ONE study tested juvenile common carp in groups of 8 with nearest-neighbor distance as the metric. We did not get its value. SNIPPET. https://pmc.ncbi.nlm.nih.gov/articles/PMC4898718
- No source found that quantifies koi polarization. Conclusion (DESIGN): treat koi as a loose shoal with weak, intermittent alignment, not a tightly polarized school. Marine schooling species and small tetras are the reference for "tight."
- Reference numbers from the best burst-and-coast fish model (Calovi et al. 2018, rummy-nose tetra, BL about 31 mm, a strongly schooling species). VERIFIED from the full text: typical NN distance about 2.5 BL; short-range repulsion below about 1 BL; alignment saturates around 3 BL and dominates attraction up to about 2.5 BL; attraction peaks near 6 to 7 BL; wall influence negligible beyond about 2 BL, comfort distance to wall about 1 BL; heading noise about 0.35 rad (20 deg), reduced to about one third near the wall; mean speed about 140 mm/s (about 4.5 BL/s); time between kicks about 0.5 s; kick length about 70 mm (about 2.3 BL); speed decay time after a kick about 0.8 s; fish spend most time close to the wall. https://journals.plos.org/ploscompbiol/article?id=10.1371/journal.pcbi.1005933 (preprint https://arxiv.org/pdf/1703.03801)
  - Use these as an upper bound on cohesion for koi. Koi should be looser (NN 3 to 6 BL) and slower in BL/s. DESIGN.
- Hobbyist observations (anecdotal, retail/keeper sites): koi learn routines and recognize the person who feeds them; at feeding time they crowd densely near the food source with mouths at the surface; boldness varies between individuals and a timid fish may approach only when accompanied by another (social facilitation). https://pondinformer.com/koi-behavior-guide/ , https://koistory.com/blog/the-many-kinds-of-koi-fish-behavior , https://www.kodamakoifarm.com/understanding-koi-behavior/
- Wall following, resting in shade/deep water, swimming in pairs or trains: widely stated by keepers but we found no quantified source. Wall-following in a bounded tank is, however, strongly supported for small schooling fish by the Calovi result above (fish spend most time near the wall). Treat the rest as DESIGN (UNVERIFIED).

## 2. Swimming kinematics

- Mode: carp/goldfish are subcarangiform (body wave with amplitude growing toward the tail). The standard envelope, from Videler and Hess 1984 saithe data as cited by modeling papers: A(x/L) = 0.02 - 0.0825 (x/L) + 0.1625 (x/L)^2, giving about 0.02 L at the head and about 0.10 L at the tail end, i.e. peak-to-peak tail-beat amplitude about 0.2 L. Wavelength is about 1.0 to 1.05 L. SNIPPET. https://arxiv.org/pdf/1604.01065 and https://pmc.ncbi.nlm.nih.gov/articles/PMC3851150 ; a 44-species comparison finds most species share a second-order polynomial amplitude pattern, so the polynomial is a fair default: https://sites.harvard.edu/glauder/files/2022/02/DiSanto.Goerig.etal_.megakinematics.ALL_.2021.pdf
- Bainbridge 1958 (dace, trout, goldfish up to 30 cm): V = L(3f - 4)/4, with V in cm/s, L in cm, f in Hz; above about 5 Hz speed is directly proportional to frequency. SNIPPET (formula quoted in abstract). https://www.umesc.usgs.gov/data_library/fisheries/fish_passage/bainbridge.html
  - Worked example for L = 34 cm: f = 2 Hz gives 17 cm/s (0.5 BL/s); f = 3 Hz gives 42.5 cm/s (1.25 BL/s); f = 4 Hz gives 68 cm/s (2 BL/s). This is arithmetic on the formula, and the formula was fitted mostly to smaller fish, so treat the high end with suspicion. Stride length per beat is typically 0.6 to 0.8 L (Nature 1975 letter, SNIPPET: https://www.nature.com/articles/255725a0.pdf). Note the formula implies about 0.75 L per beat at high f, consistent.
- Speeds: juvenile common carp 13 to 21 cm: Ucrit 4.23 BL/s, burst 5.42 BL/s, both falling with size (SNIPPET: https://doaj.org/article/9122955321a147dd80ebaed6c327afa7). Adult crucian carp: Ucrit 4.4 BL/s (SNIPPET, same search). Large adult carps are lower, under 3 BL/s (SNIPPET, https://peerj.com/articles/5869). Cruising in a pond is far below Ucrit; DESIGN range 0.3 to 1.0 BL/s (10 to 35 cm/s) for a 34 cm koi, UNVERIFIED as an observation.
- Tail-beat amplitude: modulated mostly at low speed, frequency at high speed in trout (Bainbridge/Webb); Hunter and Zweifel found frequency-only modulation. Unsettled. SNIPPET. https://www.umesc.usgs.gov/data_library/fisheries/fish_passage/bainbridge.html
- Turning radius: minimum about 0.1 L (bass) to 0.18 L (trout) in Webb's data; a rigid body needs about 0.5 L; flexible bodies lower. No carp value found. SNIPPET. https://www.umesc.usgs.gov/data_library/fisheries/fish_passage/webb.html , https://cob.silverchair.com/jeb/article/203/22/3391/8566/Does-a-rigid-body-limit-maneuverability . Carp are fairly stiff-bodied, deep fish, so DESIGN uses 0.4 to 0.6 BL at cruise and tighter only in an escape.
- Burst-and-coast: well documented in small cyprinid-like fish (kick about 0.5 s apart, about 2.3 BL per kick, speed decays with tau about 0.8 s; see Calovi above). For large slow koi, UNVERIFIED but plausible: longer, gentler glides. Pectoral fins for hovering/slow maneuvering and head yaw opposite to the tail wave (head amplitude about 0.02 L from the envelope above): general fish mechanics, no koi-specific source read.

## 3. Startle and escape

- Mauthner-cell C-start in goldfish. Onset latency 12 to 14 ms to a fast acoustic/lateral-line stimulus (control 12.0 to 14.1 ms; visual-only escapes slower, 15.7 to 16.6 ms); escape distance at 150 ms about 83 mm in 10 to 15 cm goldfish (roughly 0.7 BL in 150 ms for a fish of about 12 cm; our conversion). VERIFIED. https://pmc.ncbi.nlm.nih.gov/articles/PMC3182086
- Looming (visual) stimuli give slower, more variable latencies, 142 to 716 ms in one study. SNIPPET. https://pmc.ncbi.nlm.nih.gov/articles/PMC6741261 (search result; not confirmed which paper).
- Stage 1 angle: the classic Mauthner picture is about 40 deg for escape trajectories of 30 to 50 deg; larger trajectories need more bend. Escape trajectory is predictable about 26 ms after movement onset. SNIPPET. Eaton and Emberley 1991, https://cob.silverchair.com/jeb/article-pdf/161/1/469/3284709/jexbio_jexbio_161_1_469.pdf (as listed by search; unread)
- Acceleration: 30 m/s^2 or more is typical for fast starts (Domenici and Blake 1997, as cited). SNIPPET. https://iris.cnr.it/retrieve/41795570-7d89-4caf-943a-9639d3667fd0/jeb245686.pdf . Carp fast-start performance rises with size (Wakeling, Kemp, Johnston 1999), values unread: https://discovery.ucl.ac.uk/id/eprint/1470453/
- Direction: away from the stimulus in the majority of Mauthner-mediated escapes (standard result, UNVERIFIED here); trajectory scatters widely.
- Habituation: goldfish repeated acoustic stimulation lowers escape probability (SNIPPET, https://pmc.ncbi.nlm.nih.gov/articles/PMC4680997 and https://www.med.upenn.edu/granato/assets/user-content/documents/marsdenandgranato2015.pdf). Larval zebrafish: rapid habituation under 15 min for low-frequency stimuli, short-term (up to 1 h) after a few blocks, up to days after prolonged exposure (SNIPPET, https://pmc.ncbi.nlm.nih.gov/articles/PMC7804396). No koi/carp number for how many plops until they stop fleeing; keepers say koi in a busy pond ignore routine noise, UNVERIFIED.
- Food association: common carp are readily conditioned to a sound paired with food and retain it for months; partial reinforcement resists extinction; 400 Hz worked best in captive trials. SNIPPET. https://conservancy.umn.edu/items/f1a4727e-0bcc-47ac-8a48-a6cc51e5c623 , https://www.nature.com/articles/s41598-023-33423-5.pdf . No source on splash-as-food-cue specifically; that koi come to a feeding splash is a keeper observation, UNVERIFIED.
- Flee distance, time to recover, diving deeper, contagion: no quantitative source found. DESIGN values below. Fish startle contagion (neighbors respond to the sight/lateral-line cue of a fleeing neighbor with latency of tens of ms) is established for schools generally; not read here.

## 4. Surface behavior

- Surface gulping (gasping) in koi is mainly a low-dissolved-oxygen signal, so rhythmic mouthing at the surface in a healthy pond should be rare; feeding-time surfacing is a separate behavior. SNIPPET (keeper sources). https://pondinformer.com/koi-behavior-guide/ , https://koistory.com/blog/the-many-kinds-of-koi-fish-behavior
- Koi anticipate feeding, rise and gather at the surface, and can be trained to take food from a hand. https://www.kodamakoifarm.com/understanding-koi-behavior/ , https://nextdaykoi.com/?p=2764364
- Frequency of "kissing" a floating object, and approach to petals/leaves: no quantitative source. Koi are benthic-oriented omnivores that also take floating food, so a curiosity probe (approach, mouth, leave) is plausible. DESIGN.

## 5. Model recommendation

Rationale: with 7 agents, a Reynolds-style steering model plus a burst-and-coast speed profile, plus a small state machine, is enough. Do not implement the 2D fish-collective models fit to data (Calovi) as-is; they are tuned to 30 mm tetras; borrow their structure (kicks, wall repulsion, pairwise attraction/alignment, noise).

### Parameter table (DESIGN, in BL = 0.34 m unless noted)

| Parameter | Value | Basis |
|---|---|---|
| Separation radius / weight | 0.8 BL / 2.0 | Calovi repulsion about 1 BL |
| Alignment radius / weight | 3 BL / 0.3 | koi looser than tetras |
| Cohesion radius / weight | 6 BL (whole pond) / 0.25 | Calovi attraction peak 6 to 7 BL |
| Target NN distance | 3 to 5 BL | shoal, not school |
| Wall avoidance range / comfort | 1.5 BL / 0.7 BL | Calovi 2 BL, 1 BL |
| Wall response | steer parallel (tangent) plus push in | wall-following |
| Wander | heading noise sigma 15 to 20 deg per kick | Calovi 20 deg |
| Cruise speed | 0.3 to 0.7 BL/s (10 to 24 cm/s) | DESIGN, UNVERIFIED |
| Speed limit (normal) | 1.5 BL/s | below Ucrit 4 BL/s |
| Escape speed | 4 to 6 BL/s for 0.4 to 0.8 s | burst 5.4 BL/s juvenile carp |
| Turn rate (cruise) | up to about 90 deg/s; min radius 0.5 BL | Webb 0.1 to 0.5 L |
| Turn rate (C-start) | 40 to 90 deg in first 40 to 60 ms | Eaton 40 deg stage 1 |
| Kick period | 1.5 to 3 s, glide decay tau 1.5 s | Calovi 0.5 s / 0.8 s, scaled up |
| Tail beat | f = (4V/L + 4)/3 Hz, clamp 0.8 to 5 Hz | Bainbridge |
| Tail amplitude | 0.2 BL peak-to-peak; envelope 0.02 - 0.0825x + 0.1625x^2 (x = position from head, in BL) | Videler and Hess |
| Body wavelength | 1.0 BL | Videler and Hess |
| Depth | 0.15 to 0.3 m cruise; 0.3 to 0.4 flee; 0.02 to 0.05 for surface | pond 0.4 m deep |
| Neighbor limit | 3 nearest (topological) | Calovi: only 1 to 2 neighbors matter |

Note the Bainbridge inversion: f = (4V/L + 4)/3. At V = 0.5 BL/s (17 cm/s): f = 2 Hz. Clamp f to 0.8 to 5 Hz and let amplitude scale with speed at low f.

### Startle state machine (DESIGN)
1. Calm: normal boids plus wander.
2. Alert (optional, 0.2 s): speed drops, group tightens (the freeze or hover before a flee if stimulus was weak).
3. Startle: latency 20 to 60 ms (visual: 150 to 300 ms) after impact within detection range; stage 1: bend head 40 to 70 deg away from the source over about 40 ms; stage 2: burst 4 to 6 BL/s for 0.4 to 0.8 s, heading away from impact plus 20 to 30 deg noise; dive toward 0.3 to 0.4 m.
4. Flee/scatter: 1 to 3 s of reduced cohesion, boosted separation; contagion: neighbors within 3 BL trigger with probability 0.7 and 50 to 150 ms delay, strength proportional to proximity.
5. Recovery: 5 to 20 s; speed decays to cruise, cohesion ramps back, fish stay deep and near the far end/walls; then calm.
6. Habituation: each trigger without consequence multiplies that fish's startle probability by 0.7 to 0.8 (floor 0.1); recovers over 5 to 15 min. Shape follows the zebrafish and goldfish habituation literature above; the numbers are ours.
7. Food-like plop (small, soft, optionally flagged): after the first startle, with probability `p_food` rising on repeated "plop then food" pairs, switch to Curious: approach the impact point at 0.5 to 1 BL/s, rise to the surface, mouth, leave. Learning supported by carp acoustic-conditioning work.
8. Surface curiosity: floating object within 2 BL and fish calm: approach to 0.3 BL, rise to 0.02 to 0.05 m, nudge/mouth 1 to 3 s, abandon; cooldown 20 to 60 s per fish. No gulping unless modeling low oxygen.

### Rejected or deferred alternatives
- Full Couzin zones (repulsion/orientation/attraction spheres, blind volume, turn-rate limit): fits large 3D schools and shows swarm, torus and parallel states (https://www.cs.princeton.edu/courses/archive/fall24/cos597C/bib/couzinKJRF.pdf). Our 7 fish in 2.2 x 1.1 m span only a few BL and one cohesion zone covers the whole pond, so the zone distinctions barely show. Worth borrowing: priority rule (separation overrides everything else) and turn-rate cap.
- Calovi data-driven burst-and-coast model: right structure, wrong species and scale (30 mm tetras, 2D, kicks every 0.5 s). Borrow the kick/glide timing and wall interaction. Its 2025 follow-up shows only 1 to 2 neighbors and limited range suffice (https://www.ncbi.nlm.nih.gov/pmc/articles/PMC12067314/ , SNIPPET).
- Physics-based fluid fish (CFD, muscle-driven, e.g. https://arxiv.org/pdf/1812.02410): far too costly for real-time and visibly no better than a kinematic body wave at this scale. Use a kinematic wave driven by speed.
- Katz 2011, Herbert-Read: interaction inference methods; their findings (speed-dependent alignment, few neighbors) are baked into the choices above. Not read in this pass.

### Rust/Bevy boids crates (all low value; hand-roll)
- `bevy_boids` 0.3.0: MIT/Apache-2.0, about 937 downloads, targets bevy ^0.9.1, last updated 2023-03-03. Abandoned relative to current Bevy. https://docs.rs/crate/bevy_boids/latest/features , https://rust-digger.code-maven.com/crates/bevy_boids
- `bevoids` 0.1.0: WIP, targets bevy ^0.13. https://docs.rs/bevoids/latest/bevoids/
- `boids_rs_bevy` 0.1.0: standalone simulation, not a library, GPL-3.0-or-later, 2023-11-09. https://lib.rs/crates/boids_rs_bevy
- `boids` 0.1.0: engine-agnostic library (`rayon`, `cgmath`). https://docs.rs/crate/boids/latest
- Reference code only: https://roblesch.github.io/blog/2024/04/29/bevy-boids.html , https://github.com/johnpeel/flock-rs . Versions and license from search snippets; none re-verified on crates.io.

## What is still unverified (worth a second pass if fidelity matters)
Carp tail-beat frequency vs speed; carp turning radius; carp stage 1 duration and peak speed (Wakeling 1999 table); koi nearest-neighbor distance; startle contagion latency; carp habituation rates; koi surface mouthing frequency.
