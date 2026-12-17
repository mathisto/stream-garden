# Blood for rill: fluid, fabric, water and rendering research

Scope: research only. Facts carry source URLs. Items we could not source are marked **Gap**. Derived numbers are marked **Derived** and show the arithmetic.

## 1. Blood as a fluid

| Quantity | Value for code | Source |
|---|---|---|
| Density | 1.06 x 10^3 kg/m^3 (1.06 g/mL) | https://en.wikipedia.org/wiki/Hemorheology (kinematic viscosity formula section) |
| Whole-blood viscosity, 37 C, normal | 3 to 4 mPa·s (3 to 4 cP), use 3.5 | https://en.wikipedia.org/wiki/Hemorheology (blood viscosity section) |
| Plasma viscosity | about 1.3 mPa·s (range 1.0 to 1.6), from a parameter table | https://arxiv.org/pdf/1608.03730 (reported in search summary; verify against the PDF) |
| High-shear whole-blood viscosity | about 3.5 mPa·s (range 2.9 to 4.1) | same arXiv source |
| Hematocrit effect | +4% viscosity per hematocrit point; 60 to 70% Hct gives about 10x water | https://en.wikipedia.org/wiki/Hemorheology |
| Shear behavior | shear-thinning, caused by red-cell aggregation and deformability; plasma is near-Newtonian | https://en.wikipedia.org/wiki/Hemorheology ; https://arxiv.org/pdf/1608.03730 |

Notes:
- For a stylized game, a Newtonian fluid at about 3.5 mPa·s with density 1060 kg/m^3 is defensible. Shear-thinning matters only for a high-hematocrit ooze, which we do not need.
- Surface tension of blood is about 0.05 to 0.06 N/m (about 2x water). **Gap:** we did not find a primary source in this pass.
- Hemoglobin: about 150 g/L in whole blood, typical value stated by Prahl's hemoglobin page: https://omlc.org/spectra/hemoglobin/summary.html

**Gap:** clotting time (about minutes, not sourced), full drying time, and the time course of the red-to-brown shift. We have the chemistry only.

### Color as blood dries (chemistry)

- Fresh blood is red because oxyhemoglobin (HbO2) is the main species. Drying stains darken: HbO2 autoxidizes to methemoglobin (metHb), and after long exposure metHb aggregates into hemichrome (HC). Sources: NIJ/forensic reviews indexed at https://nij.ojp.gov/index%2ephp/library/publications/blue-spectral-shift-hemoglobin-soret-band-correlates-age-time-deposition-dried and https://pmc.ncbi.nlm.nih.gov/articles/PMC3882123 (search summary; confirm against the paper).
- The Soret band near 412 nm shifts to shorter wavelengths (blue shift) with stain age; the rate depends on humidity and temperature (same NIJ source).
- Practical shader model: lerp albedo from HbO2 red toward metHb brown-red and HC dark brown over time, with a Soret-tied bluing of the highlight. Time constants are **Gap**; tune by eye.

## 2. Blood on fabric (forensic bloodstain pattern analysis)

Primary sources:
- Wang, Gallardo, Michielsen, Fang (2025), Forensic Science International 374, DOI 10.1016/j.forsciint.2025.112543. Plain woven, 3x1 twill, jersey knit cotton. Source: https://nij.ojp.gov/library/publications/dynamics-blood-falling-three-types-cotton-fabrics-and-resulting-bloodstains (abstract only, page gives no numbers).
  - First phase is under 0.1 s: spread, rim formation, breakup, retraction.
  - Then blood enters inter-yarn spaces, then inter-fiber spaces, then wicks along fibers inside the yarn.
  - Final stain size is nearly independent of impact Weber number but strongly dependent on fabric structure: largest on plain woven, smallest on knit.
  - Empirical power-law models for wicking kinematics exist (the paper says the wicking model works; splash threshold and satellite-drop models are weaker).
- Michielsen, Taylor, Parekh, Ji (2015), NIJ report NCJ 248671, 110 pp. Unbalanced plain-woven cotton bed sheet and cotton jersey T-shirt. Source: https://www.ojp.gov/pdffiles1/nij/grants/248671.pdf
  - Wicking after impact determines the final pattern.
  - Wicking gave a much larger stain than the initial drip stain.
  - A passive drop on unbalanced woven can be misclassified as projected.
- Not confirmed: the de Castro/Brutin paper you mentioned. Search did not find it. Search the exact title or DOI before citing it.

Volume and area:
- **Gap:** we have no validated stain-area-per-mL constant for cotton.
- Dried-stain weight method: the 0.4167 mL/mg constant in the 1986 study looks like a typo. Replotted data give about 0.004135 mL/mg (five subjects: 0.0035 to 0.0040 mL/mg). Source: https://www.ojp.gov/index%2ephp/node/1281816
- Knit-fabric calibration: estimate drop volume by comparing the stain with a known artificial-blood stain placed nearby. Verified only on cotton single-jersey knit. Source: https://ojp.gov/library/publications/alternative-method-determining-original-drop-volume-bloodstains-knit-fabrics
- Dried-to-fresh volume ratio (OCT study): 19 to 28%, donor-dependent. Source: https://www.ojp.gov/ncjrs/virtual-library/abstracts/volume-determination-fresh-and-dried-bloodstains-means-optical

**Gap:** dark rim / coffee-ring transport on fabric, silk and polyester comparison, diluted or wet fabric effects, and washing-in-stream dilution. Search returned no usable sources. The fabric-type comparison is the main forensic gap. Treat cotton as the only sourced case.

Game-side modeling implication: model a stain as a wicking front with a rim (visible in the 2025 phase description) and a final area scaled by a fabric factor (woven > twill > knit). Area scale factors are **Derived** from our own tuning, not sourced.

## 3. Blood in water

Hemoglobin absorption (Prahl, from Gratzer and Kollias data): https://omlc.org/spectra/hemoglobin/summary.html
- Molar extinction units: cm^-1/(mol/L). Conversion: absorbance A = e * x * l / 64500, where x is g/L, l is cm, and 64500 g/mol is the hemoglobin molecular weight. Absorption coefficient mu_a = 2.303 * e * x / 64500.
- HbO2 at 542 nm: 53,292 cm^-1/M. HbO2 at 556 nm: about 34,477. Hb at 556 nm: 54,540. At 1000 nm, HbO2 1,024 and Hb 206.8.
- Use the 542 nm HbO2 value for the green-channel absorption of red blood.

Beer-Lambert for a water tint (**Derived**):
- Hb mass fraction in diluted water = f * 150 g/L, where f is the blood volume fraction.
- A(542 nm, per cm) = 53292 * f * 150 / 64500 = 124 * f.
- Example: f = 1e-4 (100 ppm by volume), 10 cm path: A = 0.124, T = 10^-0.124 = 0.75. Green channel down about 25%.
- f = 1e-3 (1000 ppm), 10 cm: A = 1.24, T = 0.058. Essentially opaque in green, reads red.
- Pink vs red threshold: **Gap.** We did not find a sourced perceptual threshold. Hemoglobin visual-matching was historical (Sahli-style). Pick f by eye: pink around 1e-5 to 1e-4 at 10 cm, red around 1e-3. Mark as tuning, not measurement.

Density and sinking (sourced density plus **Derived**):
- Blood density 1.06 g/mL vs water 1.00. At f = 1e-3, mixture density is about 1.00006 g/mL, so the plume will not sink as a distinct layer. In a moving river, advection dominates. Sinking matters only for a concentrated pool.

Realistic shed volumes: **Gap.** Search did not return a sourced blood-loss volume per cut. Use the standard clinical reference if we need it (not sourced here).

## 4. Graphics and games

Solver and dye advection:
- Stam (1999), "Stable Fluids," SIGGRAPH 1999, pp. 121-128. Unconditionally stable semi-Lagrangian advection plus implicit diffusion and pressure projection. Copies: https://pages.cs.wisc.edu/~chaol/data/cs777/stam-stable_fluids.pdf ; https://history.siggraph.org/?p=116411 (archive entry). Third-party copies; not checked against the ACM original.
- Linear interpolation in first-order semi-Lagrangian causes numerical diffusion; this smears dye and damps velocity. Source: https://cs237d.stanford.edu/smoke.pdf
- BFECC (back and forth error compensation and correction) reduces dissipation and diffusion for smoke, velocity and dye, with second-order accuracy in time and space when applied to the first-order semi-Lagrangian scheme. Source: https://faculty.cc.gatech.edu/~jarek/papers/Advect.pdf (also https://core.ac.uk/download/4687624.pdf)
- MacCormack: no sourced comparison in this pass. Our recommendation: use BFECC on the dye and foam channels, with a clamp on the result to avoid overshoot, because we already run semi-Lagrangian advection. Verify the clamp behavior ourselves.
- Mass conservation for dye: advect a scalar that stays bounded (clamp to [0,1] or to the local min/max of the back-traced neighbors), then compare total dye mass over time as a regression test.

Wound and blood rendering:
- Render-target / sphere-mask wounds: Tom Looman, "Rendering Wounds on Characters" (Unreal). Render spheres into a mask on the character; scale the sphere over time to make blood spread through clothing; dry out or fade by damage. Sources: https://tomlooman.com/unreal-engine-render-character-wounds/ and https://tomlooman.com/rendering-wounds-on-characters
- Decal accumulation: Epic's liquid-decal documentation (accumulation fed by a dripping emitter). Source: search summary only, verify on docs.unrealengine.com.
- Skinned-mesh decals: Shadow Warrior (2014) presentation covers blood on skinned characters, comparing geometry methods and noting dismemberment forces decal splitting. Source: https://www.slideshare.net/jaros_p/the-technology-behind-shadow-warrior-ztg-2014
- Ghost of Tsushima: an unofficial RealtimeVFX forum post says katana blood is deferred ribbons plus billboards, no meshes, and that runtime normals come from the edge of an erosion mask. Treat as secondhand. Source: https://realtimevfx.com/t/vfx-of-ghost-of-tsushima-a-recent-blog/15815/10
- Sekiro, Red Dead Redemption 2, The Last of Us Part II, Mortal Kombat: **Gap.** We found no primary GDC talk or source on their blood decal or wound systems in this pass. The CGWorld report on the Sekiro GCC 2019 talk covers the shader rework, not blood: https://cgworld.jp/feature/201905-gcc01-sekiro.html

Subsurface, specular and drying (**Gap**): we did not source a blood BSDF or SSS radius. Practical starting point, to be tuned: a thin-film red layer with a sharp specular lobe for wet blood, plus a roughness increase and a hue shift toward brown as the drying clock advances.

## Recommended constants for code (summary)

| Name | Value | Status |
|---|---|---|
| blood_density | 1060 kg/m^3 | sourced |
| blood_viscosity | 3.5e-3 Pa·s | sourced |
| hb_conc_whole_blood | 150 g/L | sourced |
| hb_molar_mass | 64500 g/mol | sourced |
| eps_HbO2_542nm | 53292 cm^-1/(mol/L) | sourced |
| absorbance_per_cm_per_blood_fraction | 124 cm^-1 | derived |
| plasma_viscosity | 1.3e-3 Pa·s | sourced (verify) |
| surface_tension | about 0.055 N/m | not sourced |
| pink_vs_red_fraction | 1e-5 to 1e-4 pink, about 1e-3 red | tuning, not sourced |
| clot / drying time constants | none | gap |
| cut blood volume | none | gap |
| fabric area factors | woven > twill > knit | qualitative, sourced |
