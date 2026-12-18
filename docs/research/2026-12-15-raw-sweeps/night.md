# Night rendering research for the rill garden scene

Date of sweep: 2026-12-15. Scope: physically based moonlight, night perception, night sky, shipped-game practice, Bevy 0.20 support, and Japanese moon-viewing culture.

Method: web searches and page reads only. No files were downloaded. Several PDFs (the Jensen 2001 paper, the Krisciunas and Schaefer paper, the Hipparcos and Kirk and O'Brien papers) could not be parsed by the fetch tool, so their claims below come from abstracts, search snippets, or secondary sources. Each item is marked **verified** (read on the page), **snippet** (seen only in search results), or **unverified** (a claim I could not confirm).

Gaps: Witcher 3, Death Stranding and Red Dead Redemption 2 night-lighting specifics were not found. No primary source on star scintillation or halos was read. Starfield crate survey was not done.

---

## 1. Physically based moonlight

**What it is.** Moonlight is reflected sunlight. Ground illuminance from a full moon on a clear night is on the order of 0.1 to 0.3 lux near the zenith, far below daylight (about 10^5 lux for a clear noon sun).

**Numbers across sources.**
- Bevy's `bevy_light` 0.20.1 docs list full moon on a clear night at 0.05 to 0.3 lux, a moonless clear sky with airglow at 0.002 lux, and a moonless overcast starlit sky at 0.0001 lux. **Verified.** https://docs.rs/bevy_light/latest/bevy_light/struct.DirectionalLight.html
- Unity HDRP docs: moonlight under a clear night sky is below 1 lux; starry night with no moon, including airglow, is 0.002 lux. **Verified.** https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Physical-Light-Units.html
- Patry (Sucker Punch) uses "Average Illuminance 0.05 lux" as the night comparison point. **Verified.** https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html
- Ecology papers have quoted full-moon values from 0.1 to 2.2 lux. A GFZ Potsdam paper argues that several of these are wrong, and that mid-latitude full moons at high elevation give much less than 0.3 lux. **Snippet.** https://gfzpublic.gfz-potsdam.de/pubman/item/item_2022891_5/component/file_2029888/2022891.pdf and https://www.jsheld.com/uploads/Nighttime-Visibility-in-Varying-Moonlight-Conditions.pdf (search snippet only; PDF did not parse)

**Recommendation.** Use 0.1 to 0.3 lux for a full moon at elevation 40 to 60 degrees and scale with sine of elevation (plus extinction near the horizon). Treat 2 lux as an error.

**Phase and elevation model.** Krisciunas and Schaefer (1991), "A Model of the Brightness of Moonlight," PASP 103, 1033. It gives scattered moonlight from phase, lunar zenith distance, sky zenith distance, lunar-sky separation and extinction. Reported accuracy is 8 to 23 percent in V band. **Snippet.** https://cta-redmine.irap.omp.eu/attachments/download/3619/1991PASP__103_1033K.pdf (search result only). Later checks say measured sky is often brighter than the model predicts, especially near the Moon. **Snippet.** https://arxiv.org/pdf/2205.07773

**Opposition surge.** Not researched in this sweep. Jones et al. (2013) improves the model with a solar spectrum, a lunar albedo fit from Kieffer and Stone (2005), and a physical atmosphere. **Snippet.** https://arxiv.org/pdf/2205.07773

**Spectrum.** Moonlight is sunlight reflected by a low-albedo, slightly red-brown regolith, so its color is close to the solar spectrum with a small reddening. I did not find a sourced color temperature figure. Treat "cool blue" as an artistic choice, not a measured fact. The Jensen paper uses measured lunar albedo maps and a specialized BRDF, so a physical model would follow that route. **Verified in abstract.** https://cseweb.ucsd.edu/~henrik/papers/nightsky/

**Cost in a real-time engine.** Cheap. One extra directional light with a physical lux value and a moon-disc texture. The moon's illuminance can be computed from phase and elevation on the CPU each frame.

---

## 2. Night perception

**Purkinje shift and mesopic vision.**
- Kirk and O'Brien (2011), "Perceptually Based Tone Mapping for Low-Light Conditions," ACM TOG 30(4), DOI 10.1145/2010324.1964937. It models the Purkinje color shift with a single control. **Snippet.** https://history.siggraph.org/?p=114629 and https://api.crossref.org/works/10.1145%2F2010324.1964937
- Jensen et al. (2000 tech report, "Night Rendering," UUCS-00-016) treats tone reproduction for mesopic and scotopic conditions. **Snippet.** https://www-old.cs.utah.edu/docs/techreports/2000/abstracts/UUCS-00-016a.pdf
- Patry (Sucker Punch, SIGGRAPH 2021, "Real-Time Samurai Cinema") is the most useful shipped-game reference. Rods and cones are modeled with rods being monochromatic and sharing cone pathways. The shift is a delta in opponent color space, citing Cao et al. (2008) and Kirk and O'Brien (2011). The slides give constants and an HLSL-style `PurkineShift` function. **Verified.** https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html (PDF: https://www.advances.realtimerendering.com/s2021/jpatry_advances2021.pdf)

**Color and tone details from Patry.** Per-channel Reinhard tonemapping in Rec.709 pushes saturated colors toward cyan, magenta and yellow. Sucker Punch tested several working spaces and built a custom space by moving the red primary x coordinate from 0.713 to 0.75. White balance is a von Kries adaptation in Bradford LMS space, folded into the tonemap matrix. **Verified.**

**Film practice (day-for-night).** Not researched. Commonly: cool blue cast, lowered saturation, crushed shadows. Treat as background, not a sourced claim.

**Exposure strategy.**
- Unity community guidance: 0 EV for a moonless night, about 3 EV for a moonlit scene. **Snippet, community.** https://discussions.unity.com/t/getting-celestial-body-custom-sun-moon-disk-to-work-properly-with-pbr-sky-hdrp-volumes/819480 (search results only)
- Far Cry 5 talk (2018): full moonlight is barely brighter than a 500-lumen bulb 100 m away. **Snippet.** https://www.advances.realtimerendering.com/s2018/The%20Challenges%20of%20Rendering%20an%20Open%20World%20in%20Far%20Cry%205%20(With%20Notes).pdf

**Recommendation.** Drive ev100 from the physical scene luminance, not a hand-tuned constant. Add a Patry-style mesopic pass with one strength slider, applied only when the scene is dark.

**Cost.** Low. A per-pixel opponent-space adjustment in a post pass.

---

## 3. The night sky

**Star catalogs and licensing.**
- Yale Bright Star Catalogue (VizieR V/50, 5th edition, Hoffleit et al. 1991). The license for the VizieR copy was not found. The derived BSC5P-JSON conversion scripts are CC0, but that does not cover the catalog data. **Snippet.** https://vizier.u-strasbg.fr/viz-bin/ftp-index?V/50 and https://github.com/frostoven/BSC5P-JSON
- Hipparcos and Tycho (ESA, CDS I/239): CC BY-NC 3.0 IGO. Non-commercial. Attribution to ESA is required. **Snippet.** https://www.cosmos.esa.int/web/hipparcos/catalogues and https://cds.unistra.fr//hipparcos.html
- Action: before shipping, read the VizieR terms for V/50 and decide between the Yale data (after the check) or a derived dataset that you can document.

**Starfield method.** Jensen et al. (2001) render each visible star with position, magnitude and temperature from astronomical data, plus a Milky Way from a processed photograph, and zodiacal, galactic light and airglow from measured data. **Verified in abstract.** https://cseweb.ucsd.edu/~henrik/papers/nightsky/ (full PDF at https://graphics.cs.yale.edu/sites/default/files/nightsky.pdf did not parse.)

**Recommendation.** Build a star point list from a catalog with magnitude-to-flux conversion, pass it through bloom, and render the Milky Way and airglow as a low-intensity sky dome layer.

**Atmospheric extinction and scintillation.** Not researched. Standard practice: reduce brightness and color-shift stars near the horizon using airmass. I did not find a sourced scintillation model.

**Moon disc.**
- NASA CGI Moon Kit: color maps built from three of seven LROC bands, with high-latitude gaps filled by an LRO altimetry albedo map (LDAM). Free to download. The kit page is https://svs.gsfc.nasa.gov/4720 (last updated 2026-01-09 per the page). **Snippet.** https://svs.gsfc.nasa.gov/cgi-bin/details.cgi?aid=4720
- The "not for scientific use" caveat comes from a secondary news site (Gigazine). **Snippet, unverified.**
- License: NASA media is generally public domain, but the page's own credits are the authority. I did not open the license text.

**Earthshine and limb darkening.** Not researched in detail. Jensen et al. model the moon with a BRDF and measured albedo maps, which covers limb darkening implicitly. Earthshine is a known effect on the unlit limb. **Unverified.**

**Halos and coronas through thin cloud.** Not researched. This is a candidate effect for the cloud layer, to be scoped with a dedicated search.

**Fog and mist.** Moonlight through river mist is a forward-scattering case. The existing local fog volumes can take a moonlit phase term. Not sourced.

**Cost.** Star point list is cheap. Milky Way and airglow dome is one texture. The moon disc is cheap. Correct limb darkening and earthshine add a small shader cost.

---

## 4. Shipped-game practice

- **Ghost of Tsushima.** Patry's 2021 talk describes "stylized realism" and the lighting and tonemapping pipeline. The night-specific parts were not confirmed. **Snippet.** https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html
- **Red Dead Redemption 2.** No primary source on night lighting was found. A DTF article describes a real-time cloud map that accounts for time of day. **Snippet, Russian-language.** https://dtf.ru/id17412/62607-kak-v-red-dead-redemption-2-ustroeny-vizualnye-effekty
- **Horizon and Death Stranding (Decima).** Guerrilla and Kojima's SIGGRAPH 2017 Decima talk covers spherical area lights and height fog. No night-specific content was confirmed. **Snippet.** https://www.advances.realtimerendering.com/s2017/DecimaSiggraph2017.pdf
- **The Witcher 3.** Not searched.
- **Unreal Engine SkyAtmosphere.** Two directional lights: index 0 is the sun, index 1 is the moon. Set "Atmosphere Sun Light Index" per light. The docs say Atmosphere Sun Light is disabled for index-1 lights, which keeps the moon from being tinted by the sky's sun scattering. The snippet was truncated, so confirm the exact property in the current docs. **Snippet.** https://dev.epicgames.com/documentation/unreal-engine/sky-atmosphere-component-in-unreal-engine
- **Unity HDRP.** Directional lights use lux. Physically Based Sky expects about 130,000 lux for the sun. Lights must have "Affect Physically Based Sky" enabled, and baked lights are ignored. **Verified.** https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@12.0/manual/Override-Physically-Based-Sky

**Lesson from the sources.** Shipped night work uses a physical lux value for the moon, a separate light for it, a low-saturation tonemap, and a mesopic color shift. The exact game-by-game details were not found.

---

## 5. Bevy specifics

- `bevy_light` 0.20.1 docs say a `DirectionalLight` is lux-based and gives the moon reference values above. **Verified.** https://docs.rs/bevy_light/latest/bevy_light/struct.DirectionalLight.html
- The atmosphere requires a `Atmosphere` component on a `Camera3d`. The atmosphere flag on a `DirectionalLight` changes only the appearance of the solar disk, not its illuminance or shadows. This was read from docs for `bevy_light` 0.18 and 0.19 (search snippet), so confirm for 0.20. **Snippet.** https://docs.rs/crate/bevy_light/0.18.1/source/src/directional_light.rs
- The Bevy atmosphere example uses one `DirectionalLight` (`lux::RAW_SUNLIGHT`) and one atmosphere. It has no moon. **Verified.** https://bevy.org/examples/3d-rendering/atmosphere/
- Two atmosphere-aware directional lights (sun plus moon) are **not confirmed** in Bevy 0.20. The Unreal pattern is the model to copy. Verify in the 0.20 source before building on it.
- `bevy_atmosphere` (neopallium fork; original by Shatur): the newest mapping found was Bevy 0.15 to bevy_atmosphere 0.11. No evidence of 0.20 support. Treat as stale. **Snippet.** https://lib.rs/crates/bevy_atmosphere
- Star and night-sky crates: not surveyed. Build the starfield in-house from the catalog to avoid the unknown maintenance status.

**Practical path.** Keep Bevy's atmosphere for the day sky and sun. Add a moon light with a lux value and a custom night-sky dome (stars, Milky Way, airglow, moon disc) rendered under the atmosphere. Drive exposure from the scene. Verify the 0.20 API before committing.

---

## 6. Japanese moon-viewing culture

- **Ginkakuji Kogetsudai (moon-viewing platform).** A sand cone roughly 180 cm high, retouched every four to six weeks to keep the form. The pavilion's upper floor was used for moon viewing, and the sand is said to catch the moonlight. **Snippet, travel and encyclopedia sources.** https://www.worldhistory.org/Ginkakuji/ and https://muza-chan.net/japan/index.php/blog/pure-zen-in-kyoto-kogetsudai-moon-viewing-platform
- **Ginkakuji sand and silver.** The pavilion is not silver, and scientific tests of its timbers say it was never silver-leafed. **Snippet.** https://www.worldhistory.org/Ginkakuji/
- **Katsura Imperial Villa.** The Ko-shoin's moon-viewing veranda (Tsukimi-dai) juts out over the pond. The Shoin moon-viewing spot sits beyond the pond. **Snippet, travel sources.** https://en.japantravel.com/kyoto/kyoto-katsura-imperial-villa/13027
- **Katsura double-moon claim.** One source reports that a modern computer calculation finds the moon doubled, in the sky and on the pond, from 8 to 10 PM. **Single source, unverified.**
- **Geppa-ro teahouse.** Designed for watching the moon's reflection in the lake. **Snippet.** https://en.japantravel.com/kyoto/kyoto-katsura-imperial-villa/13027
- **Susuki grass and tsukimi offerings.** Not researched in this sweep.

**Design implication.** A moonlit garden should have a moon-viewing vantage (a veranda or a raised sand cone), a reflection surface (the koi pond), and a sightline toward the moon's rising position.

---

## 7. Ranked shortlist: 10 most impactful night additions for this scene

1. **Physical moon light.** A second directional light at 0.1 to 0.3 lux for a full moon, elevation-scaled, with a cool tint and a moon-disc texture. The biggest visual gain for the cost. Verify the Bevy 0.20 two-light path first.
2. **Night exposure from scene luminance.** Drive ev100 from the physical lux values so the scene reads as night without a fixed magic number. Keep manual override for art.
3. **Patry-style Purkinje pass.** One strength slider, applied in dark regions only, with the custom red-primary tweak if colors shift toward yellow.
4. **Starfield from a catalog point list.** Magnitude-to-flux, bloom, horizon extinction. Settle the Yale or Hipparcos license question first (Hipparcos is non-commercial).
5. **Milky Way and airglow sky dome.** One low-intensity texture under the atmosphere, giving the sky a non-black base.
6. **Moon disc from the CGI Moon Kit.** Phase from sun-moon geometry, limb darkening, earthshine on the unlit limb. Check the NASA page's terms before shipping.
7. **Moon reflection on the koi pond.** Screen-space or planar reflection of the moon's specular highlight. Anchored in the Katsura and Geppa-ro tradition.
8. **Moonlit fog and mist.** Add a moon-direction forward-scattering term to the existing river mist volumes. Strong for the river.
9. **Night ambient from the sky dome.** Feed the moon and airglow into the environment map at low level so shadows are not pure black.
10. **Warm-light isolation.** Keep the candle-lit lanterns as the only warm sources and desaturate everything else in the mesopic blend. This carries the "moon and lantern" contrast.

Lower priority, not researched enough to rank: thin-cloud halos and coronas, earthshine detail, and scintillation.

---

## Sources (consolidated)

- Bevy lux reference values: https://docs.rs/bevy_light/latest/bevy_light/struct.DirectionalLight.html
- Bevy atmosphere example: https://bevy.org/examples/3d-rendering/atmosphere/
- bevy_light atmosphere flag (0.18 source): https://docs.rs/crate/bevy_light/0.18.1/source/src/directional_light.rs
- bevy_atmosphere crate: https://lib.rs/crates/bevy_atmosphere
- Jensen et al. 2001 abstract: https://cseweb.ucsd.edu/~henrik/papers/nightsky/
- Jensen et al. 2001 PDF: https://graphics.cs.yale.edu/sites/default/files/nightsky.pdf
- Jensen et al. 2000 tech report: https://www-old.cs.utah.edu/docs/techreports/2000/abstracts/UUCS-00-016a.pdf
- Kirk and O'Brien 2011: https://history.siggraph.org/?p=114629 and https://api.crossref.org/works/10.1145%2F2010324.1964937
- Patry SIGGRAPH 2021 (Sucker Punch): https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html
- Krisciunas and Schaefer 1991 (PASP 103, 1033): https://cta-redmine.irap.omp.eu/attachments/download/3619/1991PASP__103_1033K.pdf
- Moonlight model critique: https://arxiv.org/pdf/2205.07773
- Full-moon lux values, controversy: https://gfzpublic.gfz-potsdam.de/pubman/item/item_2022891_5/component/file_2029888/2022891.pdf and https://www.jsheld.com/uploads/Nighttime-Visibility-in-Varying-Moonlight-Conditions.pdf
- Unity HDRP light units: https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Physical-Light-Units.html
- Unity HDRP Physically Based Sky: https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@12.0/manual/Override-Physically-Based-Sky
- Unreal SkyAtmosphere: https://dev.epicgames.com/documentation/unreal-engine/sky-atmosphere-component-in-unreal-engine
- NASA CGI Moon Kit: https://svs.gsfc.nasa.gov/4720
- Yale BSC VizieR V/50: https://vizier.u-strasbg.fr/viz-bin/ftp-index?V/50
- BSC5P-JSON: https://github.com/frostoven/BSC5P-JSON
- Hipparcos and Tycho license: https://www.cosmos.esa.int/web/hipparcos/catalogues
- Far Cry 5 talk 2018: https://www.advances.realtimerendering.com/s2018/The%20Challenges%20of%20Rendering%20an%20Open%20World%20in%20Far%20Cry%205%20(With%20Notes).pdf
- Decima SIGGRAPH 2017: https://www.advances.realtimerendering.com/s2017/DecimaSiggraph2017.pdf
- Ginkakuji: https://www.worldhistory.org/Ginkakuji/ and https://muza-chan.net/japan/index.php/blog/pure-zen-in-kyoto-kogetsudai-moon-viewing-platform
- Katsura Imperial Villa: https://en.japantravel.com/kyoto/kyoto-katsura-imperial-villa/13027
