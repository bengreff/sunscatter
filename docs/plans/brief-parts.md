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
- 2026-12-07 night (PARTS): steps 1-5 landed; step 6 (the engine type) not started.
  - **b349349** the laws and the builders: `craft_model::laws` (tank walls: hoop, ellipsoidal heads at crown and equator, SP-8007 buckling relieved and stiffened by pressure through `systems::structure::pressurised_buckling`, minimum gauge; SP-8019 cones; spherical vessels metal or overwrapped; tubes; batteries from cells; spring pushers; correlation data sets and log-space fits, at least 3 units); `Mass` (a component's mass is a law, a fit, or a labelled parameter); builders `PropellantTank`, `Shell` (engine pattern, fairing half rings), `FairingHalf` (tangent ogive, sandwich), `MassSimulator`; `SurfaceSpec.each` (a surface per patterned anchor); surfaces may bind what the shape derives.
  - **c020a4a** the catalogue in `data/craft_model/`: 8 part types, 11 component types, 16 designs, the generic launcher `craft/small-launcher.ron` (15 parts, 15 joints, the fairing's halves closing a loop at their seam); `craft_model::catalogue` (loader, breakdown, report) and `cargo run -p sim --example parts_report`. Tests: 42 in `craft_model` (12 new): the catalogue loads with generic model names, the launcher builds with feed nets from each tank to every engine, its breakdown by hand, the composability test (a 2 m stretch and nine engines by data alone).
  - Docs: [part-laws.md](../technical/part-laws.md) (every law, its equation, range, source, label and test; what the launcher lacks), owners rows, ship.md, the spec's status line.
  - **Changes for FLIGHT** (additions only): `BuiltComponent` gained `law` and `derived`; `Shaped` gained `lines` (mass by piece and law) and `derived`; `ComponentType.mass` is now `laws::Mass` (RON unchanged: `Param("mass")` still parses).
  - **Element model names** (for NETWORKS' contract test; the catalogue's test lists them): `tank_compartment`, `gas_volume`, `line`, `valve`, `actuator`, `computer`, `load`, `pressure_tap`, `sensor`, `battery`, `cold_gas_thruster`, `chamber` (the last from the fixture's engine). The fixture still uses `volume` for its tank compartments.
  - **Research folders** (answer 90): `codex-research/` is a work menu and an inventory of the old repo's data, nothing to integrate. `chatGPT/task-one/` is a research-database schema (its field names, such as `meop`, `burst_pressure`, `contraction_ratio`, `characteristic_length`, match the types' parameters already) and about 30 single hardware records, not data sets. Used: the Saft VES16 cell (the battery design `battery-ves16-8s2p`, P) and three seed rows in part-laws section 5 (PAS 381S clamp band, Moog 58E142A cold-gas valve, Moog 50-1451 regulator). Nothing else to integrate: the lead can move both folders out.
  - **The launcher's breakdown** (run): stage 1 511 kg dry, stage 2 170 kg, fairing 47 kg, payload 150 kg. Far below a real launcher of this class (Falcon 1: 1,361 and 544 kg, P) because the interim engine is only its chamber and nozzle walls (24.5 kg for 90 kN), nothing is stiffened, and avionics, harness and pressurisation plumbing are thin. part-laws section 6 lists the gaps; none may be closed with an allowance (D138).
- **Left, in order** (successor):
  1. **The correlation data sets** D138 requires (answer 41: by Friday for what Falcon 1 uses): propellant valves, flight and engine computers, sensors, release devices, cold-gas thrusters; then turbopumps and gas generators. Each a RON file in `data/craft_model/correlations/` with at least 3 sourced units (`verify` for values from memory); then switch the type's `mass: Param("mass")` to `mass: Fit(..)` and drop the designs' stated masses. Web sources are thin (a Moog search gave partial tables); manufacturers' datasheets and NASA SP-8000 series are the best bets.
  2. **The engine type** (brief step 6, part-laws section 4): chamber and nozzle geometry from throat area, area ratio, contraction ratio and L*; wall from pressure and temperature; extension by areal density; turbopump and gas generator components on fitted correlations. Replace `engine.liquid_bipropellant` in the catalogue (the fixture keeps its own).
  3. **Stiffening**: ring frames at head joints and skirts, stringer or isogrid barrels (a smeared-stiffener buckling law), weld lands, thrust-structure beams. Then an insulation field (answer 15) and harness from routing (session 3).
  4. **Fairing sizing** against max-q pressure and acoustics; a half-shell primitive so a separated half draws as a half.
  5. More premade designs across the ranges (engines, tanks, fairings), then **Falcon 1 built from the catalogue** (Wednesday), its derived masses beside the published ones in the calibration log (D134).
  6. Migrate CORE's `small` fixture to the catalogue's types once NETWORKS and FLIGHT no longer pin its numbers, and delete the `Tank` builder.

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)

1. **A tank's wall material is a design value (geometry), not a production choice.** Ruling 20 lets a material swap within a family as a production change if the design still behaves the same; but answer 9 derives the wall thickness from the material's strength, so a swap would change the geometry. Taken: the material is fixed by the design, as overview 2.2's table has it ("the designer chooses ... wall material"). Alternative: size with the design's material and only check a swapped one.
2. **Components whose physics is thin carry a stated E mass tonight** (valves, computers, sensors, release devices, cold-gas thrusters), against D138's "not from a labelled parameter". Taken because no data set of several real units could be sourced tonight without inventing named units; the fit machinery is built and tested, so each set replaces its parameter with no code change. Is a set seeded partly from memory (flagged `verify`, as `materials.ron` was) acceptable to start, or only sourced rows?
3. **The tank's skirts are part of the tank** (out to each head's tip, so the outer shape is a cylinder and stages stack ring to ring), sized as unpressurised shells. Alternative: skirts as separate shell parts.
4. **One safety factor** per tank or shell, on ultimate strength under pressure and on the limit load (answer 9 names one). Real practice often uses separate burst and structural factors.
5. **Science levels 0-3** read as about 1960, 1980, 2000 and today's best (E), on F4 (cells), F5 (pressures) and F6 (sizes, gauges), until the career sets the scale.
