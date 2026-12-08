# The cut-over: deleting the old craft model

**Status: plan and live ledger** (FOUNDATION, from 2026-12-07 night). D147 (the owner, 2026-12-07 21:30): "Delete the old model fully. Falcon 9 and dragon should only be built using the game's actual FROM SCRATCH procedural part generators." The old model is **deleted, not migrated**. Falcon 9, Dragon and the old small rocket go with it, and come back only as craft files on the procedural catalogue (`data/craft_model/`, D137).

This file is the plan of that cut-over and its ledger: every old module and data set with its class, what replaces it, the gate before it goes (its replacement exists), its size and its status; and every test that uses an old fixture, what it proves and where it moves. A deletion is its own commit with the full suite green, logged in section 6. **No new feature goes into a REBUILD module**; a new piece names in section 7 what it replaces.

Lines are `wc -l` of the files named (inline `*_tests.rs` included), measured at 04e5636 (2026-12-07). **Classes** (module-map.md's, its REPLACE called REBUILD here): **KEEP** the physics runtime, unchanged; **ADAPT** stays, re-pointed to read the new model; **REBUILD** deleted, its job done by the new model; **FROZEN** the interface, read through a thin adapter (module-map step 8). **Status** of an old piece: *live* (its gate is not met), *candidate* (gate met: delete after a check), *deleted* (with the commit). A replacement's status uses the project's words: *design*, *skeleton*, *playable*, *polished*.

## 1. Totals

| | Lines |
|---|---|
| REBUILD, `crates/sim` (section 2.3) | 18,039 |
| REBUILD, `crates/game` (`pad`, `test_rocket`) | 266 |
| REBUILD, data (`data/parts/`, `data/craft/`, `fluids.ron`, `propellants.ron`) | 1,023 |
| ADAPT, kept as an oracle (D141: the joint-load tree pass) | 1,280 |
| Test files in `crates/sim/tests/` to re-point | 23 of 32 (section 4.2) |
| Tests deleted as Falcon 9 or Dragon specific | section 4.3 |
| **Deleted so far** (step A, 2026-12-07) | 36 (section 6) |

## 2. Classes

### 2.1 KEEP: the physics runtime

`ephem`, `gen`, `sol`, `gravity`, `kepler`, `integrate`, `frame`, `time`, `math`, `relativity`, `body`, `terrain`, `world`, `forces`, `light`, `comms`, `approach`, `rigid`, `aero`, `thermal` (the solver), `chute`, `contact`, `proximity`, `landing`, `save` (re-snapshots whatever the state is), `materials` and `data/materials.ron` (D138), `craft::{cells, mesh, broad, volume, mass, place, design, handle, registry}` (3,253 lines: the solver mesh, surfaces, mass properties and ids), the motion side of `vessel` (`segment`, `trajectory`, `limbo`, `pointing`, `coast`, `clock`, `id`, `anchor`, `create`, `debris`, `burn`, `maneuver`, `programs`, `live`, `attitude`, `hold`, `helm`, `bubble`), `crates/mcp`, `ephem-tool`, `asset-tool`. Their tests that build an old fixture move to a catalogue fixture (section 4); the module stays.

### 2.2 ADAPT: stays, reads the new model

| Module | Lines | What changes |
|---|---|---|
| `vessel` (the struct, `mod`, `split`, `aerothermal`, `coast_heat`, `warp_stop`) | about 2,400 | holds a build and its networks' state instead of `ShipDef` and `ShipState` (FLIGHT-3: the vessel runs a build natively on `sim::net`); the coast thermal skip becomes D142 D's certificate |
| `craft::interior` (FLIGHT-3, new) | | a build's fluid islands, engines and contents on `net::fluid`; held in `ShipDef::interior` and `ShipState::interior` until the vessel holds them (gate E) |
| `systems::structure` | 1,280 | kept as the loads network's oracle (D141); its inputs from the build's joints |
| `systems::failure` | 1,302 | fates by counter hash stay; modes come from the part and component types (D135) |
| `systems::{estimate, data, links, maneuver, rcs, g_limit, ascent}`, `ship_os::{program, sequence, sas, warp_stop}` | about 3,900 | read what the craft knows (D106) from the networks' sensors; warp-stop thresholds become data |
| `game::{agent, state, commands, fleet, debris}` | about 7,900 | address parts and components by the new ids (MCP parity) |
| The frozen interface (`interface`, `systems_screen`, `navball`, `staging`, ...) | 20,570 | FROZEN: reads the new model through a thin read adapter (module-map step 8); the game keeps compiling throughout |

### 2.3 REBUILD: deleted

| Old | Lines | Replaced by | Replacement (status) | Gate: the replacement exists | Status |
|---|---|---|---|---|---|
| `sim::catalog` | 3,032 | D130, D137, D138 | `craft_model::{types, param, laws, catalogue, shape, chamber, mount}` (*skeleton*) | the last old craft gone (step F) | live |
| `data/parts/` (51 vehicle-named entries) | 622 | D137 | `data/craft_model/{parts, components, designs, correlations}` (*skeleton*) | with `catalog` | live (dead entries deleted, section 6) |
| `data/craft/falcon9-crew/` | 272 | D147 (rebuilt later from the catalogue) | none tonight | its tests re-pointed (section 4) | live |
| `craft::{build, assembly, ship, state, layers, partition, configure, command, program, parts, file}`, `systems::command` (`CraftDef`, `ShipDef`'s vectors per function kind, `ShipState`, stage program, split rules, command effects) | 5,173 | D130-D132 | `craft_model::{build, design, network, mount}` and the networks' state (*skeleton*) | the vessel runs a build natively (FLIGHT-3) and the interface reads the adapter | live |
| `craft::small` (the old small rocket) | 273 | D147 | `small-launcher` and catalogue fixtures (section 4.1) | its 20 test files re-pointed | live |
| `craft::engine` (thrust and Isp as numbers) | 250 | D133, D139 | `net::engine` with `props::combustion` (*skeleton*) | engines fly on `net::engine` | live |
| `craft::stress` (5,000-part benchmark of catalog parts) | 445 | D147 | a stress craft on the catalogue (*design*; its shape is an open owner question) | the benches and `tests/parts.rs` re-pointed | live |
| `craft::falcon9_tests` | 140 | D134, D147 | `craft_model::calibration` (*skeleton*) | none: Falcon 9 specific, deleted with the data | live |
| `craft::from_model` (the bridge into `CraftDef`) | 633 | transitional | the vessel on the build | the vessel runs a build natively | live (FLIGHT's) |
| `sim::fluids`, `data/fluids.ron` | 427 | D140 | `props` (*skeleton*) | `craft_model::{laws, catalogue}` read densities from `props` | live |
| `data/propellants.ron`, `systems::exhaust` | 470 | D139 | `net::engine`'s plume state (*skeleton*) | the game's plume reads it | live |
| `systems::{plumbing, plumbing_coast, coast_law}` | 1,584 | D133, D140, D141 | `net::fluid` (*skeleton*); on a vessel for a build through `craft::interior` (FLIGHT-3, fb7fba5) | every vessel's tanks and lines on `net::fluid` (the old craft gone) | live |
| `systems::propulsion` | 487 | D133, D139 | `net::engine` (*skeleton*); for a build, `craft::interior` | as above | live |
| `systems::power` | 420 | D133 power | `net::power` (*skeleton*: batteries, loads, wires, fuses, arrays with their charger, converters, the quiet law; on a build's vessel through `craft::interior` each live tick, NETWORKS-3) | the power network (met for builds); it reads only `ShipDef`'s buses, so it goes with the old craft (step E) | live |
| `systems::crew` | 596 | D133, D138 | the cabin's `gas_volume` on `net::fluid` and its CO₂ by `net::scrubber` (*skeleton*, FOUNDATION-3: stepped live and on the lattice for a build; no oxygen drawn, no crew limits yet) | the cabin network and a life-support type (met for CO₂); the consumables' warp stops on a build | live |
| `systems::{mod, ship}` (the 60 s lattice) | 310 | D141, D142 | none (*design*: the scheduler) | the networks' own steps carry every vessel | live |
| `systems::{mechanisms, fins}` | 290 | D132 | none (*design*: articulated mount surfaces) | a moving joint in the build | live |
| `systems::ship_os::{chutes, commit, ullage, power_guard}` | 698 | D145 | `systems::ascent` first (*skeleton*) | generic programs on vehicle settings | live |
| `vessel::breakage` | 129 | D133 loads, D135 | the loads network (*design*) | margins from the loads network | live |
| `vessel::{ship, ship_tick, ship_loads, systems, mass}` and their tests | 2,811 | D147 | the vessel on the build (FLIGHT-3) | the vessel runs a build natively | live |
| `game::pad` (Falcon 9's pad abort reset) | 134 | D143 | a generic reset to the launch save (*design*) | the pad on a catalogue craft | live |
| `game::test_rocket` | 132 | D147 | a catalogue fixture | the game's tests re-pointed | live |

## 3. The order

Each step is a replacement landing; the old piece goes in the same round, never under a stream mid-edit (FLIGHT-3 and NETWORKS-2 say in their briefs' State which files they hold).

- **A. Dead code** (no replacement needed): unused items in the old modules and catalogue entries no craft loads (section 6).
- **B. A build flies powered** (FLIGHT-3, NETWORKS-2). Begun: CORE's fixture burns in orbit on `craft::interior` (fb7fba5); `small-launcher`'s ascent waits on the catalogue's engines in `net::fluid`. Then the coast-only and powered tests move to it (section 4), and `craft::small` and `game::test_rocket` go.
- **C. Fluids and engines own the runtime**: with the old craft gone from the tests, `systems::{plumbing, plumbing_coast, coast_law, propulsion, exhaust}`, `craft::engine`, `data/propellants.ron` and `sim::fluids` go.
- **D. Power, data and the cabin** (NETWORKS next): `systems::{power, crew}`, `ship_os::power_guard`; the warp-stop tests on consumables move to a catalogue craft with batteries and life support (section 4.2).
- **E. The vessel runs a build natively** (FLIGHT-3) and the interface reads the thin adapter: the old craft build and state, the bridge, `vessel`'s ship side, `systems::{mod, ship, mechanisms, fins}`, the other `ship_os` procedures, `vessel::breakage`.
- **F. The last old craft goes**: `data/craft/falcon9-crew`, `data/parts/`, `catalog`, `craft::{stress, falcon9_tests}`, `game::pad`. Then `craft_model` is renamed `craft` (D146).

## 4. Fixtures

### 4.1 The new fixtures

- **`small-launcher`** (`data/craft_model/craft/small-launcher.ron`, PARTS; `from_model::id("small-launcher")`, on its pad `from_model::pad_id`): two stages, five engines below and one above, common-bulkhead tanks, an interstage, an ogive fairing in two halves on a seam, a 150 kg mass simulator; separation by bolts and a release. Coasts and separates today through the bridge; powered flight is step B. It has no RCS thrusters, legs, batteries, computer or cabin.
- **Catalogue fixtures landed by PARTS-4** (2026-12-08; tests `craft_model::catalogue::tests::{the_cut_over_fixtures, the_stress_craft_has_exactly_n_parts}`; part-laws 2.7-2.9, 3.8-3.10): `craft/capsule.ron` (a three-crew pressure cabin with life support, O₂ and N₂ into its air, a battery charged by four body-cell panels, two drogues and three reefed mains on its computer), `craft/lander.ron` (the upper stage on four hinged `leg.landing` legs), `craft/plate.ron` (a 1 m aluminium `plate.flat`), and `catalogue::stress(n)` (exactly n parts). What 4.2's "Needs" column asked of the catalogue (a parachute, a leg, body cells, a cabin with life support, a plate, the stress craft) now builds; moving the tests onto them is FOUNDATION's.
- **Wired into the vessel for builds** (FOUNDATION-3, 2026-12-08): the thrusters (holds, translation, the turns on rails), the parachutes (the descent model's spec and packs from `parachute.canopy`), the legs (hinges as mechanisms deployed by the configuration, `model-lander@<legs>`; the feet's spring from the leg's derived values), the body cells (the power circuit in the vessel's sunlight, live and on the lattice) and the cabin's CO₂ (`net::scrubber`). Measured on the fixtures: `capsule` 170 kg (no seats, heat shield or crew yet: far below a real three-crew capsule, so it cannot stand in for "a craft heavy for its mains"); `lander` 3.2 t at its loading on legs designed for 800 kg.
- **Catalogue fixtures to add** (test craft files on PARTS' types under `data/craft_model/craft/`): an upper stage with cold-gas thrusters (`thruster.cold_gas`), a battery (`battery.cells`) and a flight computer (`computer.flight`), for the holds, planned burns, programs and warp stops ("the thruster fixture" below); a landing stage with legs once a leg type exists; a crewed cabin once a life-support type exists.

### 4.2 Test files in `crates/sim/tests/` that use an old fixture

| File | Tests | What it proves | Moves to | Needs | Status |
|---|---|---|---|---|---|
| `aerothermal` | 13 | entries from LEO: drag, heating, burn-up | `small-launcher`'s upper stage (a piece, parts 8-11 and 14) | the launcher's stages starting in free fall, for its two burns (nozzle heating, a burn in frames) | **11 moved** (FOUNDATION-2; their bounds held unchanged); 2 burns on the old small rocket |
| `ascent_guidance` | 1 | D145's guidance to orbit | `small-launcher` | step B | live (FLIGHT's) |
| `contact` | 13 | ground contact, slopes, touchdown | `lander` with its legs deployed (`model-lander@5-8`) | the legs on the vessel (FOUNDATION-3: hinges as mechanisms, feet from the legs' derived values); each test's numbers re-derived for the lander (3.2 t at its loading; `set_fill` does not reach a build's tanks) | a new lander test (a 2 m drop on the Moon: lands upright on its four feet, at rest); the 13 live |
| `craft_flight` | 6 | tanks drained by engines, the engine rule | `small-launcher` | step B | live |
| `exterior_audit` | 2 | the audit's gaps (ignored reproductions) | `small-launcher` | step B | live |
| `falcon9_flight` | 2 | Falcon 9's own sequence and timeline | none | Falcon 9 specific | delete at F |
| `frame_live_stop` | 2 | going live inside a rails frame stops there | `small-launcher` (the lunar coast); the engine start in orbit on CORE's `model-small` | the launcher's stages starting in free fall (below) | **moved** (FOUNDATION-2) |
| `hold_modes` | 8 | the holds, and burns flown by the maneuver hold | the thruster fixture | planned burns on a build (the maneuver program reads the old `ShipDef::engines`: thrust, start time, settling) | **1 moved** (FOUNDATION-3: the holds on rails, on `upper-stage`'s own thrusters); a new build test flies its thrusters live (translation, the prograde hold); the 6 with planned burns wait |
| `landed_rest` | 1 | a landed vessel stays landed at any frame rate | `small-launcher` on its pad | now | **moved** (FOUNDATION-2) |
| `limbo`, `limbo_physics`, `limbo_regime` | 11 | perturbed coasts: drag decay, radiation, regime restarts, a year of systems on the lattice | the thruster fixture (`upper-stage`); `capsule` for the cells and cabin; `plate` | ~~a build's attitude authority~~ (FOUNDATION-3: flown); ~~a battery charged by body cells~~ (FOUNDATION-3: the power circuit in the vessel's sunlight, live and on the lattice); boil-off on a build's coast (`net::fluid` on the coast lattice: the year's LOX); ~~a flat plate~~ (`craft/plate.ron`) | `limbo_physics`' anchor invariance and free-molecular heating **moved** (FOUNDATION-2); its radiation pressure on a flat plate **moved** (FOUNDATION-3: the catalogue's 1 m plate, the analytic force within 2 %); new on the capsule: its cells charge its battery on the lattice the same at every warp, its bed scrubs its cabin (FOUNDATION-3); `limbo_regime`'s three **moved** (FOUNDATION-3: on `upper-stage`, its holds on its own thrusters, the same bits at every frame rate); `limbo`'s year, its save between lattice points and its radiation year live (the year needs boil-off on a build's coast) |
| `maneuver`, `planned_burns` | 17 | planned burns flown at their epochs, the same in frames | the thruster fixture | step B | live |
| `parts` | 11 | splits conserve momentum, contact between pieces | `small-launcher`'s separations; a catalogue stress craft | separation by components (landed); the stress craft | live |
| `proper_time` | 6 | the ship clock against GPS and ISS | `small-launcher` (its upper stage as a piece in orbit, the whole in LEO, on its pad); the burn in orbit on `model-small` | the launcher's stages starting in free fall | **moved** (e550dfc) |
| `save_load` | 10 | save, load, propagate gives the same bits | `small-launcher` (coasting, landed on the Moon, on its pad, saved mid-burn) | a build's fluid network saved (c5bf17b) | **moved** (c5bf17b; the Falcon 9 lift-off test folded into the launcher's, 9 tests) |
| `scenario_launch` | 1 | a launch from the Cape to orbit | `small-launcher` | step B | live |
| `ship_programs` | 4 | scheduled programs at their own epochs | the thruster fixture (its computer) | the data network (step D) | live |
| `terrain` | 8 | landing on terrain and the sea | `small-launcher` standing and falling; `capsule` on its parachutes | | **3 moved** (FOUNDATION-2: standing on terrain, falling onto a mountain, standing on Everest); **the parachute drop moved** (FOUNDATION-3: the capsule on its own parachutes rests on the plateau and on the sea; no debug mode needed, it lands at 2.5 m/s); no old fixture left |
| `vessel_controls` | 2 | an uncrewed vessel acts on settings as they reach it | the thruster fixture | | **moved** (FOUNDATION-3: two `upper-stage`s, the probe burning its 35 kN engine and turning to prograde on its gimbal and thrusters, the same bits in 0.1 s and 0.5 s frames; a build is D083-powered when a load on its control part is, `Vessel::powered`, so the probe leads a bubble) |
| `vessel_dynamics` | 16 | orbits, anchor and warp invariance, parachute descents | `small-launcher`; `capsule` for the descents | a heavy capsule for the mains torn on a full craft (the fixture is 170 kg); a sensor that can be switched off for the blind descent (the data network) | **2 moved** (FOUNDATION-2); **5 moved** (FOUNDATION-3: the nominal descent on the capsule's own drogues and reefed mains, the torn drogue restated for a light capsule (its mains hold), the light craft's landing, the fall without parachutes and a landed vessel's `state_at` on the launcher); 3 live (the full craft's torn mains, the blind descent, `powered_vessel_shown_at_the_clock_is_continuous`: on the launcher after its release an advance by one tick did not move it, for FLIGHT) |
| `warp_course` | 10 | the same course at every warp: a restart, a separation, a failure, lattice events, warp stops on consumables | the thruster fixture with a payload | step B (restart), D (batteries, life support) | live (its D1-D3 tests, on `craft::small`, move first) |

What the re-pointing found (FOUNDATION-2, 2026-12-07; for FLIGHT, NETWORKS and VERIFY):

- **Fixed: a piece's stage sequence was the whole build's**: the launcher's upper stage as a piece (`model-small-launcher#8-11,14`) started at `ignition` naming the first stage's engines ("names nothing on this craft"), and the game's stage bar hid a build's ignitions. A build's engines (its interior's, by part id) now count in `ShipDef::check`, and `vessel::ship::build_stage` runs the next stage in the piece's view (`craft::program`), as the old craft's sequence did (FOUNDATION-2; test `model_flight::a_piece_of_the_launcher_runs_its_own_stages`).
- **Fixed (NETWORKS-3): the launcher's stages did not start in free fall**: its upper stage lit by name at 20,200 km failed at once ("fluid island 1: the solver failed (Cap(6.92)); its engines and valves shut"); the whole launcher's first stage in orbit never went live. The cause was the vacuum, two Newton defects (network-solvers.md 17.8); `tests/stage_start.rs` separates the stages in orbit and lights the upper stage. The in-orbit burns that use CORE's `model-small` meanwhile can move to the launcher.
- **Fixed (FOUNDATION-3): a hold on a build was `Free`**: a build's cold-gas thrusters now fly its holds and the pilot's translation (`vessel::thrusters`; each thruster's push read from its fluid island, the duties fired on the network so the gas is the network's). Measured on `upper-stage`: four axial thrusters 39.7 N along the axis (9.94 N each at the 1 MPa regulator), a quarter turn to prograde in about 80 s on 1.1 kg of nitrogen, held within 2e-3 rad; the six holds on rails settle to 1e-16 rad. Two findings: the fluid solver fails to converge on a thruster's duty of 0.001 in a 20 ms tick (so duties under a 1 ms pulse are not fired, `MIN_PULSE`, E), and a manifold behind a locked-up regulator carries nothing until solved with a thruster open (so `Interior::couples` solves a copy 1 ms on).
- **Fixed** (c7b00cb): a coasting build ran its fluid closures every frame (40 times the old craft's frame).
- **`proximity::Hull` on the launcher**: its sample points' areas sum to 118.3 m² against its union surface's 88.2 m² (the test allows 10 %; the old rocket passes), so `sample_points_cover_the_union_surface` stays on the old rocket; `signed_distance_is_the_distance_to_each_solid` passes on the launcher's shapes and moved. For VERIFY (contact between vessels).
- Unit tests in KEEP modules moved so far: `vessel::tests`' two coasts (the ephemeris end, a horizon's continuation), `proximity::hull`'s signed distance, `forces::surface`'s two (the mean continuum area, the cube-map lookup). `aero::tests::craft_bake` (shared by the aero and heating tests) names the old rocket's primitives ("thrust structure", "powerhead") and stays until those tests are re-derived.
- **The game** flies the launcher from its pad (FOUNDATION-2, headless: ignition, release, lift-off, 618 m at 85.6 m/s after 15 s), but the frozen interface reads `ShipDef`'s engines and tanks, empty for a build: the engine and tank lists are empty and there is no plume (the stage bar hid the ignition stages until the fix above). That is module-map step 8's read adapter.

### 4.3 Tests deleted as Falcon 9 or Dragon specific

| Test | Why | When |
|---|---|---|
| `falcon9_flight.rs` (2 tests) | the real vehicle's sequence and timeline: it comes back with Falcon 9 on the catalogue | F |
| `craft::falcon9_tests` (in `crates/sim/src`) | Falcon 9's build totals against its old catalog entries | F |

Tests inside REBUILD modules (`systems/*_tests.rs`, `craft/*_tests.rs`, `vessel/ship*_tests.rs`) go with their module; what they prove moves to the replacement's own tests (`net::*`, `craft_model::*`, `craft::interior`). Tests inside KEEP modules that build an old fixture (`aero`, `chute`, `thermal`, `landing`, `proximity`, `forces::surface`, `vessel::{tests, bubble_tests, split_tests, fit_tests, sequence_tests, software_tests}`) move to `small-launcher` or the thruster fixture as the files above do.

## 5. The game

The game keeps compiling at every step (CI's game job; the pre-push hook builds it for any push touching `sim`). 42 files in `crates/game/src` build an old fixture or read `ShipDef`/`ShipState` directly: its tests move with step B (`game::test_rocket` replaced by a catalogue fixture), and the frozen interface moves to the read adapter at step E. Local game builds need more than 10 GB free (`df -h .`; 72 GB on 2026-12-07 night). **The game starts with the launcher built from the catalogue** on its pad (`state::LAUNCHER`, FOUNDATION-2; D147); Falcon 9 stays the new-flight menu's second choice until step F, and `SimState::new` (the game's tests) still uses the old small rocket with its legs out.

## 6. Deleted

| What | Lines | Why | Commit |
|---|---|---|---|
| `data/parts/equipment/f9-s2-nitrogen-copv.ron` | 9 | no craft loads it, no code names it | 928399d |
| `ShipState::ullage_gas` | 6 | no caller | e2decf7 |
| `NozzleSpec::of_engine` | 10 | the made-up test craft's engine (deleted by ONEKIND); no caller | 46225e5 |
| `Pointing::free_at` (a KEEP module's dead helper) | 11 | no caller | 463ca00 |

Candidates kept: `Vessel::set_warp_line` has no caller, but it is the hook for installing a warp-stop program (D126's switch), so it stays until the program API is wired or dropped.

## 7. What each new piece replaces

| New | Replaces |
|---|---|
| `sim::craft_model` (CORE, PARTS) | `catalog`, `data/parts/`, the old craft build and state, `craft::falcon9_tests` (its `calibration`) |
| `sim::net::fluid`, `sim::net::kit` (NETWORKS) | `systems::{plumbing, plumbing_coast, coast_law}`, later `systems::crew`'s cabin |
| `sim::net::engine` (NETWORKS) | `craft::engine`, `systems::{propulsion, exhaust}` |
| `sim::props` (NETWORKS) | `sim::fluids`, `data/fluids.ron`, `data/propellants.ron` |
| `sim::net::power` (NETWORKS-2, NETWORKS-3) | `systems::power` (for a build already: `craft::interior` steps it each live tick, `Interior::coast` for coasts, `Interior::unpowered` for D083's powered and dead); later `ship_os::power_guard` once loads carry priorities |
| `craft::interior` (FLIGHT-3) | for a build, `systems::{propulsion, plumbing}` and `systems::command`'s engine commands: its islands' `net::fluid` state, engines and contents. Wired in the vessel's own code (`vessel::{ship, ship_tick, mass, ship_loads}`), never through the old `systems` modules, so their deletion does not touch it; held in `ShipDef::interior` and `ShipState::interior` until step E moves both to the vessel |
| `craft::from_model` (FLIGHT) | nothing: the transitional bridge, itself deleted at E |
| `from_model::{chutes, legs, foot_spring}`, `Interior::{step_in, cabin}` (FOUNDATION-3, through the bridge) | for a build: the old catalog's chute, leg and solar entries, `systems::power`'s sunlight, `systems::crew`'s cabin CO₂ |
| `net::scrubber` (FOUNDATION-3) | `systems::crew::scrub` (the same law, closed form) |
| `vessel::thrusters`, `Interior::{couples, fire, rcs}` (FOUNDATION-3) | for a build, `systems::rcs` (authority and translation), `ShipDef::rcs_authority` and the thruster blocks' gas in `systems::ship` |
| `systems::ascent` (FLIGHT) | the first of D145's generic programs; `ship_os`'s vehicle procedures follow it |
