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
| `systems::power` | 420 | D133 power | none (*design*; NETWORKS next) | the power network | live |
| `systems::crew` | 596 | D133, D138 | none (*design*: the cabin as a fluid volume, a life-support component type) | the cabin network and a life-support type | live |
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
- **Catalogue fixtures to add** (test craft files on PARTS' types under `data/craft_model/craft/`): an upper stage with cold-gas thrusters (`thruster.cold_gas`), a battery (`battery.cells`) and a flight computer (`computer.flight`), for the holds, planned burns, programs and warp stops ("the thruster fixture" below); a landing stage with legs once a leg type exists; a crewed cabin once a life-support type exists.

### 4.2 Test files in `crates/sim/tests/` that use an old fixture

| File | Tests | What it proves | Moves to | Needs | Status |
|---|---|---|---|---|---|
| `aerothermal` | 13 | entries from LEO: drag, heating, burn-up | `small-launcher` (its upper stage) | coasting builds' cells (now); expected values re-derived | live |
| `ascent_guidance` | 1 | D145's guidance to orbit | `small-launcher` | step B | live (FLIGHT's) |
| `contact` | 13 | ground contact, slopes, touchdown | a landing-stage fixture | a leg type | live |
| `craft_flight` | 6 | tanks drained by engines, the engine rule | `small-launcher` | step B | live |
| `exterior_audit` | 2 | the audit's gaps (ignored reproductions) | `small-launcher` | step B | live |
| `falcon9_flight` | 2 | Falcon 9's own sequence and timeline | none | Falcon 9 specific | delete at F |
| `frame_live_stop` | 2 | going live inside a rails frame stops there | `small-launcher` | coasting into air (now) | live |
| `hold_modes` | 8 | the holds, and burns flown by the maneuver hold | the thruster fixture | the fixture; step B | live |
| `landed_rest` | 1 | a landed vessel stays landed at any frame rate | `small-launcher` on its pad | now | live |
| `limbo`, `limbo_physics`, `limbo_regime` | 11 | perturbed coasts: drag decay, radiation, regime restarts | `small-launcher`; regime tests on the thruster fixture | now; the fixture | live |
| `maneuver`, `planned_burns` | 17 | planned burns flown at their epochs, the same in frames | the thruster fixture | step B | live |
| `parts` | 11 | splits conserve momentum, contact between pieces | `small-launcher`'s separations; a catalogue stress craft | separation by components (landed); the stress craft | live |
| `proper_time` | 6 | the ship clock against GPS and ISS | `small-launcher` | now | live |
| `save_load` | 10 | save, load, propagate gives the same bits | `small-launcher`, the thruster fixture | now for coasts; step B for burns | live |
| `scenario_launch` | 1 | a launch from the Cape to orbit | `small-launcher` | step B | live |
| `ship_programs` | 4 | scheduled programs at their own epochs | the thruster fixture (its computer) | the data network (step D) | live |
| `terrain` | 8 | landing on terrain and the sea | `small-launcher`'s first stage falling | now | live |
| `vessel_controls` | 2 | an uncrewed vessel acts on settings as they reach it | the thruster fixture | step B | live |
| `vessel_dynamics` | 16 | orbits, anchor and warp invariance | `small-launcher` | now (coasts); step B (burns) | live |
| `warp_course` | 10 | the same course at every warp: a restart, a separation, a failure, lattice events, warp stops on consumables | the thruster fixture with a payload | step B (restart), D (batteries, life support) | live (its D1-D3 tests, on `craft::small`, move first) |

### 4.3 Tests deleted as Falcon 9 or Dragon specific

| Test | Why | When |
|---|---|---|
| `falcon9_flight.rs` (2 tests) | the real vehicle's sequence and timeline: it comes back with Falcon 9 on the catalogue | F |
| `craft::falcon9_tests` (in `crates/sim/src`) | Falcon 9's build totals against its old catalog entries | F |

Tests inside REBUILD modules (`systems/*_tests.rs`, `craft/*_tests.rs`, `vessel/ship*_tests.rs`) go with their module; what they prove moves to the replacement's own tests (`net::*`, `craft_model::*`, `craft::interior`). Tests inside KEEP modules that build an old fixture (`aero`, `chute`, `thermal`, `landing`, `proximity`, `forces::surface`, `vessel::{tests, bubble_tests, split_tests, fit_tests, sequence_tests, software_tests}`) move to `small-launcher` or the thruster fixture as the files above do.

## 5. The game

The game keeps compiling at every step (CI's game job; the pre-push hook builds it for any push touching `sim`). 42 files in `crates/game/src` build an old fixture or read `ShipDef`/`ShipState` directly: its tests move with step B (`game::test_rocket` replaced by a catalogue fixture), and the frozen interface moves to the read adapter at step E. Local game builds need more than 10 GB free (`df -h .`; 12 GB on 2026-12-07).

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
| `craft::interior` (FLIGHT-3) | for a build, `systems::{propulsion, plumbing}` and `systems::command`'s engine commands: its islands' `net::fluid` state, engines and contents. Wired in the vessel's own code (`vessel::{ship, ship_tick, mass, ship_loads}`), never through the old `systems` modules, so their deletion does not touch it; held in `ShipDef::interior` and `ShipState::interior` until step E moves both to the vessel |
| `craft::from_model` (FLIGHT) | nothing: the transitional bridge, itself deleted at E |
| `systems::ascent` (FLIGHT) | the first of D145's generic programs; `ship_os`'s vehicle procedures follow it |
