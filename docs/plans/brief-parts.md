# Brief: PARTS, the parts model for small multi-stage LEO rockets (2026-12-07 night onward)

Agent: PARTS (Opus). Follows [agent-rules.md](agent-rules.md). Sim builds in the shared `CARGO_TARGET_DIR=target/agents/sim` (NETWORKS and FLIGHT use it too; cargo's lock takes turns). Wrap at about 300k tokens: commit, write the State below, stop; a successor continues from this file.

## Goal

The owner's ruling (interview answer 10, 2026-12-07): **"we should build the parts model FIRST, only MINORLY optimizing for the falcon 1. THEN we BUILD the falcon 1 LIKE A PLAYER WOULD (in code obviously). We do this instead of breaking the falcon 1 into parts that we design."** And section G: the point is "a solid parts system for THIS regime of engineering: small multi stage LEO rockets"; Falcon 1 "can be slightly off of published values".

So PARTS builds a **catalogue of generic part and component types** for small multi-stage LEO launchers (roughly 0.6 to 2.5 m diameter, 5 to 60 t at lift-off, pressure-fed and gas-generator liquid engines, guessed range: set yours from the data), each with:
- **ranges** for its parameters, with their science-level dependence in the data (answer 79; CORE's `Limit::ByLevel`);
- **a mass law**: physics where it exists (a tank wall from its design pressure and safety factor, answer 9), or a correlation fitted across many real examples where physics is thin, labelled E with its data set (answer 6). Parts and components "just have masses" (answer 10): no allowance fractions for welds and brackets;
- **premade designs** as points in those ranges (answer 5: "a certain premade part chooses a point in that range, and that part could be the merlin engine"). A premade design is data, never a special type.

No type carries one real vehicle's number as a law or a default (answer 5, D125). Falcon 1 comes later (Wednesday, probably your successor): a craft file that picks catalogue parts and sets their parameters.

Status word at the end of tonight: *skeleton* moving to *playable*.

## Read first

1. `CLAUDE.md`, [agent-rules.md](agent-rules.md), the Gotchas in [HANDOFF.md](HANDOFF.md).
2. The owner's answers: [interview-2026-12-07.md](interview-2026-12-07.md), sections B, C, G and H (every unanswered question takes its default).
3. [overview.md](../overview.md) section 2 (the procedural principle and its table: what the designer chooses, what the laws derive, per part kind).
4. [craft-data-model.md](../technical/craft-data-model.md) (the spec; skim, read the sections on types, designs, ranges, mass and units) and [brief-core.md](brief-core.md) (CORE's module layout and the defaults it built, all confirmed by interview section C).
5. The code: `crates/sim/src/craft_model/` (3,473 lines, 30 tests) and its fixture `craft_model/small/` (RON); `data/materials.ron` (the only materials source, answer 11).
6. **The owner's research folders** (answer 90: "If there is anything useful there, integrate, otherwise" move them out): `chatGPT/task-one/` (parameters, field dictionary, intake records of heritage propulsion, engine component maps, spacecraft hardware, structures and interfaces) and `codex-research/2026-10-31-parts/`. Read them with `jq`/`head`, time-boxed (about 30k tokens). Integrate what helps (data sets for correlations go into the repo with their sources; useful field names into the types). Write in the State below what was useful and where it went; the lead then moves the folders out of the repo. Do not commit the folders themselves.

`docs/vehicles/falcon1.md` is **not a source** of numbers for any type. Use it only to check that the catalogue's ranges and part kinds cover a vehicle of that class.

## What you own

`crates/sim/src/craft_model/` (all of it except `network.rs`, which NETWORKS may extend with small hunks), a new `data/craft_model/` (`parts/`, `components/`, `designs/`, `craft/`, plus correlation data sets with sources), a new `docs/technical/part-laws.md` (every law: its equation, inputs, range of validity, source, label, table test), the status lines in `craft-data-model.md`, the `docs/owners.md` rows and `docs/systems/ship.md` for what you build. One-line hunks only in `crates/sim/src/lib.rs`.

Not yours: network solvers and element behaviour (NETWORKS), the bridge to a flying vessel (FLIGHT), engine performance (NETWORKS, through the engine boundary; CRUCIBLE later).

## Tonight, in order

1. **Shape builders** (code, ruling 3) for the regime: cylinder with domes (hemispherical, ellipsoidal, a common bulkhead), cone and ogive, a cylindrical shell (interstage, skirt), and the nozzle contour if you reach the engine. Each emits primitives for today's mesh and cells (CORE's path) and its volumes and areas.
2. **Part types with mass laws**: the propellant tank (compartments with a fixed fluid by design, answer 38; wall thickness derived from design pressure, safety factor and material, minimum gauge, and an axial buckling check with pressure stabilisation), the structural shell (interstage, skirt, thrust structure as a shell for now), the fairing (two halves, ogive), the payload adapter, and a mass-simulator payload (answer 77).
3. **Component types with mass laws or correlations**: the pressurant bottle (from pressure, volume and the material's strength to density), lines and valves, the flight computer and sensors (by class), the battery (from cell chemistry and count), separation components (release kind plus a pusher with stored energy), a cold-gas thruster. Each mass law is a pure function with a table test and a source in `part-laws.md`. A correlation is fitted by a committed script over a committed data set of many examples, never one vehicle.
4. **A generic two-stage small launcher** built from the catalogue in `data/craft_model/craft/`: a first stage (tank with common bulkhead, an engine from the fixture's type until the engine type exists), interstage with separation, a second stage, fairing, payload. A test builds it and checks its mass breakdown against hand arithmetic; a short report prints the breakdown (part, component, mass, which law).
5. **The composability test**: stretch a tank and change the engine count by data alone; the build succeeds with no code change and the masses move as the laws say.
6. If reached: **the engine part type** (chamber and nozzle geometry from throat area, area ratio, contraction ratio and characteristic length; wall thickness from pressure and temperature; nozzle extension from area and areal density; the turbopump and gas generator as components with fitted mass correlations, E). Its performance is not yours: it comes through NETWORKS' engine boundary.

Later (successor): premade designs across the ranges (some engines, tanks, fairings); then **Falcon 1 built from the catalogue** like a player, its derived masses beside the published ones in the calibration log (D134, answer 72), differences explained, not forced.

## Contracts with the other streams

- **Element model names.** Each type declares its network elements (tank compartment, line, valve, battery, and so on) with a model name, as CORE does. NETWORKS adds a test that every model name in `data/craft_model/` and the fixture is one its solvers know. Keep names plain and generic (`tank_compartment`, `line`, `valve`, `orifice`, `gas_volume`, `regulator`, `relief`, `battery`, `bus`, `load`); list new ones in the State below.
- **FLIGHT reads `Built`** (masses, primitives, joints, parts) to fly a build. Do not change `Built`'s public fields without a line in the State below; adding is fine.

## State

- 2026-12-07 18:30: brief written by the lead. Not started.

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)
