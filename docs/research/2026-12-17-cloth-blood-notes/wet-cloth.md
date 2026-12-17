# Wet cloth, wet sand, and wet-fabric optics: research for rill

Scope: a white kimono (cotton or silk) that wets when the walker wades, wet cloth that picks up sand, and wet zori, geta, and waraji. Research only. No code changes.

Legend: **[S]** = read in a fetched primary or near-primary source. **[Q]** = seen only in a search snippet, not opened. **[D]** = derived by us from a cited source; check before use.

## 1. Water in fabric: wicking, uptake, drying

**Lucas-Washburn model.** Wicking height in yarns and fibers is treated as roughly proportional to the square root of time while gravity is negligible, and the height-squared versus time fit is the usual approach for woven cotton. [S] https://www.ijcce.ac.ir/article_7843_c2fa35a6ea07d911cdbf2b6fa55b3076.pdf (search snippet only; the wider sources are listed below). [Q] https://www.sciencedirect.com/topics/engineering/lucas-washburn-equation

Caveats: fabric capillaries are not straight constant-radius tubes, a single-radius Lucas-Washburn law does not describe measured kinetics well, and the model fits poorly at long times when gravity matters. [Q] https://pubs.aip.org/aip/bmf/article-pdf/doi/10.1063/1.4820413/9268207/051501_1_online.pdf and [Q] https://www.researchgate.net/publication/237535893_Investigation_on_moisture_transport_through_polyestercotton_fabrics

**Cotton yarn numbers.** A study of cotton yarn fit a generalized Lucas-Washburn model and reported an equilibrium height of 29 ± 0.601 mm and a liquid diffusion coefficient for distilled water of 1.54 ± 0.159 mm²/s (viscose about 2.77 mm²/s). [Q] https://www.academia.edu/9652058/Dynamics_of_capillary_rise_in_yarns_Influence_of_fiber_and_liquid_characteristics (snippet, not opened; verify the full text before use.)

[D] If h² = D·t holds with D = 1.54 mm²/s, the yarn wicks about 1.2 mm in 1 s, 3.9 mm in 10 s, 9.6 mm in 60 s, and reaches the 29 mm plateau near 550 s. This is a yarn number, not a hem number, and it is a guide only.

**Lateral spreading on a fabric.** A blend of meta-aramid and cotton (60/40) measured with AATCC 195 gave a spreading speed of 4.93 to 5.24 mm/s and a maximum wetted radius of 25 mm, with wetting time about 3.2 to 3.3 s. [S] https://pmc.ncbi.nlm.nih.gov/articles/PMC9788630 (Table 2). This is radial spread on a flat sample. It gives an order of magnitude for a fast-wicking fabric, not a silk or linen figure.

**Silk and linen wicking.** A silk wicking study reports that wicking height correlates strongly with time and that mass absorbed per centimeter falls as height rises. [Q] https://www.scirp.org/html/4-2160136_96215.htm. We found no measured mm/s hem-rise figures for silk or linen. This is a gap.

**Saturation and water retention.** The commercial moisture regains (ASTM D1909, 65% RH standard atmosphere) are silk 11.0%, linen 8.75%, cotton 7.0 to 8.5% by form. These are commercial values, and ASTM states they do not map to measured equilibrium regains. [Q] https://store.astm.org/d1909-04r12.html and [Q] https://nvlpubs.nist.gov/nistpubs/Legacy/circ/nbscircular41e3.pdf (NIST circular: the standard atmosphere is 65% RH at 70 °F). Regain is not saturation. We did not find an authoritative g water per g fabric saturation value for cotton, silk, or linen. This is a gap. [D] For a first pass, use regain as the dry-state moisture, and treat free saturation as a separate, larger number to measure.

**Drying.** Drying time rises with the amount of water taken up, and a fabric's water-holding capacity is reported as roughly independent of fiber type in one DTIC report. Its cotton results were 2.25 h (cotton lawn, 100 g/m², 0.28 mm) and 5.5 h (cotton duck, 362 g/m², 0.66 mm). [Q] https://apps.dtic.mil/sti/pdfs/ADA276420.pdf. The conditions in the snippet are not fully specified, so treat these as relative.

AATCC 201 on a sweat-wetted blend (0.2 mL, 1.5 m/s airflow) gave 1.37 mL/h. [S] https://pmc.ncbi.nlm.nih.gov/articles/PMC9788630 (Table 3). Still-air drying is slower than forced airflow, and the Physics note on drying fabrics says the rate depends on sample dimensions, porosity, and airflow. [Q] https://physics.aps.org/articles/pdf/10.1103/Physics.15.s22

**Adhesion when wet.** Wet fabric in contact with wet skin raises friction more than twofold over dry contact, and liquid bridges contribute to the extra adhesion. [S] https://pmc.ncbi.nlm.nih.gov/articles/PMC2607440 and [S] https://pmc.ncbi.nlm.nih.gov/articles/PMC6124082. The first is the more useful for a clinging-cloth constant.

Gaps: no measured hem-height speeds for silk or linen; no authoritative cotton saturation in g/g; no still-air drying curve for a kimono-weight cotton; no drape-change numbers from a primary source.

## 2. Graphics: wet cloth and liquid-fabric models

**Huber, Pabst, Straßer, "Wet Cloth Simulation," SIGGRAPH 2011 poster (DOI 10.1145/2037715.2037726).** A bibliography record also lists a CGI 2011 paper with the title "Wet Cloth Simulation: A Fast Simulation Framework for Liquid Diffusion in Porous Textiles." [Q] https://history.siggraph.org/?p=129652 and [Q] https://puma.ub.uni-stuttgart.de/bibtex/249a9b5e0f56b220d94c809f8d0929ddc/mueller. We did not open the poster text, so we cannot confirm its equations or constants. The claim that the model solves a Fick-type diffusion on cloth comes from a search summary, not from the source. [Q] https://www.cs.columbia.edu/cg/wetcloth/main.pdf (the PDF exceeded our fetch size limit).

**Fei, Batty, Grinspun, Zheng, "A Multi-Scale Model for Simulating Liquid-Fabric Interactions," ACM TOG 37(4), SIGGRAPH 2018, Article 51.** [S] https://www.cs.columbia.edu/cg/wetcloth/ . The model:
- treats woven and knit fabrics as porous media, with liquid and solid velocity fields (mixture theory);
- tracks a scalar saturation variable that sets pore pressure;
- includes buoyancy, nonlinear drag, pore (capillary) pressure, dripping, and convection-diffusion;
- derives homogenized drag and pore-pressure terms that reflect fabric anisotropy, from a yarn-level porous microstructure;
- uses a quasi-static model for liquid spreading in the fabric.

Validation is qualitative: splashing, wringing, obstacle collisions, and comparisons with simple experiments. Code: https://github.com/nepluno/libWetCloth (the C++ code is off-line, so it is not a real-time reference).

The supplemental PDF has no readable parameter tables in our fetch. [S] https://www.cs.columbia.edu/cg/wetcloth/supplemental.pdf (binary stream; not readable). Gap: the parameter values (permeability, capillary pressure, grid sizes) are in that PDF or the code and are unread.

**Data layout for a real-time approximation.** None of the sources we opened prescribes a per-vertex or per-texel layout for a game. Our recommendation, which is [D] and not from a source: store a saturation scalar `s` in `[0,1]` per texel of the wetness map (or per vertex, in a skinned cloth's rest-space UV), advance it with a diffusion step in UV space that respects the hem's contact, and decay it with a drying rate. A UV-space map survives skinning and is cheap to sample.

**Real-time wetness in games.** Kass and Miller tracked a per-area wetness value that linearly reduces diffuse reflectance. [Q] https://graphics.cs.yale.edu/publications/rendering-wet-materials (search summary). Use this as the baseline darkening term.

## 3. Optics of wet fabric

**Why dry white cloth looks white.** Cotton and air are both mostly transparent. White comes from scattering at every fiber-air boundary, where the index jumps from about 1.0 to about 1.5 or more. Water (n ≈ 1.33) fills the gaps and lowers the index mismatch, so scattering drops and the fabric looks darker and more see-through. [Q] https://wtamu.edu/~cbaird/sq/2013/11/06/why-does-water-make-a-shirt-darker and [Q] https://www.sciencefocus.com/science/why-do-clothes-get-darker-when-wet (popular science; the mechanism matches the physics).

**Model numbers (WetSpongeCake / micro-ellipsoid, 2024).** [S] https://arxiv.org/html/2401.15628v3 . The model uses porosity P, liquid saturation S, and refractive indices η_p (particle) and η_l (liquid). Values from its supplemental table:
- cloth: P = 1, Z = 4, η_p = 2.4, η_l = 1.33, σ = σ_p = 0.1;
- sand (air-filled): P = 0.425, S = 0, η_p = 2.1, η_l = 1;
- sand (saturated): P = 0.425, S = 1, η_l = 1.33.

The paper reports that wet cloth has reduced reflection and enhanced transmission. It gives no quantitative reflectance or albedo measurement. Its validation is by comparing renders with photographs. Its cited measurement background is Twomey et al. (1986), "Reflectance and albedo differences between wet and dry surfaces." [Q as cited in the paper]

**Water's reflection.** Water at n = 1.33 reflects about 2% at normal incidence, and reflection rises toward grazing. [S] https://www.fxguide.com/?p=43362 (the article writes "90° angle" for the 2% figure; the physics gives 2% at normal incidence, which is what we use). Check: R = ((1.33 − 1)/(1.33 + 1))² ≈ 0.020.

**Game-side wetness.** [S] https://www.fxguide.com/?p=43362 (Sébastien Lagarde's material, via fxguide):
- wet porous surfaces are darker; the wet/dry albedo relation is nonlinear (gamma-like), depends on the IOR of surface and water and the dry albedo, and is strongest in the mid-range of dry albedo;
- wet surfaces shift toward higher saturation;
- wet rough surfaces become smoother and more mirror-like, and drying removes specular strength faster than diffuse darkening;
- Nakamae's wet asphalt used a diffuse attenuation factor of 0.1 to 0.3 and a specular boost of 5 to 10;
- rough, porous, low-albedo materials wet more strongly; the team added an artist-facing porosity mask.

The article's porosity and roughness values are not numeric. Jensen, Legakis, and Dorsey (1999) combines a surface-water reflection model with subsurface scattering. [Q] https://graphics.stanford.edu/~henrik/papers/egwr99 . We could not open the PDF, so its equations are unread.

**Lagarde "Water drop" blog series.** The blog URL we tried (404) did not resolve, and our search did not find the posts. The fxguide article is the closest primary-quality source. Gap: the original Water Drop posts.

**Uncharted 4.** A Naughty Dog GDC 2016 talk lists "Wetness Shading" and "Moss Shading." [S] https://www.realtimerendering.com/advances/other/2016/naughty_dog/index.html . The slides hold the details, and we did not open them.

## 4. Sand sticking to wet surfaces

**Liquid bridges give cohesion.** Mitarai and Nori (Adv. Phys. 55, 2006) review wet granular matter with emphasis on cohesion from capillary liquid bridges. [S] https://arxiv.org/abs/cond-mat/0601660 (abstract). The full text (arXiv PDF) returned a 403 in our fetch, so the force equations and saturation thresholds are unread. Fingerle and Herminghaus show that hysteretic formation and rupture of bridges explain most wet-granular dissipation. [Q] https://pubs.rsc.org/en/Content/ArticleLanding/2012/SM/C2SM25883H and [Q] https://pubs.rsc.org/en/content/articlehtml/2012/sm/c2sm25883h

**Order of magnitude.** For millimeter-size sand grains in the pendular state, the largest capillary cohesion force is about 4 × 10⁻⁴ N. [Q] (search snippet of a sand shear-strength study; source not opened.)

**Per-contact and per-area pickup.** We found no measured sand-mass-per-area or per-contact figure for wet cotton or wet skin. Wet skin and wet fabric adhesion is the closest measured analogue (see section 1). Popular sources say wet items collect sand and that finer sand clings more. [Q] https://www.popsci.com/clean-up-sand/ . These are not measurements. This is the largest gap for the sand-pickup constant, and we recommend a bench test: weigh a wet and dry 10 × 10 cm swatch before and after a sand dab.

**Game techniques for caked dirt.** We did not find an opened primary source for Death Stranding mud, RDR2 wet-footprint accumulation, or Journey fabric sand. Uncharted 4 has a procedural mud system that washes away after a character steps into water (GDC summary). [Q] https://www.neogaf.com/threads/new-uncharted-4-environmental-pictures-gdc-talk.1204834/post-200254464 . This is a forum summary and unverified.

Recommended data layout, labeled [D]: a dirt mask per texel (or per vertex in UV space) in `[0,1]`. Accumulate it at a rate proportional to the local wetness times the contact sand density, and decay it with drying. Keep wet adhesion (higher accumulation) separate from dry shedding (decay), so a dry kimono shakes sand off slowly.

## Constants to use (with status)

| Quantity | Value | Units | Status | Source |
|---|---|---|---|---|
| Cotton yarn wicking diffusion D | 1.54 | mm²/s | S (yarn, not hem) | academia.edu link above (Q) |
| Cotton yarn equilibrium height | 29 | mm | Q | same |
| Blend lateral spread speed | 4.9 to 5.2 | mm/s | S | PMC9788630 Table 2 |
| Silk regain (commercial) | 11.0 | % | Q | ASTM D1909 |
| Linen regain (commercial) | 8.75 | % | Q | ASTM D1909 |
| Cotton regain (commercial) | 7.0 to 8.5 | % | Q | ASTM D1909 |
| Water IOR | 1.33 | (dimensionless) | S | fxguide |
| Water reflection, normal incidence | 2.0 | % | S (derived) | fxguide, checked |
| Nakamae diffuse factor, wet asphalt | 0.1 to 0.3 | (dimensionless) | S | fxguide |
| Nakamae specular boost | 5 to 10 | (dimensionless) | S | fxguide |
| WetSpongeCake cloth porosity / index | P = 1, η_p = 2.4, σ = 0.1 | (mixed) | S | arXiv 2401.15628 Supp. Table 1 |
| Wet sand grain cohesion (mm grains, pendular) | ~4 × 10⁻⁴ | N | Q | sand shear-strength snippet |
| Fabric drying, cotton lawn vs duck | 2.25 vs 5.5 | h | Q | DTIC ADA276420 |

No cotton or silk saturation capacity (g water per g fabric) and no sand-pickup mass per area is in this table, because we did not find a source for them.

## Gaps and next steps

1. Silk and linen hem-rise speeds (mm/s): no source found. Measure with a 2 cm vertical strip.
2. Saturation capacity (g/g) for cotton, silk, linen: not found. Measure by weighing a dry and a soaked swatch.
3. Sand pickup per area: not found. Bench test as above.
4. Full-text reads still needed: Fei 2018 (the 10 MB PDF exceeded the fetch limit), Huber 2011 poster, Mitarai and Nori (full PDF), Jensen 1999 (PDF), the Lagarde Water Drop series, and the Uncharted 4 and Death Stranding slides.
5. Death Stranding and RDR2 dirt systems: not found in the sources we searched.

## Sources

- https://www.cs.columbia.edu/cg/wetcloth/
- https://www.cs.columbia.edu/cg/wetcloth/supplemental.pdf (binary; not readable)
- https://history.siggraph.org/?p=129652
- https://www.fxguide.com/?p=43362
- https://arxiv.org/html/2401.15628v3
- https://arxiv.org/abs/cond-mat/0601660
- https://pmc.ncbi.nlm.nih.gov/articles/PMC9788630
- https://pmc.ncbi.nlm.nih.gov/articles/PMC2607440
- https://pmc.ncbi.nlm.nih.gov/articles/PMC6124082
- https://www.realtimerendering.com/advances/other/2016/naughty_dog/index.html
- https://store.astm.org/d1909-04r12.html
- https://nvlpubs.nist.gov/nistpubs/Legacy/circ/nbscircular41e3.pdf
- https://apps.dtic.mil/sti/pdfs/ADA276420.pdf
- https://physics.aps.org/articles/pdf/10.1103/Physics.15.s22
- https://www.academia.edu/9652058/Dynamics_of_capillary_rise_in_yarns_Influence_of_fiber_and_liquid_characteristics
- https://www.scirp.org/html/4-2160136_96215.htm
- https://pubs.rsc.org/en/Content/ArticleLanding/2012/SM/C2SM25883H
- https://graphics.stanford.edu/~henrik/papers/egwr99
- https://graphics.cs.yale.edu/publications/rendering-wet-materials
- https://www.popsci.com/clean-up-sand/
- https://wtamu.edu/~cbaird/sq/2013/11/06/why-does-water-make-a-shirt-darker
- https://www.sciencefocus.com/science/why-do-clothes-get-darker-when-wet
