# The tear-out ledger: what the new model supersedes, and when it goes

**Status: live ledger** (FOUNDATION, from 2026-12-07 night). Every old module or data set that decisions D130-D146 supersede, what replaces it, the gate before it can be deleted, its size and its status. D136 builds the new craft core **beside** the old one and moves the test fixtures before anything old is deleted; this file is where that path is tracked, row by row. The order of work is [module-map.md](../design/foundation/module-map.md) section 6.

**The rule (from 2026-12-07 night):** no new feature goes into a superseded module. A fix that keeps today's game flying is allowed; a new capability is built on the new model, and its row here names what it replaces. A deletion is its own commit, with the full suite green, and its row moves to "deleted" with the hash.

Lines are `wc -l` of the files named (inline `*_tests.rs` included), measured at 04e5636 (2026-12-07). Status words for the old piece: **live** (still the running path; its gate is not met), **candidate** (no user left, or its gate is met: delete after a check), **deleted** (gone, with the commit), **kept** (stays by decision). Status words for the replacement are the project's: *design*, *skeleton*, *playable*, *polished*.

## 1. Totals

| | Lines |
|---|---|
| Superseded, `crates/sim` (Rust, sections 3-6) | 18,039 |
| Superseded, `crates/game` (Rust, section 7) | 266 |
| Superseded data (`data/parts/`, the Falcon 9 craft file, two old tables) | 1,023 |
| Kept as an oracle (D141: the joint-load tree pass) | 1,280 |
| **Deleted on 2026-12-07 night** | see section 8 |

Of the superseded sim lines, **none is deletable today by its own gate**: every module still has a running user (the falcon9-crew craft, `craft::small::rocket` and the bridge `craft::from_model`, which lowers a new build into the old runtime). What was deletable was dead code and one data file no craft loads (section 8).

## 2. The gates, in order

Each row below names one of these. They follow module-map section 6; each is a commit range someone can point at when it lands.

| Gate | What must be true | Who | Status |
|---|---|---|---|
| **G1, a build flies powered** | A `craft_model` build, through the bridge, lights its engines from `net::engine` and `net::fluid` and flies a powered ascent in `sim` tests. | FLIGHT-3, NETWORKS-2 (tonight) | begun: CORE's fixture burns in orbit on `craft::interior` (FLIGHT-3); the ascent waits on the catalogue's engines in `net::fluid` |
| **G2, fixtures on the new types** (step 3) | `craft::small::rocket` is replaced by a `craft_model` build (`model-small` or its successor) in every test that uses it: 20 files in `crates/sim/tests/`, 21 files in `crates/sim/src`, 15 in `crates/game/src`; the golden ephemeris, gravity and `warp_course` suites green throughout. | after G1 | not met |
| **G3, one network per domain owns the runtime** (step 4) | A flying vessel's tanks, bottles, lines and engines step on `net::fluid` / `net::engine` (not `systems::plumbing`, the coast law or `propulsion`); then power, thermal and data the same way. | NETWORKS | fluids *skeleton* (not on a vessel); power, data *design* |
| **G4, the scheduler** (D142 A-G) | One canonical grid with events at roots replaces the 60 s systems lattice, the coast thermal skip and the fixed 20 ms tick as the one rate. | design session 2, then a stream | *design* |
| **G5, generic flight software** (D145) | Chute arming, the pad's launch commit, ullage settling and load shedding are generic programs fed by a vehicle's settings. | FLIGHT | ascent guidance *skeleton*; the rest *design* |
| **G6, the loads network** (D133, D141) | Margins per joint and part section from the displacement method, with the tree pass as its oracle. | NETWORKS (targeted this week) | *design* |
| **G7, Falcon 9 and Dragon on the new types** (step 7, after Falcon 1, D137) | A craft file on `data/craft_model/` replaces `data/craft/falcon9-crew/`, and the 7 test files that load `falcon9-crew` (ascent_guidance, exterior_audit, falcon9_flight, maneuver, planned_burns, save_load, warp_course), 33 files in `crates/sim/src` and 21 in `crates/game/src` move to it. | PARTS, then FLIGHT | not started |
| **G8, the vessel runs the new model** (the end of D136) | `Vessel` holds a build and its networks' state instead of `CraftDef`/`ShipDef`/`ShipState`; the frozen interface reads it through a thin adapter (D136). Then the bridge goes and `craft_model` is renamed `craft` (D146). | after G2-G7 | not started |

## 3. The craft's data and build

| Old | Lines | Superseded by | Replacement (status) | Gate | Status |
|---|---|---|---|---|---|
| `sim::catalog` (generators, derived mass, ports by fluid kind) | 3,032 | D130, D137, D138 | `craft_model::{types, param, laws, catalogue, shape, chamber, mount}` (*skeleton*) | G7, G2 (the stress craft and `game::test_rocket` are built from catalog entries) | live |
| `data/parts/` (51 vehicle-named entries, 4 families) | 622 | D137 (a premade part is a design: a point in a type's ranges), D138 | `data/craft_model/{parts, components, designs, correlations}` (*skeleton*) | G7; 50 of the 51 are loaded by `falcon9-crew` | live (1 deleted, section 8) |
| `data/craft/falcon9-crew/craft.ron` | 272 | D137 (a real vehicle is a craft file a player could write) | `data/craft_model/craft/*.ron` (`small-launcher.ron` *skeleton*) | G7 | live |
| `craft::{build, assembly, ship, state, layers, partition, configure, command, program, parts, file}` and `systems::command` (`CraftDef`, `ShipDef`'s vector per function kind, `ShipState`, the stage program, split rules, command effects) | 5,173 | D130-D132, D136 | `craft_model::{build, design, network, mount}` plus the networks' state (*skeleton*) | G8 | live |
| `craft::small` (the test rocket of catalog parts) | 273 | D136 (fixtures first) | `craft_model::small` through the bridge, `model-small` (*skeleton*: builds, not yet powered) | G2 | live |
| `craft::engine` (`Engine`: thrust and Isp as numbers) | 250 | D133 engines, D139 | `net::engine` with the CEA tables (`props::combustion`), `craft_model::chamber` (*skeleton*) | G3 for engines, G7 | live |
| `craft::stress` (the 5,000-part benchmark craft of catalog parts) | 445 | module map step 7 (the "behemoth" stress craft on the new types) | none yet (*design*; the stress craft's shape is an open owner question, scope section 9) | a stress craft on the new types; then 6 benches, `tests/parts.rs`, `game::fleet_tests` | live |
| `craft::falcon9_tests` | 140 | D134 (published numbers calibrate; the log explains) | `craft_model::calibration` (*skeleton*) | G7 | live |
| `craft::from_model` (the bridge: a build lowered into `CraftDef`) | 633 | transitional by design (D136) | the vessel on the new model | G8 | live (new tonight; FLIGHT's) |
| `sim::fluids` and `data/fluids.ron` (densities and gas constants from a hand table) | 427 | D140 (offline CoolProp tables, `sim::props`) | `props` (*skeleton*; hash-tested) | the old systems gone (G3) and `craft_model::{laws, catalogue}` reading densities from `props` | live |
| `data/propellants.ron` (handbook exhaust placeholders) | 49 | D139 (CEA tables) | `props::combustion` (*skeleton*) | with `systems::exhaust` (section 4) | live |

Kept, not superseded: `craft::{cells, mesh, broad, volume, mass, place, design, handle, registry}` (3,253 lines: the solver mesh, surfaces, mass properties and ids, which the bridge feeds), `sim::materials` and `data/materials.ron` (D138: the one materials table).

## 4. The ship's systems

| Old | Lines | Superseded by | Replacement (status) | Gate | Status |
|---|---|---|---|---|---|
| `systems::{plumbing, plumbing_coast, coast_law}` (tanks, bottles, lines, boil-off; the coast law D119) | 1,584 | D133 fluids, D140, D141 | `net::fluid` on `craft_model::network` netlists (*skeleton*; on a vessel through `craft::interior`, FLIGHT-3: unused by builds) | G3, and `warp_course`'s tank events re-pointed | live |
| `systems::propulsion` (engines from published data, start and shutdown transients) | 487 | D133 engines, D139 | `net::engine` (*skeleton*); for a build, `craft::interior` (FLIGHT-3: unused by builds) | G3 | live |
| `systems::exhaust` (exhaust seed from handbook figures) | 421 | D139 (the boundary gives the plume state) | `net::engine`'s outputs (*skeleton*) | G3; the game's plume reads it | live |
| `systems::power` (buses, batteries, shedding over the step) | 420 | D133 power (a DC nodal solve) | none yet (*design*; NETWORKS' target this week) | G3 | live |
| `systems::crew` (cabin and life support, one vehicle's constants) | 596 | D133 fluids and thermal (the cabin as a volume), D138 (constants become parameters) | none yet (*design*) | G3 | live |
| `systems::{mod, ship}` (the 60 s systems lattice, `lattice`, `coast_lattice`) | 310 | D142 (the canonical grid), D141 rates | none yet (*design*) | G4 | live |
| `systems::{mechanisms, fins}` (hinges and grid fins as kinds) | 290 | D132 (moving joints are articulated mount surfaces), D130 (few code models) | none yet (*design*) | G8 | live |
| `systems::ship_os::{chutes, commit, ullage, power_guard}` (vehicle procedures in Rust) | 698 | D145 (generic flight software; a vehicle supplies settings) | `systems::ascent` is the first (*skeleton*); the rest *design* | G5 | live |
| `systems::structure` (joint loads by the exact tree pass) | 1,280 | D141 (displacement method) | the loads network (*design*) | G6 | **kept** as the oracle (D141) |
| `vessel::breakage` (placeholder break limits) | 129 | D133 loads (margins per part section), D135 (failure modes and fragments) | the loads network (*design*) | G6 | live |

Adapted in place, not superseded (no row of their own): `systems::failure` (D135: the fates' counter hashes stay; hazards on coast and landed steps), `systems::{rcs, g_limit, estimate, data, links, maneuver}`, `ship_os::{program, sequence, sas, warp_stop}` (the warp-stop thresholds become data, D128).

## 5. Time and motion

| Old | Lines | Superseded by | Replacement (status) | Gate | Status |
|---|---|---|---|---|---|
| The coast thermal skip (`vessel::aerothermal`: `STEP_CHANGE_K`, `SUN_SAME`, `MAX_SKIP`) | part of 621 | D142 D (quiescence certificates) | none yet (*design*) | G4 | live |
| The fixed 20 ms tick as every subsystem's rate (`vessel::live`, D127) | part of 718 | D142 (multi-rate on the canonical grid) | none yet (*design*) | G4 | live |
| The warp audit's divergences D1-D6 | n/a | D142 H | fixes in `vessel::{hold, helm, bubble}` ([warp-invariance.md](warp-invariance.md) section 4) | none: model-independent | see warp-invariance.md |

## 6. The vessel's ship side

| Old | Lines | Superseded by | Replacement (status) | Gate | Status |
|---|---|---|---|---|---|
| `vessel::{ship, ship_tests, ship_tick, ship_loads, ship_loads_tests, systems, ship_systems_tests, mass, mass_tests}` (mass from tank slugs, systems in phases, loads for structure) | 2,811 | D136 ("the ship side of the vessel") | the vessel on the new model (*design*) | G8 | live |

## 7. The game

| Old | Lines | Superseded by | Replacement (status) | Gate | Status |
|---|---|---|---|---|---|
| `game::pad` (Falcon 9's pad abort reset) | 134 | D143 (sandbox keeps D114's revert, generically) | a generic "reset to the launch save" (*design*) | G5 | live |
| `game::test_rocket` (a painted craft of catalog entries for the game's tests) | 132 | D136 (fixtures first) | a `craft_model` build (*design*) | G2 | live |

The frozen interface (20.6k lines, module map 2.2) is not superseded: it reads the model through a thin adapter once G8 lands (D136).

## 8. Deleted

| What | Lines | Why it was dead | Commit |
|---|---|---|---|
| (filled as deletions land) | | | |

## 9. What each new piece replaces

| New | Replaces (rows above) |
|---|---|
| `sim::craft_model` (CORE, PARTS) | `catalog`, `data/parts/`, the craft build and state, `craft::falcon9_tests` (its `calibration`) |
| `sim::net::fluid`, `sim::net::kit` (NETWORKS) | `systems::{plumbing, plumbing_coast, coast_law}`, later `systems::crew`'s cabin |
| `sim::net::engine` (NETWORKS) | `craft::engine`, `systems::{propulsion, exhaust}` |
| `sim::props` (NETWORKS) | `sim::fluids`, `data/fluids.ron`, `data/propellants.ron` |
| `craft::from_model` (FLIGHT) | nothing: the transitional bridge, itself deleted at G8 |
| `craft::interior` (FLIGHT-3) | for a build, `systems::{propulsion, plumbing}` and `systems::command`'s engine commands: its islands' `net::fluid` state, engines and contents. Wired in the vessel's own code (`vessel::{ship, ship_tick, mass, ship_loads}`), never through the old `systems` modules, so their deletion does not touch it; held in `ShipDef::interior` and `ShipState::interior` until G8 moves both to the vessel |
| `systems::ascent` (FLIGHT) | the first of D145's generic programs; `ship_os`'s vehicle procedures follow it (G5) |
