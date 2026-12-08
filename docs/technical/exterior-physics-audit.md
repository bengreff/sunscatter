# Exterior physics audit (2026-12-07)

**Status: design** (FLIGHT, [brief-flight.md](../plans/brief-flight.md)). What the physics outside the craft's interior does today, how faithful it is, its bugs, and what a small launcher's flight from the pad to orbit (Falcon 1 by Friday, [week-2026-12-07.md](../plans/week-2026-12-07.md)) needs from it. The owner (interview 2026-12-07, section H): "real collisions, bug-free decouplings, part destruction and heating... the exterior physics including THE ENTIRE SOLAR SYSTEM as well as part collision, is probably 50%".

Read at 94bd229: `crates/sim/src/{world, body, gravity, light, aero, thermal, contact, proximity, rigid, vessel, systems/{structure, failure, mechanisms}}`, the system docs ([motion](../systems/motion.md), [structure](../systems/structure.md), [aero-thermal](../systems/aero-thermal.md), [failures](../systems/failures.md)), [proximity.md](proximity.md), [joint-loads.md](joint-loads.md), [failure-modes.md](failure-modes.md), [review-2026-10-31.md](review-2026-10-31.md) and the [fidelity review](../archive/research/fidelity-review-2026-10-29.md). Baseline: `cargo test -p sim` green at 94bd229 (measured); no `TODO`/`FIXME` in `sim`; the ignored tests are timing, hand-run diagnostics and warp-invariance.md's D1-D3. Reproductions: `crates/sim/tests/exterior_audit.rs`.

Sizes: **S** under a day, **M** one to three days, **L** a week or more. Ranks: **A** stops Friday's flight or falsifies it, **B** wrong numbers or outcomes in it or in the next flights, **C** later.

## 1. Verdict: the gaps, ranked

The environment (gravity, the ephemeris, frames, the atmosphere, aero and heating by regime) is the strongest part of the sim and needs nothing for Friday. What stops a new-model craft from flying is the join between the craft model and flight: no bridge, no separation by components, a decoupling bug, and no pad for a build.

| # | Gap | System | Rank | Size | Who, when |
|---|---|---|---|---|---|
| 1 | **No bridge**: a `craft_model::Built` cannot become a vessel (no adapter to `craft::CraftDef`, no id the registry resolves, so no split, save or reload of a build). **Closed as a skeleton** (fa15fec, `craft::from_model`): dry and unpowered until gap 5. | decoupling, all | A | M | FLIGHT, tonight |
| 2 | **Separation is a number, not components**: a joint's `Separation { impulse }` is a fixed N·s pushed along the joint normal as a velocity change at the tick's end. No stored energy, no tip-off (the push gives no angular impulse even off the centre of mass), no stroke, no failed release (a hang-up), and the cut ports of the new model are not cut. **Mostly closed** (step 3): releases and pushers as components, the push from stored energy by the pieces' masses, tip-off, a failed release holds, the cut is exactly the joint's port links and load path; left: gas pushers from the fluid network, a hang-up's load, venting cut lines (ruling 23), the stroke. | decoupling | A | M | FLIGHT, tonight |
| 3 | **E1: split pieces pass through each other while parting** (reproduced: `a_booster_closing_after_separation_hits_the_upper_stage`, ignored). A split's pieces skip all contact with each other until their hulls no longer touch (`vessel::bubble`, `clear_of`). The second stage's bell starts inside the interstage (the hulls are solid unions of primitives), so a booster closing at 3.5 m/s after separation went through the Falcon 9's upper stage and ended 8 m ahead of it, untouched. Falcon 1 Flight 3's recontact cannot happen; a late or early staging is free. Fix: exempt only the part pairs that overlapped at the split, until each pair is clear. **Fixed** (step 4: `proximity::overlapping_parts`, the reproduction now passes). | contact | A | S-M | FLIGHT, after the bridge |
| 4 | **The pad for a build**: the old craft carry the pad as parts (`pad.` mount, `HoldDown` joint, `Function::Pad`, clamps released by command); a build has none, and the game's only site is near LC-39A (`game::state::PAD_LAT`). Omelek is under the maps' resolution: its solid surface there is the solid sea at 0 m (terrain −125 m, measured by `omelek_on_todays_terrain`), which is fine for a pad entry (answer 78). Needs a pad part or a world-side pad (craft-data-model.md §5.5, G7) with hold-down joints, and Omelek as a site. **Closed as a skeleton** (`from_model::with_pad`, `model-<name>+pad=<part>/<surface>`): four posts under the held ring on a `HoldDown` joint; the generic launcher stands at Omelek, its clamps release, the mount stays with the ground. Left: the pad as the craft model's own procedural ground part (ruling 24), umbilicals (G7), Omelek as a named site in the game. | launch site | A | M | FLIGHT or a successor, by Wednesday |
| 5 | **Propellant and thrust on a build**: the bridge's vessel is dry and has no engine until NETWORKS' fluid state and engine boundary land. Mass properties must then follow the networks' tank contents (today's `MassModel::with_slugs` path) and thrust must enter as an engine force at its mount. **Begun** (FLIGHT-3, `craft::interior`): a build's fluids step on `net::fluid` each live tick, its engines thrust at their mounts, its mass properties and joint loads carry its contents; CORE's fixture burns 20 s in orbit with Δv = the rocket equation's to 3e-6. Left: the catalogue's engines in `net::fluid` (NETWORKS), power and data, the readouts and stage estimate for the guidance. | bridge, motion | A | M | NETWORKS + FLIGHT, Tuesday-Wednesday |
| 6 | **Fairing separation**: the halves separate along a seam and rotate about hinges (Falcon 1's clamshell); today a split pushes along one joint normal with no hinge, and a tree joint per half. The seam joining two halves that each sit on the adapter closes a loop, which today's tree structure cannot fly: the bridge leaves it out (`from_model::loops`), so a fairing whose release is on its seam (PARTS's) cannot separate. Needs loop joints as ties that hold pieces together until their releases fire, a hinge (an articulated mount) and a lateral push from the seam pushers' energy. **Closed for the ties** (FLIGHT-2): a loop's joint flies as a tie (`JointDef::tie`: no load, its two parts one piece until its releases fire, its pushers' push at the split that parts its sides). With a release at each half's base (added in the test: the catalogue's half has its release on the seam only, so a bolted base cannot let go), the halves part at √(2E/μ) (400 J: 8.22 m/s for 24.6 and 22.8 kg) and clear the stage in 0.5 s, never touching again (`a_fairings_seam_holds_the_halves_until_its_release_fires`). Left: the hinge (the halves' rotation about the base; needs a constraint between two vessels, not cheap), a half-shell primitive (each half's solids are the whole fairing's, PARTS), the base's release in the catalogue (PARTS). | decoupling | B | S-M | FLIGHT, after gap 2 |
| 7 | **Craft-wide exterior constants** (D125): the impact limit (8 m/s), the contact springs, `cd0` (coasts' drag area), skin roughness and the thermal grid's interior constants are one value per craft (`CraftFile`), not each part's. A build must take them from its parts' types and materials. **Begun** (FLIGHT-2): a build part's interior specific heat and interior temperature limit are its wall's material's (the skin its shape gave it, as the catalog's parts take theirs). Left: the impact limit (needs a per-part impact law), the contact springs, `cd0`, roughness, the interior grid's size and conduction. | contact, aero, thermal | B | M | FLIGHT, this week (the bridge fills the rest as marked defaults, E) |
| 8 | **Breakup is part-clean, not fragments** (D135, craft-data-model.md §11): a part over its temperature limit (one skin cell over its material's limit is enough) leaves whole as a wreck; a torn joint takes its subtree intact; bursts have energy but no fragments; melt has no progressive mass loss. Ruling 35's fragments by mode and stored energy are not built. | breakup | B | L | later in the week or after |
| 9 | **Two structural failure laws**: the old `Part::max_load` (Newtonian pressure on a part's cells over a placeholder force) beside the joint-load check (`systems::structure`, exact for the rigid tree). One owner per rule (rule 5): the bridge sets `max_load` infinite so only the joints judge a build. | breakup | B | S | FLIGHT, in the bridge |
| 10 | **Planet infrared and albedo** are absent: every skin radiates to 2.725 K, also on the pad and in the lower atmosphere (`vessel::aerothermal::SINK_K`); grey skins (absorptivity = emissivity). In LEO Earth's IR and albedo are about a third to a half of the direct sunlight's input (guessed), so orbit temperatures (batteries, propellant, boil-off) run cold. | radiation | B | S-M | after Friday |
| 11 | **Debris lumps** (D121): a spent stage is a full vessel until the debris rule deletes it 10 km from every controllable craft (D083); no lump, no ground impact record. | breakup | C | M | after Friday |
| 12 | **The upper atmosphere's variability**: US76 is one static profile; no solar-activity or day-night density (NRLMSISE-00 or JB2008). Drag at 330 km can differ by several times with the solar cycle: orbit lifetimes, not Friday's pass bands. | atmosphere | C | M | later |
| 13 | **No wind** (weather frozen, D113): angle of attack comes only from steering; the max-Q design case (a gust) never happens (fidelity review #4). | atmosphere | C | M | later |
| 14 | **Earth's rotation from TDB, not UT1, and no nutation** (`data/bodies/earth/body.ron`: IAU 2015, pole precession only): ground positions drift against the stars by ΔT's growth since 2000 (about 5 s of rotation, ~2 km at the equator, derived) and nutation (~17″, ~500 m, derived). Internally consistent, so no orbit or pass band moves; matters only for matching real ground tracks to the minute. | Earth rotation | C | S | later |
| 15 | **Coasting craft pass through each other** without a live controllable craft near (proximity.md's limits); live ticks see no air above the atmosphere's `top` (150 km on Earth; drag there ~1e-5 m/s² on a small stage, derived). | contact, atmosphere | C | M, S | later |
| 16 | **Radiation dose and upsets** (D116, open question 1): nothing. | radiation | C | M | after the first flights |

## 2. Each system

### 2.1 Gravity, the ephemeris, frames and precision: the whole Solar System

- **Today:** 44 bodies on JPL DE440 paths fitted offline (`ephem-tool`), moon systems in barycentre frames, golden tests on two architectures. Gravity sums every counted source with no reference body (rule 1); clusters close a moon system to its barycentre's point mass where its quadrupole error is under a hundredth of the cutoff (`world.rs`). Earth's field is GGM05C to degree 30 (D090), the Sun's 1PN term acts on vessels, other bodies carry J2 or fields of their own. Positions are f64 in a frame tree; precise differences go through the lowest common ancestor (rule 3).
- **Fidelity:** at or past what a launcher needs. Invariance, chunked-equals-single-pass and same-bits tests hold (motion.md).
- **Bugs:** none found. warp-invariance.md's D1-D3 are about inputs per frame, not the force model.
- **Falcon 1 needs:** nothing new.
- **Gaps:** none for Friday. D121's scale target and a hashed live flight in CI are motion's, not the environment's.

### 2.2 Earth's rotation, the launch site, terrain

- **Today:** an IAU rotation model per body (pole precession and librations, prime meridian linear in TDB); terrain from committed heightmaps plus procedural detail, physical (what is drawn is what is touched); oceans solid at sea level (D037); one launch site, near LC-39A, in the game (`game::state`).
- **Fidelity:** Earth's orientation is the IAU's, consistent but not UT1 (gap 14). Sea level is the ellipsoid, not the geoid (tens of metres; harmless for a pad).
- **Falcon 1 needs:** Omelek (9.048° N, 167.743° E) as a pad entry (answer 78). Measured: the solid surface there is the sea's at 0 m. A pad on it stands, but the pad itself and its hold-down are missing for a build (gap 4).

### 2.3 The atmosphere and aero by regime

- **Today:** US76 to 1,000 km as a table, the atmosphere co-rotating with the body (`v_air = v_body + ω × r`, no wind); per-cell aero on the craft's own surface: modified Newtonian with real-gas Cp,max, slender-body and fin lift, transonic wave drag from the area distribution, boundary-layer friction with transition, base drag, rarefied bridging to free-molecular; lattice fins; the shock layer and blackout. One bake per design (exposure per flow direction).
- **Fidelity:** good for an ascent through every regime. The per-part split of the air's force for the joint loads is an approximation (joint-loads.md): the totals are exact, the distribution is not.
- **Falcon 1 needs:** the bake on a build's cells: the bridge feeds today's mesh and cells, so nothing new. Plumes do not change the base flow (no supersonic retropropulsion, not needed for an ascent).
- **Gaps:** 12, 13, 15.

### 2.4 Heating

- **Today:** convective heating per cell (stagnation by Sutton-Graves and Tauber-Sutton radiative, acreage by each cell's laminar or turbulent layer, hot-wall correction so a wall above recovery is cooled), sunlight with self-shadowing, an implicit thermal network of skin cells and interior nodes; coasts on a lattice with orbit-averaged sunlight; landed vessels keep their temperatures.
- **Fidelity:** good for an ascent and an entry. Skins come from each primitive's material and thickness, which the new shape builders already set (`craft_model::shape`).
- **Bugs:** none found. Engine heat to the nozzle uses the old whole-craft engine lump (review finding 3): a build has no lump until the engine boundary lands.
- **Gaps:** 10 (sink at 2.7 K everywhere), ablation not run (D125; needed for entries, not for Falcon 1).

### 2.5 Contact and collisions

- **Today:** ground contact by spring-dampers at contact points (feet with crush cores, hull points on the convex hull), friction, impacts per point destroying the part hit, rest into `Landed`. Craft to craft in the 10 km bubble: exact signed distances to each craft's union of convex primitives, sampled points both ways, equal and opposite forces, impacts that break parts, substeps of 2 ms, conservation tested to 1e-12.
- **Part to part within one craft:** none: the craft is rigid (D103) and its parts never touch each other until a split.
- **Recontact after separation:** the split's pieces were exempt from all contact with each other until clear (`clear_of`): the bug E1 (gap 3). Fixed: only the part pairs that overlapped at the split are exempt ([proximity.md](proximity.md)).
- **Fidelity:** the force law's constants are placeholders from the wanted behaviour, not materials (proximity.md); the impact limit and springs are per craft (gap 7). Thin parts tunnel at speed; edge-on-edge misses between sample points.
- **Falcon 1 needs:** the stages to part cleanly and recontact when they truly meet (Flight 3, answer 75); standing on its pad.

### 2.6 Decoupling and separation

- **Today:** a command (`ShipCommand::Separate`) or a broken joint marks parts in a `Breakup`; the vessel stops at that tick's end; `Vessel::split` makes pieces (the connected groups once the cut joints go), each a craft of its own (`base#parts`, rebuilt from the registry), keeping body axes, attitude and spin, with every field of the vessel carried by a named rule; momentum and angular momentum conserved (tested). The separation system's fixed impulse is then pushed along the joint normal, equal and opposite (`split::push_apart`). Plumbing lines across the cut are dropped with the piece's subset (no venting).
- **Bugs:** E1 (gap 3, fixed). The push gave no angular impulse (fixed in step 3: tip-off). A joint closing a loop (a fairing's seam) could not be flown (gap 6: now a tie).
- **Falcon 1 needs:** stage separation and fairing separation by components (ruling 22): a release that cuts the joint's port links and load path, a pusher whose stored energy sets the velocity, and a failed release that holds. Gaps 2, 6.

### 2.7 Breakup and part destruction

- **Today:** triggers at each live tick's end: temperature (a skin cell over its material's limit, an interior node over its part's), impact per contact point, the old placeholder `max_load` on a part's cells, the joint loads' snap (exact rigid-body loads, ring line loads against ultimate and buckling, strength falling with temperature), time at temperature and vibration damage, bursts with blast cascades. Each destroyed part leaves as a wreck; torn parts leave with their subtree.
- **Fidelity:** physical triggers are real; outcomes are part-clean (gap 8). Random failures stay off for Falcon 1 (answer 81); the physical triggers stay on.
- **Falcon 1 needs:** joint capacities from the build's walls (the bridge derives them from wall thickness and material ultimate) and nothing tearing on a nominal ascent.

### 2.8 The radiation environment

- **Today:** star flux with eclipses by body spheres, used by heating and the power arrays; radiation pressure in coasts (limbo).
- **Missing:** planetary IR and albedo on craft (gap 10), dose and upsets (gap 16), the trapped belts and solar particle events.
- **Falcon 1 needs:** nothing for Friday.

## 3. Reproductions

| Test (`tests/exterior_audit.rs`) | Shows | Result at 94bd229 |
|---|---|---|
| `a_booster_closing_after_separation_hits_the_upper_stage` | gap 3 (E1) | **failed** at 94bd229: the Falcon 9's booster, closing at 3.5 m/s after stage separation, ended with its centre of mass 8.0 m ahead of the upper stage's after 10 s, never touching. Passes since the fix (step 4). |
| `omelek_on_todays_terrain` | gap 4's site | passes: solid surface 0.00 m (the sea), terrain −124.64 m |
