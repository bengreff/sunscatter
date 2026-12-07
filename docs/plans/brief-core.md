# Brief: CORE, the craft data model's core types (2026-12-07)

Agent: CORE (Opus). Follows [agent-rules.md](agent-rules.md), except: **no pushes today** (the lead pushes tonight; the pre-push mirror would rebuild cold on a disk with 22 GB free). Target dir `target/agents/core`. The lead's uncommitted edits to `Cargo.toml`, `tools/git-hooks/pre-push` and `HANDOFF.md` stay out of CORE's commits.

## Goal

Module map step 2 (D136): the new core types of the craft data model ([craft-data-model.md](../technical/craft-data-model.md), D130-D136) as **new modules in `sim`, beside the old ones**. Nothing old changes, nothing is wired into the game. The target is full spec physics with Falcon 1 Flight 4 as the first vehicle (Friday 2026-12-11). PHYSICS designs the network solvers in parallel ([brief-physics.md](brief-physics.md)); CORE builds the graph structures they will read, not the solvers. Where the spec leaves a choice open (its section 16), CORE takes the simplest option that keeps both paths possible, marks it `// OPEN(16.n)` in the code and lists it below.

Status word: **skeleton**.

## The module layout (proposed)

One new module, `sim::craft_model` (named after the spec; a rename is cheap while nothing uses it). Today's `catalog` and `craft` are untouched; the new build feeds today's KEEP modules (`craft::mesh`, `cells`, `mass`, `volume`) through `craft::Primitive`s in craft axes.

| File | Owns | Main types |
|---|---|---|
| `param.rs` | parameters, classes, ranges by field level, the redesign rule | `Class` (Geometry, Production, Operational), `ParamSpec` {name, class, kind}, `Kind` (Number {unit, min, max}, Count, Choice, Material), `Limit` (Fixed, ByLevel {field, table}), `Levels` (Sandbox, Known), `Value` (Num, Text), `Params` = `BTreeMap<String, Value>` |
| `mount.rs` | mount kinds, the compatibility rule, surfaces, ports, port matching | `Mount<N>` (Ring {diameter, class}, PartialRing, Seam, HardPoint, TrussNode, Docking, PayloadAdapter, Articulated {motion, diameter, range, stiffness}); `LoadClass` (L1-L3); `Bind<T>` (Lit, Param); `SurfaceSpec`/`Surface` {name, frame, mount, ports}; `PortSpec`/`Port` {name, kind, medium, clock_deg, offset, terminal, umbilical}; `PortKind` (Fluid, Power, Data, Mechanical) |
| `types.rs` | part and component types | `PartType` {id, family, version, nodes, shape, params, surfaces, slots, elements, failures}; `ComponentType` {id, family, version, nodes, make, params, envelope, mass, elements, failures, jettisonable}; `SlotSpec` {name, fits, region, min, max}; `ElementSpec` {name, domain, role, model, terminals}; `Domain` (Data, Power, Fluids, Thermal, Loads: ruling 31's order); `Role` (Node, Link); `Make` (Parametric, Designed); `FailureSpec` {name, kind} |
| `design.rs` | designs and units | `Design` {id, of, geometry, rated, production, labels, targets}; `Rated` {value, spread}; `Label` (P, D, E, Unknown: section 9.6); `Production` {params, fills, routes}; `Fill` {name, pick}; `Pick` (Design(id), Sized {of, params}); `Unit` {design, serial, seed, variation, wear} |
| `shape.rs` | shape builders (code, ruling 3) | `Builder` (Tank, Engine for now); `Shaped` {primitives, anchors, shell mass, compartment volumes} |
| `file.rs` | the craft file | `CraftFile` {name, parts, joints, groups}; `PartRef` {id, design, production, operational}; `Joint` {a: (part, surface), b, roll_deg}; `Group` {parts, targets} |
| `network.rs` | one netlist per domain (D133), structure only | `Network` {domain, elements, nets}; `Element` {name, owner, model, role, terminals → nets}; `Net` {terminals}; `Owner` (Part, Component, Joint); islands, paths |
| `calibration.rs` | D134's record and log | `Target` {quantity, value, source, free, gives_up}; `Record` {scope, target, derived, residual, factor}; `Log` |
| `build.rs` | craft file → built craft | `Built` {parts (placed, surfaces, components), joints, port pairs, open ports, networks, calibration log, primitives} |
| `load.rs` | RON loading; every error names the file and the field | `Library` {parts, components, designs}; `Library::load(dir)` reads `parts/`, `components/`, `designs/` (one item per file, id = file stem) |
| `small.rs` + `small/` | the first fixture: a two-part test rocket (a tank and an engine) as RON files | the start of rebuilding `craft::small::rocket` |

**Stored and derived** (spec section 8). Stored in data: types (static game data), designs, the craft file (designs, joints, production choices, groups, initial operational values), units (serial, seed, wear; variation either way, 16.9). Derived on every build, never written: placed shapes and surfaces, ports and their pairs, component instances, every network, the calibration log, masses and volumes.

**How a craft file resolves.**
1. Each `PartRef` names a design; the design names its part type. The design fixes the geometry values; production values are the design's defaults merged with the part's choices (by key; fills by slot; routes replaced whole). A production choice naming a geometry parameter is refused ("needs a new design", D131). Operational values come from the part.
2. Every value is checked against its type's spec at the given field levels (`Levels::Sandbox` = the top of every range).
3. The shape builder turns the values into primitives (part frame), named anchor frames and derived shell mass.
4. Surfaces come from the type's surface rule: an anchor's frame, a mount kind whose sizes bind to parameters, ports bound to terminals.
5. Slot fills become component instances (fit rule: the slot lists type ids or `family.*`; counts within min..max).
6. Joints pair two surfaces: both must exist and be free, the mount kinds compatible. Parts are placed breadth-first from the first part (`craft::place::attach`); a joint closing a loop must agree in position.
7. Each joint matches the two surfaces' ports: same kind, same medium, same place after the face-to-face mirror and the joint's roll. A clash (same place, other kind or medium) is an error; unmatched ports stay open and are listed.
8. Networks: every element terminal (part elements, component elements) is a point; routes (production) and joined port pairs connect points; connected points form nets. Joined port pairs become link elements owned by the joint (so a separation removes exactly them). Thermal and loads graphs are generated from parts, components and joints.
9. Calibration targets (on designs and groups) give records: derived, published, residual, the factor that spreads a group's published mass over its parts by derived mass (ruling 38).

## State

- 2026-12-07: read the spec, part-schema, module map, type catalog, today's catalog and craft build. Brief written (6440f5c).
- Landed (not pushed): 79d4634 `param`; 494ca67 `types`, `mount`, `shape`; 5168845 `design`, `calibration` (and `systems::failure::fates::{mix, text}` made `pub(crate)`, nothing else changed there); 237d3e3 `network`; 747af7e `file`, `load`, `build`, the fixture `small` + `small/` (2 part types, 5 component types, 4 designs, `craft.ron`) and `tests.rs`, with the `docs/owners.md` rows, the ship system doc and the spec's status line. None pushed (the lead pushes tonight). Full `cargo test -p sim` green at 747af7e's tree, clippy and fmt clean.
- Tests: 30 in `craft_model` (rule tables for mount compatibility, port matching and the attach mirror, the redesign rule, range checks, slot fit, element rules, unit draws, calibration, netlists; the fixture's build: every network, the calibration log, today's mesh and cells built on its primitives, 12 refusals each naming its reason, field levels).
- What the fixture shows: a tank (LOX below a common bulkhead, RP-1 above, a feed line, a pressure transducer by named design, a harness) and an engine (chamber node, two ball valves sized inline, a controller by design) join ring to ring; ox, fuel, power and data ports pair across the joint with the mirror rule; the tank's top power and data ports stay open; the stage's made-up published mass (300 kg) calibrates the derived one by a factor.
- Next (in order): the Falcon 1 types and designs on these structures (needs `docs/vehicles/falcon1.md`); more shape builders (dome, cone, body of revolution, plate, box, truss); a `CraftDef` adapter so today's aero, thermal and contact run on a build (`craft::parts::CraftDef` from `Built::primitives`, the per-part masses); surface-changing components (ruling 9); separation and live cuts (rulings 22, 23: the joint's port links are what a separation removes); units in the build.

## For tonight's session

Open choices, each with the default CORE built (all marked `OPEN(16.n)` in the code):

1. **Module name** `sim::craft_model`. Default: keep; rename to `craft` when the old one is deleted (module map step 7).
2. **16.5 mount tolerances and load classes.** Default: same kind, sizes within 1 % (today's `SIZE_TOLERANCE`), rings need the same load class (L1-L3, no numbers attached yet). Alternative: a higher class accepts a lower.
3. **16.19 port matching.** Default: a port's place is a clock angle about the surface's outward normal from its roll reference plus an offset (m) from its centre; ports at the centre match at any angle; tolerance 0.5° and 5 mm. Kinds: Fluid, Power, Data, Mechanical, with `umbilical` a flag (ruling 13: an umbilical is a port a component severs), not a fifth kind as the spec's proposal has it.
4. **16.19 material swap.** Default: a production material must be in the parameter's family list; the deeper check (every geometry-dependent check still passes) waits for the structure checks.
5. **16.18 a parametric component's design.** Both paths built: a fill picks a named design (`Pick::Design`) or sizes a parametric type inline (`Pick::Sized`).
6. **16.12 a design's spread.** Default: each rated value has a one-sigma relative spread, drawn normal per unit.
7. **16.9 unit variation.** Both paths: a unit stores its variation if it has one, else it is drawn from (seed, serial, quantity) by a counter hash, the same way failure fates are.
8. **16.16 the type tables.** Built: id, family, version, nodes, shape builder, params, surfaces, slots, elements, failure modes (kind only), make, envelope, mass, jettisonable. Not yet: recipe, design-program model, size limits (a class's sanity cap is the top of its size range for now), broken state.
9. **16.11 routing.** Default: a route is a plain connection between two terminals; lines and harnesses are ordinary two-terminal components in slots. Waypoints and routed length come later.
10. **Network form.** A netlist per domain: elements (node or link, a behaviour model name, terminals) and nets (sets of joined terminals). A fluid net with a volume element is that volume; one without is a manifold. Model names are free text until PHYSICS settles the element kinds.
11. **A tank compartment's designed-for fluid** is a design value (fixed by the design: changing it means a redesign), class Geometry in the code; the fill is operational.
12. **Calibration overlap.** A part may sit under at most one mass target (else an error naming both); nested groups are not resolved yet.
13. **A type's port names a slot.** A port's terminal may name a slot that holds one component instead of the fill's own name, so a type's surfaces do not depend on what a design calls its fills. Alternative: ports carry no terminal in the type and the design's routes bind them.
14. **Coupling inside a component** (a turbopump's shaft joining its pumps and turbine, network-solvers.md 7.3) goes through the elements' shared owner, not a sixth network. Alternative: a mechanical domain.
15. **Component mass** is a parameter the design labels until each behaviour model brings its mass law (D134's order then applies to it too).
16. **Who reads the networks.** PHYSICS's solver kit (`sim::net`, network-solvers.md 1.2) numbers unknowns from `craft_model::network::Network`'s element and net indices, fixed per topology in build order. To agree with PHYSICS tonight.
