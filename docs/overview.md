# The whole simulation: scope, systems, and how they connect

*Written 2026-12-07 for the evening design session. Sources: [vision.md](vision.md), the scope reassessment ([scope-2026-11.md](plans/scope-2026-11.md), the owner's 68 answers), the game-layer interview ([interview-2026-11-05-game-layer.md](archive/interviews/interview-2026-11-05-game-layer.md)), decisions D001-D136, the system docs ([systems/](systems/README.md)), the craft data model ([craft-data-model.md](technical/craft-data-model.md)) and the network solver design ([network-solvers.md](technical/network-solvers.md)). Status words as in [process.md](process.md): **design** (written, not built), **skeleton** (built and tested, not doing the whole job), **playable** (does its job under tests), **open** (not designed). Where this page and a decision disagree, the decision wins until the owner changes it; the known conflicts are listed in section 8.*

## 1. What the game is

Sunscatter is a real-scale spaceflight, mission-design and logistics simulator. It aims to be a professional-grade tool and a game for "crazed space nerds", with equal weight (scope answer 2). It should be credible for trajectory and Δv design, vehicle sizing and trades, how subsystems behave over a mission, and ascent, entry and landing dynamics. It is not meant to be credible on exact hardware or assembly details.

The player founds an aerospace company in 2030 and grows it from Earth into the nearest 100 light-years over at least 10,000 years (scope answers 21, 23). A sandbox mode has everything unlocked. The loop, in the owner's words: design, simulate, iterate, and fly live (answer 33). Around that sit the company, its science, its factories and its logistics. The player's own AI agent drives the same game through MCP, with strict parity: it can do what the player can do, and see what the player sees (D044, answers 33, 39).

Three rules shape everything below:
1. **Nothing contradicts science** (pillar 1). Real scale, N-body gravity everywhere, no spheres of influence, light-speed delay. Engineering may be abstracted, never falsified.
2. **Fidelity by consequence** (answer 6). Each quantity is modelled at the level where its error stops changing mission outcomes.
3. **The same course of events at every warp** (D129, D142). Warp changes only how fast the simulation runs, never what happens. Only player input changes the course of events.

**The order of what matters** (D144, owner 2026-12-07):
1. the physical craft model, with its motion and warp;
2. "the rest of the physics that the craft interfaces with: planets, radiation, space";
3. software and guidance;
4. the game layer.

The exterior physics (the whole Solar System, collisions, clean decoupling, part destruction and heating) is "probably 50%" of the physics, and the craft's interior networks are the other half.

## 2. The core principle: procedural parts, physics derives everything

**A craft is built from generic part types whose behaviour is derived from their parameters by universal laws. A real rocket is a test case for those laws, never their source** (D125, D130, D131, D134; owner, 2026-12-07: "procedural part based, NOT blindly based on a real rocket's parameters").

**The parts model comes first, and real rockets are built from it as a player would build them** (D137, owner 2026-12-07):
- The owner: "build the parts model FIRST, only MINORLY optimizing for the falcon 1. THEN we BUILD the falcon 1 LIKE A PLAYER WOULD".
- A type has ranges, and a premade part (a Merlin-like engine, say) is a design at a point in those ranges.
- A real vehicle is a craft file that picks catalogue parts and sets their parameters. It may come out "slightly off of published values"; the point is "a solid parts system for THIS regime of engineering: small multi stage LEO rockets".
- Every part and component has a mass from its type's law: physics where it exists, a correlation fitted across many examples where it is thin (D138).

### 2.1 Type, design, unit (D130)

- **Type**: a class of part or component (a cylindrical tank, a pressure-fed chamber, a ball valve, a lithium-ion cell pack). It is data that composes a few Rust building blocks: a shape builder, a list of parameters with their classes and ranges, mount surfaces and ports, component slots, the network elements it adds, its failure modes, and the laws that turn parameters into properties. New physics is new code; a new type is new data (ruling 3).
- **Design**: one point in a type's parameter space, chosen by a designer (the player, a built-in design, or a supplier). Geometry is fixed by the design; production choices (material grade within a family, components, insulation) can change between builds; operational values (fills, set points) are set before or during flight (D131). Its rated performance and its spread come out of the laws, not out of a table.
- **Unit**: one built object. It carries its serial, a seed, its drawn variation (strength, flaws, life constants) and its wear. Two units of one design differ the way two real welds differ.

### 2.2 What the designer chooses, what the physics derives, what real data does

The table is the intended model (status: design, except where noted). The left column is what a designer sets; the middle is what the laws produce; the right is the only job a real vehicle's numbers have.

| Type | The designer chooses | The laws derive | Real data's role |
|---|---|---|---|
| Propellant tank | diameter, barrel length, dome shape, wall material, design pressure, safety factor, common bulkhead or not, insulation | wall thickness (hoop stress, minimum gauge, axial buckling with pressure stabilisation), volume, dry mass, ring load capacity, heat leak | a stage's published dry mass checks the derived mass (D134) |
| Structural shell (interstage, skirt, adapter) | diameter, length, material, stiffening | wall and stringer sizing against the loads it must carry, mass, stiffness | as above |
| Pressurant bottle (a component) | volume, pressure, liner and overwrap | mass from the vessel's pressure-volume-to-weight law, burst pressure | published bottle masses check the law |
| Chemical engine chamber and nozzle | propellants, cycle, chamber pressure, mixture ratio, throat area, area ratio, cooling scheme | thrust and Isp from combustion tables (CEA now, CRUCIBLE later: D139) times modelled losses, mass flow, wall heat flux (Bartz), chamber and nozzle mass from wall sizing | published thrust and Isp calibrate one stated efficiency per engine, logged |
| Turbopump and gas generator (components) | pump heads and flows from the cycle, shaft speed | turbine power from the pump power balance, gas-generator flow, mass from a power-scaling law (E until sourced) | published engine mass and flow check the result |
| Lines and valves (components) | diameter, routed length and bends, material, actuator | pressure drop, response time, mass, power drawn | none needed |
| Battery (component) | cell chemistry, cells in series and parallel | voltage curve, capacity, internal resistance, heat, mass | chemistry data from cell datasheets, not from any vehicle |
| Flight computer, sensors (components) | class, redundancy | power, mass, processing budget, precision (moved by science levels) | none needed |
| Separation system (components) | release kind (pyro bolt, clamp band, pneumatic latch), pusher kind and stored energy | separation velocity, tip-off, the chance and shape of a hang-up | a real separation's timeline checks it |
| Fairing | diameter, length, ogive shape, material | mass, aero, separation | as above |

Two consequences matter for the whole game:
- **The player designs at the same level as the real vehicles were designed.** A stretched tank, a different engine count, Dragon on another booster: no code changes (the generality test, scope 3.1).
- **Data trust is derived > published > estimate** (D134). A mismatch between derived and published is absorbed by one stated free parameter and written to the calibration log, never silently overridden. Missing inputs take the analogue's value, marked E (the P/D/E/U tags of [falcon9.md](vehicles/falcon9.md)).

### 2.3 Parts, components, cells, groups (D130, D132)

- A **part** is the smallest thing you place: one shape, one rigid body, one exterior, mount surfaces. A tank, an engine, an interstage, a fairing half, an RCS pod.
- A **component** sits inside a part's volume: pumps, valves, bottles, batteries, computers, sensors, seats. Components have a real 3D placement (auto-placed, movable within allowed regions) and are one level deep.
- **Cells** are finer than parts: the solvers' mesh for aero, heating and (later) structural failure. Not game objects.
- **Groups** name parts for staging, scripts and reuse ("stage 2", "Dragon"). No physics.
- Parts attach at **mount surfaces** of standard kinds (rings, hard points, truss nodes, docking and payload standards, seams). **Ports** on those surfaces are the only way a system crosses a part boundary: joining two surfaces joins their fluid, power and data ports. **Separation** is always done by components (release plus push).

Status: the types, designs, units, mounts, ports, craft file, network graphs and calibration log exist as `sim::craft_model` (*skeleton*, 7 commits on 2026-12-07, 30 tests; nothing reads it yet). The flying craft still use the old catalog of 51 vehicle-named entries (`sim::catalog`, `sim::craft`), which D136 replaces.

## 3. Every system, by layer

### 3.1 The universe

| System | What it does | Status |
|---|---|---|
| Bodies and ephemeris | 44 Solar System bodies on JPL DE440 paths fitted offline (`ephem-tool`), moon systems in barycentre frames | *playable* |
| Gravity | spherical harmonics per body, felt on every force path (D090) | *playable* |
| Atmospheres | Earth's US76 to 1,000 km; Venus, Mars, Titan near-surface; each names its gas | *playable* |
| Weather and climate | climatology from an offline GCM per world plus seeded systems (D113, scope 3.4) | *design*, frozen |
| Terrain and surfaces | heightmaps plus procedural detail, physical (what you touch is what is drawn) | *playable* |
| Water | oceans are solid today; a calm sea with slamming, added mass and buoyancy next | *design* |
| Light and radiation environment | star flux, eclipses; planetary albedo and infrared on craft not built; radiation dose and upsets open | light *playable*, the rest *open* |
| Debris environment | collision risk from a flux model of old debris, not tracked pieces (scope 3.5) | *open* |
| Beyond the Solar System | a 100 ly star catalog, real where verified, generated where not; relativity, stellar motion, interstellar medium | *design* |

### 3.2 Motion and time

| System | What it does | Status |
|---|---|---|
| Frames and precision | f64 positions in a frame tree; precise differences through the lowest common ancestor (rule 3) | *playable* |
| Trajectories | stored segments are the truth; coasts by DOP853, burns tick by tick; the renderer never integrates (rule 4) | *playable* |
| Coasts and limbo | perturbed coasts for many craft with their systems on coast laws (D119) | *playable* in `sim` |
| The 10 km bubble | craft near a live craft fly together, collide | *playable* in `sim` |
| Warp and the scheduler | today: a fixed 20 ms live tick and a 60 s systems lattice; proposed: warp never reaches the physics, a canonical epoch grid, exact laws per subsystem, events at roots, quiescence certificates (session 2's architecture A-H) | today *playable*; the new scheduler *design*, session 2 undecided |
| The event queue (alarm clock) | one queue every system posts to: scripts, burns, windows, deadlines, design programs, factory output, thresholds, comms passes, failures; warp runs to the next event (game-layer answer 18) | *design* |
| Navigation | the planner (closed-loop planned burns, D126), landing prediction, closest approach, Lambert first guess | *playable* except Lambert (*skeleton*) |
| Time | TDB for physics, each craft keeps proper time | *playable* |

### 3.3 The craft: physical systems

All of these run on one craft built from parts (D121), with one state per vessel.

| System | What it does | Status today | Target (D133, network-solvers.md) |
|---|---|---|---|
| Geometry, cells, mass | shapes, the cell mesh, volume grid, mass properties | *playable* (old catalog) | kept; fed by the new build |
| Fluids | tanks, ullage, pressurant, lines, valves, pumps, boil-off | *playable* lumped model (`systems::plumbing`) | a finite-volume network with properties from offline tables (CoolProp-generated), two-phase tanks, a few stratification layers, a slosh pendulum |
| Engines | thrust, start, tail-off, gas ingestion, cavitation | *playable* with a published-data map (`systems::propulsion`) | a chamber table (CEA thermochemistry, a placeholder until CRUCIBLE; D139) inside the fluid network; turbopumps and gas generators on a power balance; regen jacket and ablative walls on the fluid and thermal networks |
| Power | buses, batteries, arrays, load shedding | *playable* in watts | DC nodal circuit solve: wire resistance, battery equivalent circuits, array I-V curves, brownouts |
| Data | `Knowledge` from sensors | *playable* | links with bandwidth and latency; computers abstracted to processing, storage, power, bit flips |
| Thermal | skin cells and interior nodes, implicit solve | *playable* | same solver plus component nodes, contact conductance at joints, view factors |
| Loads and structure | joint loads exact for a rigid body on a tree; ring checks | *playable* | sparse stiffness graph: loads at every joint and margins per part section, redundant paths handled |
| Aero | cells by regime, boundary layer, shock layer, blackout | *playable* | kept; offline CFD tables per shape class later |
| Contact | ground, craft-to-craft, legs and crush cores | *playable* | kept; water added |
| Mechanisms and separation | legs, fins, nosecone; decouplers | *playable* | articulated mount surfaces; release and push components with stored energy |
| Failure and breakup | fates from hazard, temperature, vibration, bursts | *playable* | every failure from a modelled cause; breakup into a few fragments by mode and stored energy (D135) |
| Ablation, chutes, entry | parachutes, heat shields | chutes *playable*; ablation data present, not run | one ablation law for every heat shield (*design*) |

### 3.4 Information and control

| System | What it does | Status |
|---|---|---|
| Sensors and knowledge | the player, the agent and the craft's own software see only what working, powered, linked sensors measure (D106) | *playable* |
| Layer 1: each part's own logic | controllers, relief valves, fail-safes, life support; enough to coast for months (D128) | *skeleton* (several built) |
| Layer 2: the ship computer | programs the player or a vehicle ships with: sequences, holds, planned burns, guidance; every automation a switch (D126); WASM later (D043) | *skeleton* (native Rust; no ascent guidance exists) |
| Layer 3: the external agent | the player's AI through MCP, as the player | *playable* |
| Comms | ground sites, link budgets, relays, light delay; commands from the nearest mission control (D034) | *playable* (D034's routing not built) |
| Guidance | planned burns closed-loop (*playable*); ascent guidance, landing guidance, entry guidance | ascent and the rest *design* or *open* |

### 3.5 Crew

| System | What it does | Status |
|---|---|---|
| Cabin air and life support | gas law, BVAD rates, scrubber law, stocks | *playable* |
| Limits | doses per hazard (acceleration, radiation, O₂, CO₂), threshold drawn per person (D116) | *design* (injuries still built) |
| Skills and tasks | minimal by owner's choice (answer 36) | *open* |

### 3.6 The company and the world around it (game layer)

All *design* or *open*; nothing here is built. The parts of it that touch the physical model are in bold.

- **Science** (scope 5.1, 5.2): 15 fields with levels on S-curves toward physical limits; **levels move the in-universe parameter ranges of types**; nodes unlock new kinds (a part class, a material, a cycle); TRL grows by test campaigns; data products are made by instruments and must be downlinked; knowledge lives per site and travels at light speed.
- **Design programs** (D131, game-layer 20): cost and time from complexity x novelty x (1 - similarity); **a program turns a design into a rated design with its spread, plus a recipe**; staff limit parallel programs. Testing is inside the program, no test stands (game-layer 11).
- **Manufacturing** (scope 5.2): **units drawn from the design's spread at manufacture**; Wright's law per part type lowers cost and defects.
- **Industry and logistics** (scope 5): process chains with short recipes, one inventory per body, goods move only by real flights, in-space infrastructure is physical. Stations and colonies use the component model without placement.
- **Contracts and money** (game-layer 7, 10, 12): customers post specs and deadlines, you bid; every piece of hardware, program, facility and person costs money; failures bring investigations that use only what your sensors recorded.
- **Facilities** (game-layer 21): abstract buildings with capacity, cost, build time, upkeep, location.
- **Other organizations**: scripted, mostly offering contracts (answer 35).
- **Modding**: data-first; edits inside in-universe ranges are free, outside them a declared mod (answer 56).

### 3.7 The interface and the tools

| System | What it does | Status |
|---|---|---|
| Flight view, staging, part cards, menus, systems screen | the current interface | *playable*, frozen (scope 4) |
| The part view | isolate a part, its components, their graphs, layer by layer (answer 14) | *design* |
| The craft editor | placing parts by constraint or coordinates, a visual editor later (D102) | *open* |
| Map view, planner, tracking | per-object map, burn planner, apsides | *playable* |
| Saves | state only, no static data (D063) | *playable* |
| MCP and the headless game | the only way an agent reaches the game; mission tests flown headless (D122) | *playable* |
| Offline generators | ephemeris, assets, and (new) fluid-property and combustion tables | ephemeris and assets *playable*; tables measured in a spike |

## 4. How the systems connect

### 4.1 One live craft, one step

The order inside a step (ruling 31, network-solvers.md section 8). Everything is a function of the craft's state and the epoch, never of the warp.

```
  the world at this epoch: gravity, air, sunlight, terrain, other craft nearby
        |
        v
  sensors --> Knowledge --> layer 2 programs, the player, the agent (via MCP, light-delayed)
   ^                                   |
   |                                   v  commands
   |                        layer 1: each part's own logic
   |                        (engine controllers, regulators, relief, fail-safes)
   |                                   |
   |      networks, in a fixed order:  v
   |        1. data      messages and readings up to this epoch
   |        2. power     bus voltages with the loads as commanded
   |        3. fluids + engines, one solved block per sub-network
   |                     (tanks, lines, valves, pumps, chamber, turbopump shaft, regen jacket)
   |        4. thermal   at its own rate: wall and component temperatures
   |        5. loads     joint loads and margins from thrust, aero, pressure, inertia
   |                                   |
   |                 thrust, mass, CG, inertia, heat
   |                                   v
   +------------ rigid-body motion: gravity + thrust + aero + contact, integrated
                                       |
                                       v
              events located at their roots inside the step:
              thresholds, valve limits, contact, a margin below zero, a fate reached
                                       |
                                       v
              separation, breakup into fragments, new vessels, warp stops, alarms
```

### 4.2 What each system hands to which

| From | To | What crosses |
|---|---|---|
| World | motion, aero, thermal | gravity, air density and composition, sunlight, eclipse, terrain height |
| Motion | aero, thermal, crew, loads, sensors | velocity through the air, attitude, accelerations, position (for comms and light) |
| Data | software, comms | sensor readings, commands, telemetry with latency |
| Software (layers 1-3) | power, fluids, engines, mechanisms, separation | switch states, valve commands, throttle, gimbal, ignition, release |
| Power | fluids and engines, data, thermal | electric pump and valve power, computer and sensor power, heater power, I²R heat |
| Fluids | engines, thermal, mass, loads, crew | inlet pressure, temperature and flow; boil-off; propellant mass and position; tank pressure on walls; cabin gas |
| Engines | motion, loads, thermal, fluids, visuals | thrust vector, wall heat flux, propellant consumed, exhaust state (plume) |
| Thermal | fluids, power, materials, failure | wall heat into tanks (boil-off), battery temperature, material strength at temperature, over-temperature |
| Aero | motion, loads, thermal | forces and moments, pressure distribution, heating per cell |
| Loads | failure | margins per joint and part section |
| Failure | structure, motion, everything | broken parts become fragments with their components; a failed component damages its host (D135) |
| Comms | the player, the agent, mission control | what is known on the ground, and when; when commands arrive |
| Crew | software, the warp stop | doses and air state; a risk to the crew stops warp (D128) |

### 4.3 Across time: live, coasting, inactive

- **Live** (physics warp): in air, under thrust, near another craft. Every network steps on the craft's tick; warp only sets how many ticks run per frame (1x is enough for full physics, game-layer answer 3).
- **Coasting**: the same craft, with its quiet subsystems on exact or coast laws (D119): tanks boil off, batteries drain, temperatures relax toward orbit-averaged equilibrium, all with events located exactly.
- **Inactive**: every craft still runs its own software and physics; there are no outcome distributions (answer 40). A craft whose route depends only on the bodies can be computed ahead independently (answer 47).
- **The rule that binds them** (D129): a craft's model is chosen by its state, never by the warp. Where a model cannot give the same events at high warp, the warp is restricted, not the model. The warp spike (2026-11-03) showed bit-identical events at 1x to 100,000x on five cases with this scheme (measured); session 2 is to settle it as decisions.

### 4.4 Across craft

The 10 km bubble (contact, docking, debris from a breakup); comms relays and light delay; logistics routes (real flights carrying real cargo); the debris environment as a flux.

### 4.5 Between the physical model and the game layer

```
  science levels ----> parameter ranges of each type (what designs are possible)
  science nodes -----> which types, materials and cycles exist
  design program ----> a design: geometry fixed, rated performance and spread, recipe
  manufacturing -----> units: drawn strength, flaws, life constants; cost by Wright's law
  flight ------------> data products (downlinked at light speed) ----> science
  failure -----------> investigation from recorded sensor data ----> delta design program
  contracts ---------> money ----> programs, hardware, facilities, people
```

## 5. What exists, in one view

Measured 2026-12-07: about 122k lines of Rust. Built and *playable*: the universe (except weather, water, other stars), motion (except the new scheduler), the old craft model with its subsystems, sensors and knowledge, comms, MCP and mission tests, the interface (frozen). *Skeleton*: the new craft model (`sim::craft_model`), layer 2 software, the warp stop's bare minimum (proven over 90 days at 1x and 10⁵x). *Design*: the five networks at the spec's fidelity, the engine boundary, the new scheduler, the part view, the science system, design programs, manufacturing. *Open*: the career's economy and industry, colonies, crew beyond limits, interstellar content, radiation.

Measured in the spikes (network-solvers.md sections 13-15): property tables from CoolProp give the same bits on arm64 and x86_64 (Rosetta on this Mac; real Linux and Windows not yet run), CoolProp at runtime does not; CEA 3.3.4 is open source and matches Sutton's LOX/RP-1 point to 15 K; Kestrel's pressure-fed system as a 12-unknown network burned to depletion with the same state hash on both chips, uncalibrated (35 kN against 30.7 kN published).

## 6. The hard problems, ranked

1. **Warp invariance with real networks.** Proven on toy cases; not yet with a real-shaped network, interacting craft, or across machines. The scheduler is undecided (session 2).
2. **Laws that are universal yet honest.** Some properties have clean physics (tank walls, combustion, pressure drop); some do not (turbopump mass, avionics mass, valve timing). Where physics is thin, the law must be fitted across many real examples, never one vehicle, and labelled.
3. **Data for the components.** Pump maps, gas-generator gas, regulator behaviour: thin in the open literature (falcon1.md section 11).
4. **Scale.** 5,000 parts live; 10 craft at 100,000x; a breakup into hundreds of pieces at 10 fps or better (scope 3.5). Not met by the old model.
5. **Routing.** Lines and wires routed inside parts set mass, pressure drop and resistance (answer 15). Not designed (session 3).
6. **The game layer's balance.** The science system, design programs and economy are designed in outline only.

## 7. Where v0.2 stands

The redefined v0.2 (scope section 6, answer 49):
1. A small launcher (Falcon 1 Flight 4, D137) built only from generic types and parameters flies to orbit, close to its published ascent rather than exact, its internals visible in the part view.
2. Falcon 9 and Dragon rebuilt on the same types, plus the composability test.
3. One probe (New Horizons or DART) flies its mission profile.
4. The warp and scale benchmarks pass.
5. The ship software those vehicles need ships with them, kept minimal.

This week's plan targets item 1 and the foundations under 2-5: [week-2026-12-07.md](plans/week-2026-12-07.md).

## 8. Conflicts with canon

Settled 2026-12-07 by the owner's answers (interview answers 4, 72, 82, 83; decisions D137-D146):
- the older entries were rewritten in favour of D130-D136 (D027, D063, D100-D105);
- v0.2 was redefined (D117, D123, the vision's roadmap);
- the scale numbers were replaced (D081, D121);
- D127's fixed rate became the canonical grid (D142);
- Falcon 1 became the first calibration vehicle (D134);
- properties come from offline tables (D140);
- the vision's numbers were updated.

None is known to be open.
