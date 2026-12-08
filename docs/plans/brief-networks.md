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
- 2026-12-07 night (NETWORKS): steps 1-5 built, step 6 reached in a sim test. Commits: ab3de2b (tables, `sim::props`), 2dc97ae (`sim::net`), 0dfe4eb (docs), and the hand-off commit after them (owners rows, the depletion test's diagnostics). Details and every measurement: [network-solvers.md](../technical/network-solvers.md) section 17 (section 7.0 for the engine boundary).
  - **Tables:** `tools/tables/gen.py` (uv, PEP 723 pins) writes `data/tables/` in 15 s: helium, nitrogen, oxygen (saturation, vapour, gas, compressed liquid), RP-1 as the first instance of the liquid-fuel class (published curves plus n-dodecane's pressure dependence, E), the LOX/RP-1 CEA table (equilibrium and frozen at the throat). 2.61 MB. Worst errors at off-node goldens: gas p 1.2e-5 (O2) to 2.1e-4 (He at 13 K, N2 near critical), saturation 1.5e-7, LOX density 5e-8, RP-1 density 1.5e-5, CEA c* 5.7e-5, T_c 1.0e-4, Isp 6.4e-5.
  - **`sim::props`:** Hermite with libm only, fixed Newton counts; flashes (gas, liquid, ideal mixture of real gases). Hash test over 15,400 values: `38f6dd360cb4f2f4`, the same on arm64 macOS (rustc 1.98.1) and x86_64 Linux on backhouse (WSL, rustc 1.93.1). The first Linux run differed in one group: RP-1's `t_sat` made NaNs on a flat stretch of its curve, and NaN bits differ between ARM and x86; fixed, and the hash test now fails on any non-finite value.
  - **`sim::net::kit`:** dense LU, Newton (FD Jacobian at 1e-5 of scale, rows equilibrated), halving, Illinois roots; table tests.
  - **`sim::net::fluid`:** fluids on the netlists (hubs from joined ports; volumes with a liquid and real-gas ullage; lines with inertance and friction; valves, orifices, regulators, reliefs, vents, cold-gas thrusters as vents; orifice flows as unknowns); flux-form conservation (helium drift 0 to 1.8e-15; propellant lost equals burned); same bits twice; chunked equals single pass; the contract test over the fixture and `data/craft_model/` (PARTS's `tank_compartment`, `gas_volume`, `cold_gas_thruster` accepted).
  - **`sim::net::engine`:** the `ChamberModel` boundary (supplies in; c*, thrust, Isp, exit state out; startup profile then steady), its CRUCIBLE mapping, and the CEA placeholder (rated η_c*, divergence from geometry, ambient term).
  - **Step 6:** a generic pressure-fed stage (hand-drafted netlist, test values) burns 20 s from the bottle through the regulator and tanks to thrust: Pc 1.056 MPa, 34.8 kN, Isp 313.5 s; its state hash `755d7b03a4deccc3`, the same on macOS and Linux. Engines rated by thrust alone (PARTS's catalogue) get their flow from the boundary (`rated_flow`).
- **Left, in order** (NETWORKS's list, superseded by NETWORKS-2's below): (1) the burn to depletion (`stage_burns_to_depletion`, `#[ignore]`) stalls at 34.24 s: Newton cycles on the manifold-to-RP-1-ullage orifice's laminar flow; a backtracking step only moved it to 38.30 s (not committed); diagnosis and suspects in network-solvers.md section 17.4; then make the liquid-low event routine; (2) the generic launcher's fluid network (`the_generic_launcher_assembles`, ignored): PARTS needs a regulator or valve between each pressurant bottle and its ullage, and PARTS was rebuilding the engine type at the end of the night (the test then stopped at the chamber's missing `exit_radius`): read the new engine's parameters in `specs_from_built`; (3) with FLIGHT: thrust and propellant from `FluidNet` in the vessel's tick for a `craft_model` build (`specs_from_built` already reads PARTS's catalogue names; the bottle's gas and the tanks' fills need their initial `Fill` from the build); (4) tank heat transfer (walls, the interface: boil-off, condensation, pressurant collapse); (5) the regulator's lag, relief events, check valves; (6) analytic Jacobians; (7) the gas-generator cycle (similarity pump and turbine maps E, the shaft, the gas generator's stand-in gas, answer 48) and the regen jacket (Bartz, answer 58); then power, thermal additions, loads, data.
- `docs/owners.md`: rows for `sim::props`, `sim::net::kit`, `sim::net::fluid`, `sim::net::engine` added.

- 2026-12-07 night (NETWORKS-2), in the lead's order:
  1. **The stall: fixed** (304b0cd). Cause: a trace of oxygen (about 1e-20 kg, Newton's round-off) in the RP-1 tank's helium ullage was read at the property table's density floor, adding about 75 Pa; Newton flipped it on and off. Below the tables' lowest density a gas is now ideal (`sim::props`). The stage burns to RP-1 low at 344.75 s (17,238 steps, 3.99 iterations a step, lost equals burned, helium drift 7.4e-15), the same bits in one call and in 0.5 s chunks; a short load does it routinely, with a shutdown after. **The time series for the owner: `/private/tmp/claude-501/-Users-ben-sunscatter/75f9a899-87ee-47f6-858e-90d6c67063ba/scratchpad/networks2/depletion.csv`** (every 0.5 s: t, Pc, thrust, Isp, O/F, each tank's ullage pressure and liquid mass, the bottle's pressure and temperature, Newton iterations a step; regenerate with `NET_CSV=<path> cargo test -p sim -- --ignored stage_burns_to_depletion`). It shows the regulator holding 1.29 MPa until about 265 s, when the bottle (cooled to about 90 K by blowdown, no wall heat yet) can no longer feed it, then a blowdown to 0.93 MPa.
  2. **The gas generator's stand-in table** (0452d96): Huzel and Huang's fuel-rich LOX/RP-1 gas (SP-125), through a 2026 thesis's table; `sim::props::standin`.
  3. **The launcher's network assembles and the gas-generator cycle runs** (network-solvers.md 17.5): `specs_from_built` reads `BuiltPart::value` and component `derived` values and sizes injectors at ṁ = Pc·A_t/(η_c*·c*); pumps and turbines on similarity maps (E), the shaft inside the turbopump (D146), the gas generator as a chamber whose products drive its turbine; valves stroke at their actuators' rates; Newton has a deterministic line search far from the root; open duct ends vent overboard. The launcher: 97 fluid elements, 184 unknowns, 6 shafts. Its first stage burns (2 s at sea level): five engines at Pc 4.86 MPa, 76.5 kN each, 382.6 kN in all, shafts at 93 % of design, lost equals burned. **Its main O/F is 1.875 (design 2.3): no regen jacket on the network yet**, and the fuel pump was sized for one.
  4. **Power as a nodal circuit, begun** (network-solvers.md 17.7, *skeleton*): `sim::net::power` on the Power netlist (batteries with their charge as a state, constant-power loads, wires, joined ports), brownouts located at their roots; the operating point within 1e-6 V of an independent solve, energy conserved, chunked equal to single pass. **The generic launcher's six engine controllers have no power path from its battery** (a PARTS gap: no power routing to the engines' power ports).
- **Left, in order** (NETWORKS-2's successor):
  1. Record the pressure-fed stage's new hash on backhouse Linux (it moved with the injector sizing and the valve strokes; see the test).
  2. A pressure-fed upper stage from the catalogue (the launcher's upper stage is a gas-generator engine; `engine-30kN-pf` needs a tank designed above 1.2 MPa and a bigger bottle): a test variant, or PARTS's design.
  3. **Power, on to replacing `systems::power`** (the lead's order, 2026-12-07 21:30): solar arrays (`systems::power::solar_output`'s geometry), converters, switches and fuses (I²t events), a charger, battery heat into thermal, a battery's own cut-off; the quiet law (charge linear between events, D119); FLIGHT's bridge calling it with the fluids; then `powered()` from the solved buses.
  4. The regen jacket: its stations' hydraulic drop first (it balances the gas-generator engines' mixture ratio), then Bartz heat flux (answer 58) and the wall cells.
  5. The gas generator's exhaust thrust and the engine's Isp over both flows; the start sequence as the engine controller's layer-1 logic (D128) with a starter (cartridge or spin gas) instead of `spin`.
  6. Tank heat transfer (walls, the interface: boil-off, condensation, pressurant collapse; the bottle's wall would hold its helium warmer than 73 K), regulator lag, relief events, check valves, NPSH and cavitation.
  7. Speed: the first stage's island (about 140 unknowns) costs several ms a step with a finite-difference Jacobian; a coloured Jacobian or analytic rows next.

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)

1. **RP-1's heat capacity and viscosity** have no free source here: taken as n-dodecane's at the same reduced temperature (E). `data/fluids.ron`'s 1,880 J/(kg·K) (marked unverified) is about 13 % under dodecane's 2,159 at 282 K (CoolProp, measured). Only the inlet enthalpy and heat budgets feel it.
2. **The startup profile** until CRUCIBLE gives one: half the c* efficiency at ignition, full after 0.1 s (E). The real start transient comes from the valves on the network.
3. **Defaults where a design is silent** (each E, overridden by a design's own value): c* efficiency 0.95; mixture ratio 2.3; injector sized for a 20 % drop of Pc at the rated point; a ball valve's Cd 0.9; a cold-gas thruster's throat from its thrust at a 1 MPa plenum with C_F 1.5.
4. **Newton's Jacobian** is by finite differences this week (step 1e-5 of each unknown's scale, measured to converge in 3-4 iterations); the analytic one from the tables' derivatives comes later for speed.
5. **The fixture's engine** (`craft_model/small`: 100 kN rated, Pc about 5 MPa) sits on a tank rated to 0.6 MPa with no pump, so its blowdown burns at 0.48 MPa. Fine for the solver's tests; PARTS's catalogue may want an engine's feed type (pressure-fed or pumped) checked against its tanks.
6. **A pressurant bottle routed straight to an ullage** (PARTS's generic launcher): the solver refuses two volumes on one net rather than invent a regulator. Taken: the catalogue should carry the regulator (a component, like the valves); until then that craft's fluid network does not assemble.

7. **Valve stroke times** by kind (E, guessed: ball 0.3 s, butterfly 0.2 s, poppet 0.05 s) until the valve type states its actuator. A command now takes effect over the stroke (`FluidState::stroke`), so a shutdown has a tail-off (3.1 kg on the short stage).
8. **Turbopump numbers not in its design** (each E): turbine efficiency 0.5 at design (a turbopump may state `turbine_efficiency`); pump curves with a shut-off head 1.15 and a shut-off torque 0.45 of design; the rotor's inertia from 30 % of the turbopump's mass at half its envelope radius.
9. **A gas-generator engine's start** in the tests: the shaft spun to design speed by a start that is not modelled (a cartridge or spin gas, E), the valves commanded open, the chamber and gas generator lit 0.1 s later once propellant flows. The engine controller's own sequence (D128 layer 1) and a starter component come later.
10. **The gas generator's gas** is published (Huzel and Huang, SP-125) but read through a secondary source (a 2026 ITU thesis's Table 3.2); one misprinted gas constant was replaced by its neighbours' mean. To check against SP-125 itself.
11. **The regen jacket is missing from the network**, so the gas-generator engines run fuel-rich (O/F 1.875 for 2.3). Taken: the jacket comes as the network's own element by stations (D139, answer 58), after power; the engine type's netlist (PARTS) then routes fuel through it.
13. **Power's numbers** (each E): a lithium-ion cell's open-circuit curve (0.833 of nominal empty, 1.153 full), 25 mΩ a cell, 66 mΩ per metre of harness, a load's cut-off at 75 % of its island's battery voltage, a brownout latching the load off until an order restores it.
12. **An open duct end** (a line's end joined to nothing, like the turbine's exhaust duct) discharges overboard; an unjoined port is capped. Taken because the exhaust duct needs it and a port left open on a real stage is capped.

**Owner answers, 2026-12-07 21:15** (to the night's questions):
- The flight computer is its own component type, separate from engine controllers (one function per class, D130).
- The fairing half is a clamshell like the real one: it hinges at its base and releases along its seam. Other release options stay available as designs.
- FLIGHT-2's optional saved guidance field without a SAVE_VERSION bump is fine.
- The engine boundary's defaults (c* efficiency 0.95, mixture ratio 2.3, injector drop 20 % of Pc, all E) are accepted.
- Budget: about 12 more runs tonight at 400-500k tokens each, 2-3 at a time. Wrap at about 400k.
