# Shishi-odoshi: mechanics, water model and sound

Research for replacing the canned rocking curve in `src/shishi.rs` with a simulation. Searches ran on
2026-12-14. Primary sources on a real device's dimensions and timing are thin: no source we reached
gives a tube length, bore, flow rate or cycle time, so those are our own choices, marked below.

## Mechanics

- A sozu is a segmented bamboo tube pivoted to one side of its balance point. Its heavier end rests on a
  rock; water trickles into the upper, open end and collects until the tube tips past the pivot and
  dumps it, then the heavy end drops back onto the rock with a sharp sound
  ([Wikipedia, Shishi-odoshi](https://en.wikipedia.org/wiki/Shishi-odoshi)).
- The University of Toronto demonstration calls the motion periodic but "discrete and discontinuous",
  not simple harmonic, and says the pivot's offset from the center of mass is what flips the empty
  shoot back up ([Toronto physics demos](https://ugdemos.physics.utoronto.ca/db/demos/shishi-odoshi-a-non-simple-non-harmonic-oscillator)).
- DIY guidance puts the tube's closed node near the middle and the pivot slightly off the middle
  ([Instructables](https://instructables.com/Shishi-Odoshi-for-Backyard-Pond), via search summary; the page
  itself would not load for us).
- Cycle time: the only figure is a Wikipedia video caption of about one minute to fill. We found no
  measured table, so the 8 to 16 s target is the brief's, not a sourced number.
- Why it tips past a threshold, from our own model: with the tube tilted mouth up, water pools at the
  closed tail and adds to the torque that holds the tail on the stone. Only once the level has climbed
  toward the mouth does the water's center of mass pass the pivot's vertical and the net torque change sign.
  Then tipping a little lets the water run toward the mouth, which moves its center of mass further out:
  a positive feedback that makes the tip abrupt. In our geometry (8 mm wall, 5.6 cm bore, 0.96 m tube) the
  net torque falls through zero at about 2.0 L of the tube's 2.4 L, almost whatever the tail weight
  (static sweep in `.scratch/static.py`, not kept).

## Shallow water in a tilting pipe

- Saint-Venant equations for a pipe of circular section: area `A` and discharge `Q`, with the pressure
  term `g I1(h)`, where `I1 = A (h - R) + T^3 / 12` is the first moment of the wet area about the free
  surface (`T` is the surface width). We checked `dI1/dh = A` numerically in a unit test.
- Tilt and rotation enter as a potential: axial acceleration `-g sin a + w^2 s` becomes an equivalent bed
  `zb(s)` with normal gravity `g_n = g cos a + alpha s`, so a lake at rest on the slope is the equilibrium.
- Numerical scheme: HLL flux with Audusse's hydrostatic reconstruction, which keeps lakes at rest exactly and
  copes with wet-dry fronts ([Audusse et al. 2004, SIAM J. Sci. Comput. 25](https://doi.org/10.1137/S1064827503431090),
  cited from memory, not re-read). Adopted over a central scheme because our tube runs dry every cycle.
- Pressurized flow: a tilted tube holds a 0.3 m column over its closed end, far above the 5.6 cm crown.
  The Preissmann slot, a narrow slit above the crown, carries this in the same equations. We set its
  wave speed to 6 m/s (a real pipe's is far higher; the sloshing here is slow) so the Courant number
  at a 1 ms step is 0.29. A first version with the textbook formula `(2/3)(2Rh - h^2)^(3/2)` for `I1`, which is
  wrong above the radius, flowed uphill and checkerboarded; the corrected form fixed it.
- Outflow over the lip: the floor ends at the mouth's lower lip (the cut is on a bias, so the lower lip
  projects 0.058 m past the upper), so the lip is a free overfall. Literature on circular-pipe free
  overfalls puts the brink depth near 0.75 of the critical depth
  ([Kouchakzadeh et al., Can. Water Resour. J.](https://www.tandfonline.com/doi/abs/10.4296/cwrj111), via
  search summary). We use the weir integral `Q = Cd sqrt(2g) * integral of width(y) sqrt(h - y) dy` with
  `Cd = 0.9`, and let the cell's own flux pass if it is larger (supercritical drain). A weir alone throttled
  the pour to 0.3 L/s in a first test; the water then stayed in the tube while the counterweight raised it.
- Rejected: a full 2D or SPH fluid (cost, and the 1D tube is the physics that matters), and a scripted
  fill curve (what we are replacing).

## Rocker dynamics

- One rigid body about the pivot: torque of gravity on the tube (uniform, 650 kg/m^3 bamboo, 10 percent
  over for nodes), a lumped tail weight, and every water cell; moment of inertia that follows the water;
  angular momentum bookkeeping `I w' = tau - w dI/dt` for water moving along the tube (Coriolis).
- Bamboo density: Moso culm wall 500 to 650 kg/m^3 in the radial gradient, 630 kg/m^3 flexure-specimen
  average, axial modulus 5 to 25 GPa, average 10.6 GPa
  ([Moso culm wall study, PMC4233722](https://pmc.ncbi.nlm.nih.gov/articles/PMC4233722)).
- Restitution of bamboo on a stone: we found no figure for the pair. Rockfall tables give about 0.5 for rock
  on bedrock ([RocScience](https://www.rocscience.com/help/rocfall/documentation/slope/materials/reference-tables/rocscience-coefficient-of-restitution-table-in-rocfall)).
  A lashed tube on a pin loses more, so we take 0.25 for the tail on the stone and 0.15 at the tipped stop;
  these are tuned, and give a faint second tick 0.3 s after the knock.
- Tuned values: tail weight 0.9 kg at 0.30 m from the pivot; pivot friction 0.05 N m s; inflow 0.225 L/s with
  a slow 8 percent wobble, a 3 mm lip crest below which a film does not spill, and a jet leaving the spout at 0.25 m/s. The tail weight is large because it must outweigh the tube's own mouth-heavy
  torque and the dribble that sloshes forward after a knock; with 0.7 kg a residue near the mouth re-tipped
  the rocker once or twice between pours.
- Caveat for the lead: the modeled tube holds 2.4 L, about ten times a garden piece, so the stream feeding
  it is thicker than a trickle (0.225 L/s). Shrinking the tube in `tools/blender/shishiodoshi.py` (bore 3 cm
  instead of 5.6 cm) would cut both numbers by three and look more like the real thing, but changes the model.

## Sound

- Air column: a closed-open tube resonates at `f = (2k - 1) c / (4 (L + 0.61 a))`. The 0.61 a end
  correction is Levine and Schwinger's for an unflanged pipe, 0.6133 a at low frequency
  ([Levine and Schwinger 1948, Phys. Rev. 73, 383](https://en.wikipedia.org/wiki/End_correction)). With
  `L = 0.94 m` and `a = 0.028 m`, that is 89.6, 269, 448 and 628 Hz. Bamboo angklung tubes follow a similar
  end-corrected formula, and their measured air-column peaks agree with calculation
  ([Hamdan et al., BioResources 17(1)](https://bioresources.cnr.ncsu.edu/?p=38351): a 528 Hz tube and a
  1095 Hz tube).
- Bending modes: free-free beam, `f1 = (beta L)^2 / (2 pi L^2) * sqrt(E I / (rho A))` with `(beta L)^2 = 22.37`:
  345 Hz for `E = 10 GPa`, 8 mm wall; overtone ratios 2.756, 5.404, 8.933. A modal study of a hollow pipe
  percussion instrument agreed well with theory
  ([npust study](https://val.npust.edu.tw/wp-content/uploads/2021/11/299-Preliminary-Study-of-Hollow-Pipe-with-an-Undercut-as-Percussion-Instrument.pdf),
  abstract only).
- Wall ovalling (n = 2 ring) near 1.2 kHz for a transverse modulus of 1 GPa; the angklung paper reports
  transverse modulus a tenth to a twentieth of the axial.
- Contact: a half-sine pulse about 0.9 ms long at 0.7 m/s, shortening as `v^-0.2` (Hertz). A soft strike
  therefore excites fewer high modes.
- Not found: any measured spectrum of a real shishi-odoshi knock. The mode weights (air odd harmonics
  rising with frequency because a small mouth radiates the low ones poorly; the "kon" is the third
  harmonic near 269 Hz) are our judgment and need an ear. The model's tube is much longer than a real one,
  so its air pitch is lower (a 30 cm tube sounds near 270 Hz fundamental).

## Result

Cycles of 11.1 to 12.0 s (pour onset to pour onset, simulated: 11.7, 11.9, 11.1, 11.6, 12.0, 11.2 s), the
rocker tipping at about 2.0 L, a tail strike of 0.78 m/s and a rebound tick 0.3 s later. A minute of the
scripted app run gave pours at 1.2, 13.9, 27.1, 40.2 and 52.8 s on the pond's clock with the first
version of the feed (12.7 to 13.2 s cycles); the jet was then slowed and the inflow retuned.

## Second pass: what a viewer sees and hears (2026-12-14, afternoon)

Second research pass, 2026-12-14. The sections above, from the first pass, built the rocker and the 1D water model. This pass
answers the owner's complaint that it "does not look like it really works": they want to see the tube fill, the water's weight tip it
past the pivot, the water dump, then the knock, and they want the plops to sound real. Searches ran on 2026-12-14. We read pages and
papers as text; we could not watch the videos listed in section 3, so nothing there carries a timestamp.

### Recommendation summary

1. **The sim has the wrong vessel.** It is one long closed-roof tube that fills from the tail, so the water hides inside the bamboo,
   and the first 40 percent of it sits on the tail side, where it holds the tail down. Per our own static sweep the net torque only
   changes sign near 2.0 L of the tube's 2.4 L. A real sozu has a water pocket on the mouth side of the pivot (the spout-side node is
   bored out so water collects there, per the one engineering document we found), holds about 0.6 L, and shows its water level through
   a long open cut. Fix the geometry first; nothing else will make it read as working.
2. **Scale the flow and the volume to the device.** Shisen-do runs at 0.5 to 1.5 L/min with a 75 s cycle at 0.5 L/min, which is about
   0.6 L per tip. Retail kits run 4 to 12 L/min. Ours runs 13.5 L/min and 2.6 L per tip. Keep our 11.6 s cycle for the viewer's patience,
   but drop the inflow to about 3.5 to 4.5 L/min (6e-5 to 7.5e-5 m^3/s) and tip at 0.6 to 0.8 L. That lands inside the retail range and
   makes the stream a thin, believable trickle instead of a pour.
3. **Show what the physics does.** With a septum at the pivot and an open scoop, a 0.6 L pool is 20 to 32 cm long in our 5.6 cm bore and
   its surface rises 4 to 9 cm (table in section 2). That is large enough to see from a garden camera. The tube does not move until the
   water's torque equals the dry holding torque; then it leans slowly, because the net torque starts near zero, and speeds up as the pool
   runs toward the mouth. That slow-then-sudden lean is the cue viewers read as "about to go".
4. **Sound: hybrid, driven by the sim.** Knock: keep our modal synthesis (it scales with impact speed) and tune it against the
   public-domain Shisen-do recording on Wikimedia Commons, which is a better reference than anything CC0 on Freesound. Fill: a thin
   stream into a small pool is Minnaert-bubble territory, so synthesize with `tools/trickle.py`-style bubbles whose rate follows the
   sim's inflow and whose pitch follows the pool depth, over a quiet recorded bed. Dump: a recorded pour (Freesound 508178) gated by
   the sim's `q_out`, plus synthesized plops from the pond ring events. Reasons are in section 4.
5. **Recordings.** Six CC0 previews are in `.scratch/shishi_dl/` (section 5). There is no CC0 recording of a real shishi-odoshi on
   Freesound; the one hit (58569) is CC BY 4.0.

### 1. Real dimensions and mechanics

Primary sources are thin: no peer-reviewed measurement of a shishi-odoshi exists that we could find. The best quantitative source is an
engineering planning document written for a product that controls a Shisen-do-style sozu. Everything else is garden-maker guidance
reached through search summaries (marked "via summary": we saw the summary, not the page).

| Quantity | Value | Source and confidence |
|---|---|---|
| Tube length, Shisen-do | about 1 m ("tube of a full 1 m at Shisen-do class") | [SESSAME / Toyo Technica, "SozeX" planning document, 2003, p. 2](https://www.toppers.jp/docs/education/SozeXPlanning_v4.pdf). Engineering document, not a survey. |
| Tube diameter | about 10 cm; the spout-side node is bored out so water can pool | Same document, p. 5. Putio's pump guide says about 12 cm is typical ([Putio, 2005](https://www.putio.co.jp/putio-ag.jp/pumpdojo/Kouza/KOUZA_C01.html)). |
| Garden-piece sizes | length 45 to 70 cm, diameter 10 to 12 cm (Japanese how-to pages, via summary); a kit guide gives 2 to 4 in diameter, 16 to 28 in long (via summary) | Medium to low; several unnamed pages. |
| Inflow, Shisen-do | 0.5 to 1.5 L/min, set by the stream from Mt. Hiei | SESSAME p. 5. |
| Cycle period | 75 s at 0.5 L/min; the relation to flow is nonlinear | SESSAME p. 5. Wikipedia carries a video of one that "takes one minute to fill" ([Wikipedia](https://en.wikipedia.org/wiki/Shishi-odoshi); the file is [Commons, Shishi odoshi 2017-02-28.webm](https://commons.wikimedia.org/wiki/File:Shishi_odoshi_2017-02-28.webm), CC BY 3.0). |
| Water per tip | about 0.6 L (derived: 0.5 L/min x 75 s / 60) | Our arithmetic from the two figures above; it ignores water that spills early. |
| Retail pumps | 70 GPH (4.4 L/min) for a 12 in model, 185 GPH (11.7 L/min) for a 36 in model; builders use 80 to 120 GPH | Via summary of kit listings; pump flow is also a ceiling, not the real inflow. |
| Pivot position | no number anywhere. Found by trial: hold the tube at its middle between thumb and finger, then drill just above a node; the node should fall in the central third; slightly off the middle so it fills before it tips | Japanese how-to pages and a Western build guide, both via summary. [Toronto demo](https://ugdemos.physics.utoronto.ca/db/demos/shishi-odoshi-a-non-simple-non-harmonic-oscillator): pivot "offset from its center of mass". |
| Rest angle | no number in any source. Photographs of Shisen-do's sozu show the mouth raised roughly 20 to 30 degrees (our reading of [Commons, Shisendo Souzu.jpg](https://commons.wikimedia.org/wiki/File:Shisendo_Souzu.jpg), CC BY-SA 3.0; not measured). | Low. Our 20 degrees is inside the range. |
| Tipping angle | "tips at a fairly shallow angle", no number ([Putio](https://www.putio.co.jp/putio-ag.jp/pumpdojo/Kouza/KOUZA_C01.html)) | Low. |
| Rotation start | begins when the water's torque exceeds the tube's rest-limit torque; water moves inside the tube first and leaves the mouth only after "a certain angle", which gives positive feedback and a fast dump | SESSAME p. 5. This matches our model. |
| Stop and stone | the tail ("tsuka") hits a round sandstone whose contact face is cut on a slant; the pivot frame is cypress | SESSAME p. 5. A contact switch opens at 0.1 mm of lift, so the tail leaves the stone a very small angle before the tube really moves. |
| Spill, rebound, swing speed | not measured anywhere we could reach | Our estimates in section 2. Treat as unverified. |

**Our bamboo values.** Moso culm wall density 500 to 650 kg/m^3 and axial modulus 5 to 25 GPa (average 10.6 GPa) are from the
earlier pass ([PMC4233722](https://pmc.ncbi.nlm.nih.gov/articles/PMC4233722)). They stand.

**The mechanism in one paragraph, from the sources.** A segmented bamboo tube is pivoted off its balance point. Its heavier end
rests on a stone. Water falls into the open, diagonally cut end and collects in a pocket on the spout side. When the water's torque
exceeds the holding torque, the tube starts to turn; the water runs toward the mouth as it tilts, which increases its torque, and it
spills out. The empty tube swings back and the tail strikes the stone ([Wikipedia](https://en.wikipedia.org/wiki/Shishi-odoshi);
[SESSAME](https://www.toppers.jp/docs/education/SozeXPlanning_v4.pdf); [Cerwén 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC6926712),
which describes the mechanism and a "distinct sound" but gives no numbers).

### 2. The mechanics model, and an audit of `src/shishi_sim.rs`

#### The model

Take the pivot as origin, the tube axis tilted `a` above horizontal (mouth up), `s` measured along the axis toward the mouth.

- **Torque balance.** About the pivot, with positive meaning "holds the tail down": `T = m_t g x_t + m_tube g (-x_c) - rho g V x_w`, where
  `x_t` is the tail weight's horizontal arm, `x_c` the tube's own center of mass on the mouth side, and `x_w` the horizontal arm of the
  water's center of mass. Horizontal arms scale with `cos a`, so tilting the tube changes them.
- **The water's center of mass moves as the tube tilts.** The free surface stays horizontal. At rest angle `a` the pool lies against the
  septum and extends up the tube until its surface meets the wall. As `a` falls, the same volume spreads further toward the mouth, so `x_w`
  grows. This is the positive feedback.
- **Tipping condition.** The stone's reaction goes to zero when `rho g V x_w(V, a_rest) = T_dry`. The tube is then free. Before this the
  tube is static; after it, net torque rises from zero.
- **Static numbers we computed** (scratch script, not kept; exact circular-segment slices, pocket from a septum at s = 0.03 m to the mouth
  at 0.55 m, rest angle 20 degrees; torque is `rho g V x_w`):

| Water | 9 cm bore (Shisen-do class) | 5.6 cm bore (ours) |
|---|---|---|
| 0.2 L | arm 7.4 cm, pool 13 cm long, level 1.4 cm, 0.14 N m | arm 7.7 cm, pool 16 cm, level 3.8 cm, 0.15 N m |
| 0.4 L | 8.6 cm, 18 cm, 3.0 cm, 0.34 N m | 11.0 cm, 24 cm, 6.6 cm, 0.43 N m |
| 0.6 L | 9.6 cm, 22 cm, 4.2 cm, 0.56 N m | 14.6 cm, 32 cm, 9.4 cm, 0.86 N m |
| 0.8 L | 10.5 cm, 25 cm, 5.3 cm, 0.83 N m | 18.3 cm, 40 cm, 12.1 cm, 1.44 N m |
| 1.0 L | 11.6 cm, 28 cm, 6.4 cm, 1.14 N m | 22.1 cm, 48 cm, 14.9 cm, 2.17 N m |

  The torque range of 0.5 to 0.9 N m at 0.6 L is what the tail has to supply as a holding margin: about 0.5 kg at 10 to 18 cm beyond
  the pivot, minus the tube's own mouth-heavy moment. At 30 degrees the numbers are 10 to 15 percent lower.
- **Spill through an inclined open end.** Once the pool reaches the lip the outflow is a free overfall: `Q = Cd (2/3) sqrt(2g) b h^1.5` over
  a rectangular lip of width `b`, or the circular-section integral our code uses. A pool of 4 cm head over an 8 cm opening gives about
  1 L/s with `Cd = 0.6`, so 0.6 L leaves in 0.5 to 1 s, as soon as the mouth is below the pool. Brink depth in a circular free overfall
  is about 0.75 of critical depth ([Kouchakzadeh et al.](https://www.tandfonline.com/doi/abs/10.4296/cwrj111), via summary). Our
  rough swing-down time, from net torque near 1 N m on an inertia of 0.06 to 0.1 kg m^2 over 50 degrees, is 0.4 to 1 s. Unverified.
- **Swing back.** After the dump the tail's weight is the only torque (less friction), so the tube falls back like a physical pendulum
  with a high initial acceleration and meets the stone at roughly the tail's `omega x arm`. Rebound is small. We have no measured
  coefficient of restitution; the sim's 0.25 is a tuned value.

#### The audit (line numbers are in `src/shishi_sim.rs`)

**Right**

- A rigid rocker with the water as a mass distribution: gravity on the uniform tube and tail (448), on each water cell with the wet
  area's centroid below the axis (449-455), and `-w dI/dt` for water moving along the tube (457-464). The sign convention is correct:
  tail weight at negative `s` adds hold-down torque, tube mass on the mouth side subtracts it.
- Positive feedback is present, because water runs along the tube toward the lip as the rocker turns and the weir only opens past the
  crest (405-408). This matches the SESSAME description of exit "after a certain angle".
- Stone and stop impacts with restitution (469-484, 76-77), mass balance (test, 621), and a free overfall at the lip (405-413).
- The jet only enters while the opening is under it (212-232), so a tipped tube lets the stream fall into the pond.

**Wrong or missing**

1. **No septum; the whole tube is one bucket that fills from the tail.** Water cells run from -0.32 to +0.678 m (44-45) in one sealed
   chamber. At a 20 degree rest angle the water first pools at the closed tail, which is on the stabilizing side (the sign at 454).
   It cannot tip the rocker until the pool has climbed far up the mouth side. The earlier note's static sweep puts the sign change near
   2.0 L of 2.4 L. The real sozu's pool sits on the mouth side from the first drop. This is the root cause of "it does not look like it
   works".
2. **The roof hides the water.** The tube is closed on top up to `S_OPEN = 0.562` (47), so a viewer sees only the last 6 cm of
   a tube that is 83 percent full of invisible water. The Preissmann slot (56-59) exists only because that sealed tube becomes
   pressurized; a real open scoop never does.
3. **Inflow and volume are an order of magnitude high.** `Q_IN = 2.25e-4 m^3/s` (81) is 13.5 L/min, 9 to 27 times Shisen-do's
   0.5 to 1.5 L/min, and about 3 times the 4.4 L/min of a small retail kit. The 2.6 L poured each 11.6 s cycle is four times the
   0.6 L a real tipping needs.
4. **The tail weight is a crutch.** A 0.9 kg weight at 0.30 m (71-72) is there to outweigh a 2 L tipping load. At 0.6 L the needed
   holding margin is 0.5 to 0.9 N m, so it falls to about 0.5 kg or less; the dry rocker should sit on the stone with a margin of
   roughly that torque, and no more.
5. **Venting.** With a sealed roof, a 5.6 cm tube draining through its own mouth should glug as air enters. The model has no air phase.
   The open scoop removes the issue; it is not a reason to keep the roof.
6. **The spill is fine, the film is not.** `LIP_CREST` 3 mm and `CD` 0.9 (61, 63) are tuned to keep a film from leaking before the tip.
   A real lip wets and drips. Not worth modeling beyond a few drops.
7. **Inflow wobble of 13 percent (196-198)** is a tuning aid; real inflow from a kakehi is steady to a few percent. Keep a smaller wobble,
   about 3 percent, so the cycle does not lock to the second.
8. **Angles.** `REST` 20 and `TIPPED` -32 degrees (51-52) are within what photographs suggest; no source gives numbers, so they stay.

#### What this implies for the build (the lead decides)

- Add a septum at `s_n` about +0.03 m, make cells run from `s_n` to the lip, and make the tail a dry, solid weight. The pool then
  starts on the mouth side.
- Open the roof over the pool's length (from `s_n` to the lip, or a long slanted scoop starting 0.3 to 0.45 m before the lip) so the
  level is drawn in the mesh. `tools/blender/shishiodoshi.py` line 83 builds the tube with `slant=1.6`; extend the cut.
- Retune `Q_IN` to 6e-5 to 7.5e-5 m^3/s and tail weight until the tip comes at 0.6 to 0.8 L with an 11 to 12 s cycle. Rerun the
  existing test for cycle bounds (615) and for no leak while filling (593).
- Add a check: the water's torque at tip, divided by `rho g V`, gives an arm of 10 to 15 cm for our bore.

### 3. What a viewer must see

Derived from the mechanism, not from frame-by-frame video analysis. We could not watch any clip. The list below is what the physics and
the sources imply must be visible, in order:

1. **A thin stream** from the kakehi spout running a few centimeters into the open mouth, entering the pool, with a small ring on the
   pool's surface where it lands.
2. **The pool's level rising** against the septum, with a surface that stays horizontal while the tube is still. Pool length of 20 to 32 cm
   in our tube, level up 4 to 9 cm (table above).
3. **A pause, then a slow lean** of a few degrees over perhaps 1 to 2 s as the stone's reaction goes to zero. The Wikipedia
   caption says one takes about a minute to fill, and a blog summary says it "fills slowly and just as slowly starts to teeter" (via
   summary of [Asia Society](https://www.asiasociety.org/blog/asia/photo-day-shishi-odoshi-or-scare-deer)).
4. **The pool sliding toward the lip** as the tube tilts, and the stream missing the mouth and falling on the back of the tube or
   the pond.
5. **A sheet of water over the lip**, thick at first and thinning, for about a second; splash and rings on the pond or basin where it lands.
6. **The swing back** at speed, then the knock and a tick, and the tube coming to rest with a few drops still falling.

Reference clips to scrub (titles, lengths and uploaders from YouTube search; **contents unverified**):

| What it likely shows | Link | Length |
|---|---|---|
| Shisen-do sozu, several short clips | [HzF5JzO6BNs](https://www.youtube.com/watch?v=HzF5JzO6BNs), [HRWgXgleO2A](https://www.youtube.com/watch?v=HRWgXgleO2A), [AJENZr0-pDc](https://www.youtube.com/watch?v=AJENZr0-pDc), [Rr0-pI23ams](https://www.youtube.com/watch?v=Rr0-pI23ams), [yp0L_Bc75wU](https://www.youtube.com/watch?v=yp0L_Bc75wU) | 9 to 29 s |
| Sozu with its sound, Tokyo garden (title: "Sozu Sound and Goldfish") | [_WnFPntqaqc](https://www.youtube.com/watch?v=_WnFPntqaqc) | 0:53 |
| A 2005 sozu, Japan | [0BIZS-Ijwnc](https://www.youtube.com/watch?v=0BIZS-Ijwnc) | 0:09 |
| Meijer Gardens, Michigan | [tqROarIgKns](https://www.youtube.com/watch?v=tqROarIgKns) | 0:34 |
| Builds that open the tube (interior and node placement) | [Hxw_nFvi7ns](https://www.youtube.com/watch?v=Hxw_nFvi7ns) (5:46), [IY-H9EPiY7Y](https://www.youtube.com/watch?v=IY-H9EPiY7Y) (7:50) | |
| Backyard kit at work (a long cycle at a retail flow) | [xjuFXlFI2PA](https://www.youtube.com/watch?v=xjuFXlFI2PA) | 2:26 |

A caution on stock imagery: the "Kill Bill" scene clip is a movie set piece; its timing is cut.

### 4. Sound

**Knock (bamboo on stone).** Our modal model in `tools/shishiodoshi.py` already has the air column (odd harmonics of
`f = (2k - 1) c / (4 (L + 0.61 a))`: 89.6, 269, 448, 628 Hz), free-free bending at 345 Hz with overtone ratios 1 : 2.76 : 5.40 : 8.93, and a
wall ring near 1.2 kHz. Contact time of 0.2 to 1 ms excites up to a few kilohertz; the long tube is damped by lashing and the stone,
so the ring decays in 0.2 to 0.5 s. Reference recording: the Shisen-do sozu on Commons,
[Shishiodoshi-LS100103.ogg](https://commons.wikimedia.org/wiki/File:Shishiodoshi-LS100103.ogg), **public domain**, by Fg2, recorded
2008-12-26 at Shisen-do, 392 KB. We did not download it (the brief limited downloads to Freesound CC0). It is the only real recording
we found with a clear license; measure its partials and move our `modes()` to match. The Freesound "Bamboo Knock" (588244) is, per its
author, a synthesized effect, so it is no reference. Recommendation: keep synthesis, tune to the real clip.
*Not found anywhere*: a published spectrum of a shishi-odoshi knock. Iwase compared FFT spectra of shishi-odoshi with the koto and the
nightingale floor (cited in [the suikinkutsu paper, arXiv 2610.11219](https://arxiv.org/pdf/2610.11219)); we could not reach his
results.

**Filling (the rising pitch).** The air above the rising water resonates as a quarter-wave pipe, `f = c / (4 (L + 0.61 a))`, `c = 343 m/s`:

| Air column L | Frequency (a = 4.5 cm) | Frequency (a = 2.8 cm) |
|---|---|---|
| 0.88 m | 94 Hz | 96 Hz |
| 0.60 m | 137 Hz | 139 Hz |
| 0.40 m | 201 Hz | 206 Hz |
| 0.30 m | 262 Hz | 270 Hz |
| 0.20 m | 377 Hz | 395 Hz |
| 0.15 m | 483 Hz | 513 Hz |
| 0.10 m | 673 Hz | 732 Hz |

  In our current sealed tube a fill to 83 percent would sweep from about 95 Hz to over 450 Hz across 11 s, an unmistakable whistle that a real
  open scoop would not make. In a real pocket that is open on top and 0.2 to 0.3 m long, the "column" is poorly closed and
  radiates weakly; the audible part is the trickle noise, not a clean sweep. Our check on the two CC0 bucket recordings gave a loud noise floor
  and only a weak drift: in 384181 the strongest peak moved from about 425 Hz to about 650 Hz over 5 to 17 s (coarse peak tracking, 0.25 s
  windows), while in 657175 it did not track. So the sweep is real in physics and faint in practice. Recommendation: add it as a
  slow band-pass sweep on the trickle bed, 4 to 5 dB above the bed, linked to the pool depth.

**Stream into water (bubbles).** Minnaert's formula `f0 = 3.26 / R` Hz (R in meters) gives 3.26 kHz for a 1 mm bubble, 1.09 kHz for 3 mm,
652 Hz for 5 mm and 407 Hz for 8 mm. [van den Doel 2005](https://repository.gatech.edu/entities/publication/dcc121b6-5fdb-42db-b758-971522f01c70)
builds liquid sounds from many such bubbles, each a decaying sinusoid whose pitch rises as it decays; a user study settled on a rise factor near
0.1 (from the [UNC report](https://techreports.cs.unc.edu/papers/09-012.pdf) that cites it; we did not read the original).
[Moss et al. 2010, "Sounding Liquids"](https://gamma.cs.unc.edu/SoundingLiquids/soundingliquids.pdf) ties bubble creation to fluid-simulation
events, with up to 1,530 bubbles per frame, and adds non-spherical modes. [Langlois, Zheng and James 2016](https://research.cs.cornell.edu/Sound/bubbles/)
use a power-law bubble population and a capacitance model that shifts the frequency of bubbles near a surface or wall, which is what a
2 to 8 mm bubble in a 9 cm pool experiences. We already have this in `tools/trickle.py` (pass 6). Adopted: bubble rate from the sim's
`q_in`; radius spread 1.5 to 5 mm; a mild upward shift as the pool deepens. Rejected for now: the full Langlois capacitance solve, which
needs a bubble mesh we do not have.

**Dump splash.** About 0.6 L over about 1 s into the pond: a bubble burst (radii 2 to 8 mm, so 0.4 to 1.6 kHz, denser than the trickle) over band-limited
splash noise; the existing `pour()` already has this shape.

**Per-layer recommendation**

| Layer | Approach | Why |
|---|---|---|
| Knock | Synthesis, tuned to the public-domain Shisen-do clip | Scales with impact speed; no CC0 recording exists |
| Fill trickle and plops | Hybrid: sim-driven Minnaert bubbles over a quiet recorded bed | Bubble events must sync to the stream and pool; the bed supplies the room tone our synth lacks |
| Fill pitch sweep | Synthesis: band-pass sweep from quarter-wave, small gain | Weak in real recordings; physics supplies a cue the owner can hear rise |
| Dump | Recording (508178, gated by `q_out`) plus synthesized plops | Pours have dense broadband structure that bubble synthesis alone renders "tin canny" |
| Pond splash and rings | Existing ring events plus 380037-style plops | Already driven by `src/ripple.rs` events |

### 5. CC0 recordings

All URLs are Freesound sound pages. Licenses were read from each page (CC0 1.0). Downloaded previews are in
`C:\Users\mathisto\projects\rill\.scratch\shishi_dl\` as `fs_<id>_hq.ogg`; they are high-quality previews (lossy, the 48 kHz source decoded),
not the originals. Peak levels are from our decode; durations are the page's.

| Id | Page | Author | Length | What it contains | File and size |
|---|---|---|---|---|---|
| 588244 | [Bamboo Knock](https://freesound.org/people/Romeo_Kaleikau/sounds/588244/) | Romeo_Kaleikau | 2.99 s | "Synthesized" bamboo knock with reverb; decays about 10 dB per 100 ms; peaks near 254, 309, 438, 526 Hz | `fs_588244_hq.ogg`, 60,338 B |
| 657175 | [Filling Bucket - Drops of Water](https://freesound.org/people/levi_cunha/sounds/657175/) | levi_cunha | 67.8 s | Tap filling a bucket (about 28 s), then drips at the end; mono | `fs_657175_hq.ogg`, 735,464 B |
| 384181 | [Filling bucket with water](https://freesound.org/people/XiiiSamples/sounds/384181/) | XiiiSamples | 22.1 s | Bathroom bucket fill, Zoom H1, 96 kHz source; strongest peak drifts 425 to 650 Hz | `fs_384181_hq.ogg`, 569,006 B |
| 863058 | [Fountain Splashing into the Basin](https://freesound.org/people/bassimat/sounds/863058/) | bassimat | 44.0 s | Water falling into a stone basin, rhythmic splashes and small ripples | `fs_863058_hq.ogg`, 2,243,271 B |
| 380037 | [water drip and plop](https://freesound.org/people/3dm0nd_M/sounds/380037/) | 3dm0nd_M | 39.0 s | Isolated drips and plops into water, stereo, quiet (peak -18 dBFS) | `fs_380037_hq.ogg`, 840,806 B |
| 508178 | [Water Pouring Out of Bucket](https://freesound.org/people/Breviceps/sounds/508178/) | Breviceps | 12.5 s | A bucket poured out, phone mic, peak -1.6 dBFS; candidate for the dump | `fs_508178_hq.ogg`, 435,336 B |

Other CC0 candidates, not downloaded:

| Id | Page | Author | Length | Note |
|---|---|---|---|---|
| 107226 | [water spout, Japanese garden](https://freesound.org/people/keithpeter/sounds/107226/) | keithpeter | 56.0 s | A real Japanese-garden spout and trickle, with a kitchen extractor fan behind it; wind noise |
| 119938 | [Water Dripping on Water](https://freesound.org/people/ftpalad/sounds/119938/) | ftpalad | 24-bit | A faucet dripping into a pool |
| 683780 | [Water Dripping (off mic)](https://freesound.org/people/Elements-Library/sounds/683780/) | Elements-Library | 17.6 s | Rode NT1, 48 kHz, mono |
| 427391 | [Pouring Water (Long)](https://freesound.org/people/zembacraftworks/sounds/427391/) | zembacraftworks | 10.3 s | Pour into a bucket |
| 683330 | [small water fountain 2](https://freesound.org/people/Juno24/sounds/683330/) | Juno24 | | Small fountain over stone |

Not CC0, listed so no one looks again:

| Id | Page | License | Note |
|---|---|---|---|
| 58569 | [deerchaser.mp3](https://freesound.org/people/morgantj/sounds/58569/) | CC BY 4.0 (attribution needed) | 17.0 s, the only Freesound hit for "shishi odoshi" |
| Commons | [Shishiodoshi-LS100103.ogg](https://commons.wikimedia.org/wiki/File:Shishiodoshi-LS100103.ogg) | Public domain | Real sozu at Shisen-do, 2008-12-26; not downloaded, see section 4 |

Handling: files are untrusted data. We decoded them only with `ffmpeg` to raw PCM outside that folder and ran analysis scripts from the
session scratchpad, not from the download folder. Nothing in the folder was executed.

### Open items

- Confirm the pocket-side geometry against photographs ([scheme](https://commons.wikimedia.org/wiki/File:Shishi-odoshi_scheme.jpg), CC BY-SA 3.0, and the
  Shisen-do photo). Our reading rests on the SESSAME text and the Wikipedia description; we have not looked at the images.
- Pull the public-domain Shisen-do clip, measure its partials and decay, and set `modes()` to match.
- Watch the clips in section 3 and write down real timings: lean duration, dump duration, rebound count.
- Measured swing speed and spill are still our estimates.

## What we built (2026-12-14, evening)

**The rocker.** Rebuilt to the real design (`tools/blender/shishiodoshi.py`, `src/shishi_sim.rs`):
- a 90 mm tube with a 74 mm bore and a septum 8 cm ahead of the pivot
- a scoop cut on a 4.4-bore slant, open from 0.337 to 0.663 m along the tube
- 70 ml/s of inflow

It fills for about 13 s, tips at 0.86 to 0.92 l, pours at up to 1.9 l/s and knocks at 1.24 m/s. The rebound tick at
0.29 m/s is no longer counted as a knock (`KNOCK_MIN` 0.5 m/s). `cargo test --release print_cycle -- --ignored
--nocapture` prints the timeline.

**What you see** (`src/shishi.rs`):
- The pool in the bore is a mesh rebuilt each frame from the sim's depth at every cell, parented to the rocker. A
  tinted, blended material lets the bamboo show through. The transmissive material turned the thin sheet into a
  white mottle.
- The jet and the pour are tube meshes rebuilt each frame. The jet follows the spout's ballistic path into the water
  or the pond, with a small varicose ripple. The pour leaves the lip as a sheet as wide as the water there and
  narrows to a round stream within a few centimeters.
- Droplets (at most 64) splash where water lands and ring the pond.

**What you hear:**
- The spout's stream is a loop cut from levi_cunha 657175. It plays where the jet lands and runs through a bell
  filter at the quarter-wave pitch of the air above the water, `c / 4 (L + 0.61 r)`, which climbs as the tube fills.
- The dump is the first gush of Breviceps 508178.
- Drips are single drips from the end of 657175, played where droplets land.
- `tools/shishi_sounds.py` cuts all of them.

At camera 9, `tools/mix.py` puts the dump 4 dB under the knock and the stream 11 dB under.

**Not yet done:** tuning the knock against the public-domain Shisen-do recording on Wikimedia Commons, which we have
not fetched.
