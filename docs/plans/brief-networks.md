# Brief: NETWORKS, property tables, the solver kit, fluids and the engine boundary (2026-12-07 night onward)

Agent: NETWORKS (Opus). Follows [agent-rules.md](agent-rules.md). Sim builds in the shared `CARGO_TARGET_DIR=target/agents/sim` (PARTS and FLIGHT use it too; cargo's lock takes turns). Wrap at about 300k tokens: commit, write the State below, stop; a successor continues from this file.

## Goal

The interior physics of the new craft model (D133), built on the design in [network-solvers.md](../technical/network-solvers.md) (2026-12-07, PHYSICS) with the owner's answers to its questions ([interview-2026-12-07.md](interview-2026-12-07.md) section D; every unanswered question takes its default). This week: fluids and engines promised, power and loads targeted, thermal additions and data a stretch (answer 55, cut order in the [plan](week-2026-12-07.md) section 6).

The networks read `sim::craft_model::network` netlists (answer 84: the procedural model is on the critical path; no adapter onto today's `ShipDef`).

**The engine boundary is a placeholder for CRUCIBLE** (answers 7, 45, 46). The owner's engine simulator (`~/inquiry-project`, a 2D axisymmetric reacting-flow model; read-only for you) will become "THE integrated tool that the game uses to find out how a procedural engine performs" in about two months. This week "any placeholder is fine": CEA 3.3.4 thermochemistry tables plus per-design algebra. Shape the boundary so CRUCIBLE can replace the placeholder without touching the networks ("generally compatible", not a hard requirement). From CRUCIBLE's `VISION_SCOPE.md` ("The system boundary") and `TECHNICAL_PLAN.md`:
- **CRUCIBLE's inputs:** the chamber and nozzle's axisymmetric geometry, and each supply (composition, thermodynamic state, a flow that can respond to chamber pressure), the igniter, the walls and cooling, and the valve schedule.
- **CRUCIBLE's outputs:** chamber pressure, thrust, Isp, c* and wall heat flux, over a startup transient and then steady operation. The owner calls this "a startup profile and then a constant behavior table".
- **The split:** CRUCIBLE does not simulate pumps or valves. They stay on the fluid network.

## Read first

1. `CLAUDE.md`, [agent-rules.md](agent-rules.md), the Gotchas in [HANDOFF.md](HANDOFF.md).
2. [network-solvers.md](../technical/network-solvers.md) (all of it) and [brief-physics.md](brief-physics.md) (the spikes' measurements and where their code is).
3. The spikes' code and data, in the lead's scratchpad: `/private/tmp/claude-501/-Users-ben-sunscatter/75f9a899-87ee-47f6-858e-90d6c67063ba/scratchpad/physics/` (`scripts/gen_tables.py`, `scripts/gen_cea_table.py`, `spikes/fluid-tables/` with the table runtime and `src/bin/kestrel.rs`, `cea/`, `tables/`, `venv-arm/`). Reuse it; it is not in the repo.
4. `crates/sim/src/craft_model/network.rs` and the fixture `craft_model/small/` (the netlists you solve); `data/fluids.ron`, `data/propellants.ron` (today's data).
5. CRUCIBLE (read-only): `~/inquiry-project/VISION_SCOPE.md` (the system boundary section) and what `TECHNICAL_PLAN.md` says the engine produces.

## What you own

`tools/tables/` (new; Python pinned with `uv`, like `tools/us76_table.py`), `data/tables/` (new; with a manifest of hashes), new sim modules `sim::props` and `sim::net` (and the fluid and engine elements under it; names must not collide with today's `sim::fluids` or `systems::plumbing`), `craft_model/network.rs` (small hunks, only what the solvers need; PARTS owns the rest of `craft_model`), `docs/technical/network-solvers.md` (status lines and what changes), the `docs/owners.md` rows and `docs/systems/propulsion.md` for what you build. One-line hunks only in `crates/sim/src/lib.rs`. No new workspace dependency.

## Tonight, in order

1. **Tables.** `tools/tables/` generates `data/tables/` from CoolProp 8.1.0 and CEA 3.3.4 (answers 43, 45): helium, nitrogen, oxygen as the first fluids; the LOX/kerosene combustion table (thermochemistry only, answer 46; equilibrium, frozen kept for checks, answer 47). **Fuels as a general class** (answer 44, the owner leans "towards generalization"): a liquid fuel defined by published property curves plus a reference equation of state for the pressure dependence, so a new fuel is data; RP-1 is its first instance (E). Keep the committed tables small (the spike: 4.0 MB full, 1 MB at half resolution); say the size and the error.
2. **`sim::props`**: interpolation with libm only and fixed iteration counts; golden tests against the generator's values; **a cross-machine hash test** (a fixed point set, its FNV hash asserted) that runs in CI on macOS and Windows (answer 56). backhouse is online again (`ssh backhouse`, Linux via `wsl -d Ubuntu`; CLAUDE.md's rules): run the hash there on Linux too and record it.
3. **The solver kit** (`sim::net`): backward Euler in conserved variables, Newton with deterministic stopping and a deterministic step-halving rule, events located at roots inside the step (answer 49), dense LU for small blocks. Table tests.
4. **Fluids on the netlists**: gas volume, tank compartment (one liquid layer, ullage of pressurant and vapour), line with inertance, orifice, valve, regulator, relief. Mass and energy conserved to round-off (flux-form update; the spike's drift was 4.9e-15). Tests: a blowdown on the `small` fixture's netlist; the same bits twice; chunked equals single pass. **A contract test**: every element model name used in `data/craft_model/` and the fixture is one the solvers know (PARTS writes those files).
5. **The engine boundary**: write it into `network-solvers.md` (inputs, outputs, the transient states, what maps to CRUCIBLE's inputs and outputs) and build it in code with the CEA table behind it; the c* efficiency is the design's own rated value, bounded by the field level (answer 8a). The gas generator's gas from a labelled stand-in (answer 48).
6. If reached: **a pressure-fed engine burns** in a sim test on a generic pressure-fed stage (a design from the catalogue or a test design, not Kestrel's numbers), from tank to thrust, conserving mass.

Later (successor): the gas-generator cycle with similarity-scaled pump and turbine maps (E, answer 57) and the regen jacket (Bartz, answer 58); then power as a nodal circuit, thermal additions, sparse loads (answer 52), data as events.

## Rules that matter here

- Rates by state, never by warp (answer 50); warp never reaches the physics (session 2's A, answer 66).
- Determinism (CLAUDE.md rule 2): no `mul_add`, libm through `sim::math`, sums in a fixed order.
- Every law a pure function with a table test; every number labelled (measured, derived, guessed) in docs.

## State

- 2026-12-07 18:30: brief written by the lead. Not started.

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)
