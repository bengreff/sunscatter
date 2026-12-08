# Brief: FLIGHT, the exterior physics and the bridge to flight (2026-12-07 night onward)

Agent: FLIGHT (Opus). Follows [agent-rules.md](agent-rules.md). Sim builds in the shared `CARGO_TARGET_DIR=target/agents/sim` (PARTS and NETWORKS use it too; cargo's lock takes turns). Game builds in `target/agents/flight`, only with more than 10 GB free (`df -h .`), and not tonight unless needed. Wrap at about 300k tokens: commit, write the State below, stop; a successor continues from this file.

## Goal

Two things the owner asked for on 2026-12-07:

1. **The exterior physics at fidelity** ([interview-2026-12-07.md](interview-2026-12-07.md), section H): "physics outside of the interior abstracted craft model will be brought up to fidelity. Real collisions, bug-free decouplings, part destruction and heating... the exterior physics including THE ENTIRE SOLAR SYSTEM as well as, you know, part collision, is probably 50%". And answer 2: after the craft model, "the real second priority is the rest of the physics that the craft interfaces with: planets, radiation, space".
2. **A craft of the new model flies.** By Friday, Falcon 1 (built by PARTS from a generic catalogue) flies to orbit under generic guidance through the MCP mission test. Tonight's part: the bridge from a `craft_model` build to a flying vessel, then separation by components.

## Read first

1. `CLAUDE.md`, [agent-rules.md](agent-rules.md), the Gotchas in [HANDOFF.md](HANDOFF.md).
2. [overview.md](../overview.md) sections 3 and 4 (every system, its status, how they couple), and the owner's answers (the interview, sections E, F, G, H).
3. The system docs you touch: `docs/systems/motion.md`, `structure.md`, `aero-thermal.md`, `failures.md`, `ship.md`; the technical docs `motion-model.md`, `frame-order.md`, `warp-invariance.md`, `mechanisms.md`, `proximity.md`, `joint-loads.md`, `failure-modes.md`, `testing.md`, and the findings in `review-2026-10-31.md`.
4. The code: `crates/sim/src/{vessel, craft, contact, aero, thermal, rigid, proximity, systems/mechanisms.rs, systems/failure}` and `world.rs`; `crates/sim/src/craft_model/build.rs` (`Built`) and [brief-core.md](brief-core.md)'s "Next" list (a `CraftDef` adapter so today's aero, thermal and contact run on a build).

## What you own

The exterior physics modules listed above (edits with tests), a new bridge module outside `craft_model` (for example `sim::vessel::from_model`; PARTS owns `craft_model`), a new `docs/technical/exterior-physics-audit.md`, the `docs/owners.md` rows and the system docs for what you change. One-line hunks only in `crates/sim/src/lib.rs`. The game crate only when the mission test needs it (later in the week).

## Tonight, in order

1. **The exterior-physics audit** (`docs/technical/exterior-physics-audit.md`, status *design*; time-box about 100k tokens). For each exterior system, what it does today, its laws and their fidelity, known bugs (failing or ignored tests, `TODO`/`FIXME`, review findings, what earlier mission tests showed), what a small launcher's flight from the pad to orbit needs from it, and the gaps ranked with a size:
   - gravity, the ephemeris, frames and precision (the whole Solar System);
   - Earth's rotation, the launch site, terrain;
   - the atmosphere and aero by regime;
   - heating;
   - contact and collisions (ground, craft to craft, part to part, recontact after separation);
   - decoupling and separation (joint cuts, new vessels, impulses, what happens to the cut ports);
   - breakup and part destruction (fates, fragments, D135);
   - the radiation environment (light, albedo and infrared, dose: mostly open).
   Where a bug is suspected, reproduce it in a sim test before ranking it. The audit sets the week's exterior fixes; the lead reviews it in the morning.
2. **The bridge**: a `craft_model::Built` becomes a vessel that flies. Mass, centre of mass and inertia come from the build's per-part masses and shapes; cells and the mesh for aero, heating and contact from the build's primitives (CORE already feeds today's mesh and cells); the joints for loads and separation; the parts for breakup. Interior systems come later from NETWORKS (until then a build has no thrust, or a plain test thrust element, said honestly). Write the bridge's design (where it lives, what of today's vessel it reuses, what it replaces later, the save impact) in the State below before coding. Tests: the `small` fixture (and PARTS's generic launcher once it lands in `data/craft_model/craft/`) flies ballistically, its mass properties equal the build's, the same bits twice, chunked equals single pass.
3. **Separation by components** (overview section 2: "Separation is always done by components (release plus push)"): a release component cuts exactly the joint's port links and load path (CORE: a joint owns its port links); a pusher's stored energy gives the separation impulse. Tests: the separation velocity against the energy and the two masses; no recontact in the nominal case; a release that fails holds the joint.
4. Then the audit's top fixes that Friday's flight needs, each with a test that failed before.

Later in the week (you or a successor): generic ascent guidance as a layer-2 program (answers 68, 69: stage 1 pitch-over and gravity turn, stage 2 closed-loop linear-tangent steering to a target orbit, reading performance from what the craft knows, D106; nothing in it names a vehicle); Falcon 1's flight software as settings on it; the MCP mission test (answer 71).

## Rules that matter here

- Physics has no reference bodies; precision through the frame tree; the stored trajectory is the truth (CLAUDE.md rules 1-4).
- Warp never reaches the physics (session 2's architecture A, answer 66): the same course of events at every warp (D129).
- Today's old model keeps working beside the new one (D136); every craft that flies today still flies.
- A change to what a save holds bumps `SAVE_VERSION` (agent-rules).

## State

- 2026-12-07 18:30: brief written by the lead. Not started.
- **Step 1 done** (56cfbd0): [exterior-physics-audit.md](../technical/exterior-physics-audit.md), 16 gaps ranked; the decoupling bug E1 reproduced (`tests/exterior_audit.rs`, ignored: a booster closing at 3.5 m/s after separation passes through the Falcon 9's upper stage). Baseline `cargo test -p sim` green at 94bd229.
- **The bridge's design** (step 2, written before coding):
  - **Where:** `sim::craft::from_model` (not `vessel`): it turns a `craft_model::Built` into today's `craft::CraftDef`, which `Craft::from_def` already turns into the surface, mesh, cells, mass model and (on first use) the aero bake and thermal network, and the registry must resolve it by id without depending on `vessel`. A one-line branch in `craft::registry::definition` resolves the new ids: `model-small` (CORE's fixture, `craft_model::small`) and `model-<name>` (`data/craft_model/craft/<name>.ron` on the library `data/craft_model/`, PARTS's layout), built at `Levels::Sandbox`. Pieces (`model-x#parts`) then come free from `CraftDef::subset`, so splits, saves and reloads work as for every craft.
  - **What it maps:** geometry = `Built::primitives` (craft axes, each primitive's skin from its material and wall, set by the shape builders); one `Part` per built part (name = its id, its primitives from `primitive_part`, parent from a breadth-first walk of the joints from the first part, as the build places them; dry mass = `Built::dry_mass`, the derived mass times its calibration factor; `max_load` infinite so only the joint loads judge a build, audit gap 9); a `ShipDef` with one `PartInfo` per part (pose, mass, material) and one `JointDef` per built joint (radius from the ring's diameter; allowable = the weaker side's wall thickness × its material's ultimate, none if a side has no wall; normal and centre from the parent's surface frame); `Bolted` unless step 3's release components make it a separation. Everything else in the `ShipDef` empty.
  - **What it reuses:** all of today's vessel: motion, aero, heating, contact, joint loads, breakup, splits, saves. **What it does not have yet** (said honestly): no propellant and no thrust (tanks, engines, power and data come from NETWORKS' networks; the vessel is a dry, unpowered build, so not controllable, D083); components are not solids of their own (`Built` gives them no pose or envelope), so a part's whole dry mass is spread as its shell; the craft-wide constants (impact limit, contact springs, `cd0`, roughness, the interior grid) are the small rocket's, marked E (audit gap 7).
  - **What it replaces later:** the constants by each part's type and material; component solids when the build places them; tanks, engines and buses by the networks' state (mass properties through `MassModel::with_slugs`, as the plumbing's are today).
  - **Saves:** nothing in what a save holds changes (a vessel holds its craft id; a build is rebuilt from data at load, `ShipState::fits` refuses a save whose build changed shape). No `SAVE_VERSION` bump.
  - **Tests:** the fixture's mass and per-part masses equal the build's; centre of mass and inertia equal the sum of the parts' shells; it flies ballistically (a drop through the air, an orbit); the same bits twice; frames equal one jump; a piece id rebuilds.

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)

- **Where the bridge lives:** `sim::craft::from_model`, not `sim::vessel::from_model` as the brief suggested: it produces a craft definition, and the registry (in `craft`) must resolve build ids without reaching into `vessel`. Taken: `craft`.
