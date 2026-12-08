# Brief: FOUNDATION, tearing out the old and fixing warp invariance (2026-12-07 night onward)

Agent: FOUNDATION (Opus). Follows [agent-rules.md](agent-rules.md). Sim builds in the shared `CARGO_TARGET_DIR=target/agents/sim`. Wrap at about 400k tokens (owner, 2026-12-07: runs of 400-500k are budgeted): commit, write the State below, stop; a successor continues from this file.

## Goal

The owner asked (2026-12-07 evening): "Are you building the foundations sufficiently, tearing out the old stuff that has been deprecated?" Honest answer at 21:15: the new model (`sim::craft_model`, `sim::net`, `sim::props`) grows **beside** the old (D136), and the bridge (`craft::from_model`) lowers a new build into the old runtime (`CraftDef`, `ShipState`, `systems::*`). Nothing old has been deleted, and the warp audit's divergences D1-D3 are still `#[ignore]`d tests. FOUNDATION owns the path from two models to one:

1. **The tear-out ledger** (`docs/technical/tear-out.md`, new): every old module or data set that the decisions D130-D146 supersede, what replaces it, the gate before it can be deleted (which fixture or test must move first), its line count (measured), and its status. Start from [module-map.md](../design/foundation/module-map.md) sections 2 and 6 (its step order: 1 warp fixes, 3 fixtures first, 4 one network per domain replacing each `systems/` module, 7 Falcon 9 and Dragon on the new types, then delete). The rule from tonight on: **no new feature goes into a superseded module**; each new piece names in the ledger what it replaces.
2. **Module map step 1: the model-independent warp fixes** (D142 H; [warp-invariance.md](../technical/warp-invariance.md) D1-D6). Fix D1 (the TARGET hold fed per frame), D2 (delayed settings acting at frame starts), D3 (a bubble's neighbour ahead of the lattice joining late), and as far as reached D4-D6, `advance_grounded`'s missing thermal step and fates on coast and landed steps. Each fix un-ignores its `warp_course` reproduction, which must then pass at 1x and 10^5x. Game-side items (D4, D5) need the game crate: only with more than 10 GB free.
3. **Delete what is already dead**: anything the ledger finds with no remaining user (old paths the bridge or the new modules made unused, vehicle-named catalogue entries no craft loads), each deletion its own commit with the full suite green.

Not yours: the networks (NETWORKS), the bridge and the flight (FLIGHT), the catalogue (PARTS). Migrating `craft::small::rocket` to the catalogue (module map step 3) waits until a build flies powered (FLIGHT and NETWORKS tonight); the ledger says when.

## Read first

`CLAUDE.md`, [agent-rules.md](agent-rules.md), the Gotchas in [HANDOFF.md](HANDOFF.md); decisions D129-D146 in `docs/decisions.md` (D136 and D142 matter most); [module-map.md](../design/foundation/module-map.md); [warp-invariance.md](../technical/warp-invariance.md); `crates/sim/tests/warp_course.rs`; [overview.md](../overview.md) section 5.

## What you own

`docs/technical/tear-out.md`, the warp fixes in `vessel/` (hold, helm, bubble, fleet) and `crates/sim/tests/warp_course.rs`, deletions the ledger justifies, `docs/systems/motion.md` and `warp-invariance.md` status lines, the `docs/owners.md` rows you change. Coordinate by the shared tree's rules: NETWORKS owns `sim::net`/`sim::props`, FLIGHT the bridge (`craft::from_model`) and `systems::ascent`, PARTS `craft_model`.

## State

- 2026-12-07 21:20: brief written by the lead. Not started.
- 2026-12-07 night: the ledger `docs/technical/tear-out.md` written (measured at 04e5636): 18,039 sim lines, 266 game lines and 1,023 data lines superseded, 1,280 kept as the loads oracle; gates G1-G8; nothing deletable by its own gate yet.

- 2026-12-07 night: **D147 received** (the lead, 21:30): the ledger is rewritten as the cut-over plan (classes KEEP / ADAPT / REBUILD, the order A-F by replacements landing, every test file with what it proves and where it moves; Falcon 9 specific tests listed for deletion at step F).
- D2 landed (6d5cb8b, 883b235): a setting acts from its arrival at every warp; its test un-ignored.
- D1 landed (5a2adba): the TARGET hold reads the target's stored path (`hold::TargetPath`, fed by the game's `feed_hold`); its test un-ignored, both craft settled on their own pointing first.
- D3 landed (af440b4): `bubble::frame_target` caps each frame where a craft may go live near another (the game's `SimState::step`); its test un-ignored and comparing the whole fleet.
- Cut-over step A landed: four dead items deleted, one commit each (928399d, e2decf7, 46225e5, 463ca00; 36 lines), logged in tear-out.md section 6. The full suite was green for all of it except NETWORKS-2's uncommitted `net::` tests.
- **What is left, in order:**
  1. D6 (game: refuse rails warp while a rotation key is held, instead of zeroing it in `SimState::step`), then D4 (debris deletion at the epoch the 10 km rule is crossed) and D5 (MCP `run_until` conditions at their epochs). All three are game-side: they need a game build (more than 10 GB free) or the pre-push hook as the compiler.
  2. D1's and D2's open parts (warp-invariance.md section 4): a target's course change inside a frame; the game's `commands::InFlight` as orders at their arrival.
  3. The cut-over, as each replacement lands (tear-out.md section 3): step B's re-pointing starts with the coast-only test files (`proper_time`, `limbo*`, `frame_live_stop`, `landed_rest`, `terrain`, `vessel_dynamics`' coasts) onto `small-launcher`, then the thruster fixture (PARTS: a craft file with `thruster.cold_gas`, `battery.cells`, `computer.flight`) for the holds, burns and the D1-D3 tests.

- 2026-12-07 night, **FOUNDATION-2** (lead's order: re-point the tests on old fixtures, delete each old fixture and module once unused, the game's default craft from the catalogue, D4-D6):
  - **c5bf17b** a build's fluid network is saved with its vessel (`ShipState::interior` was `serde(skip)`: no catalogue craft could be saved, "no fluid islands, the craft has 2"); `tests/save_load.rs` on `small-launcher` (coasting, on the Moon, on its pad, saved mid-burn), the Falcon 9 lift-off test folded into the launcher's.
  - **e550dfc** `tests/proper_time.rs` on the launcher (its upper stage as a piece, the whole, on its pad); the burn in orbit on CORE's `model-small`.
  - **8d80fb7** D6 fixed: the pilot's rotation input drops a rails warp to 1x before the frame is sized (`state::warp_after_rotation`, table test); the zeroing in `SimState::step` is gone.
  - **c7b00cb** found and fixed: a coasting build ran its fluid closures every frame (`vessel::mass::ship_props` → `Interior::contents`): 85.65 s for `time_warp_does_not_change_the_state` on the launcher against 2.28 s on the old rocket; with `ContentsCache` in the interior state (keyed on the islands' state bits) 6.92 s.
  - **c3ed8ed** the game starts with the launcher on its pad (`state::LAUNCHER`, `model-small-launcher+pad=s1_thrust/bottom`); Falcon 9 stays the second choice until step F. Flown headless (release, MCP): ignition, release, lift-off, 618 m at 85.6 m/s after 15 s; shot in the FOUNDATION-2 scratchpad (`game/launch.png`).
  - **8e5116b** `landed_rest`, `frame_live_stop`, 3 of `terrain`, 2 of `vessel_dynamics`, 11 of `aerothermal` on the launcher (its upper stage for the entries). **c50a395** `vessel::tests`' two coasts and `proximity::hull`'s signed distance.
  - **e723e73** 2 of `limbo_physics` (a perturbed coast's anchor invariance, its bound re-derived for the narrower launcher; free-molecular heating); **904fa0c** `forces::surface`'s two.
  - **7986e9d** found and fixed: a piece's stage sequence was the whole build's (the launcher's upper stage as a piece ran the first stage's ignition), and the game's stage bar hid a build's ignitions: `ShipDef::check` knows a build's interior engines and `build_stage` runs the next stage in the piece's view (test `model_flight::a_piece_of_the_launcher_runs_its_own_stages`).
  - Found, not mine (tear-out.md 4.2; noted in brief-flight.md and brief-parts.md): the launcher's stages do not start in free fall ("fluid island 1: the solver failed (Cap(6.92))"); a build has no attitude authority (its cold-gas thrusters are not flown, a hold is `Free`); `proximity::Hull`'s sample areas on the launcher sum to 118.3 m² against its surface's 88.2 m²; the frozen interface's engine and tank lists are empty for a build (no plume). Catalogue gaps: a parachute type, a leg type, body cells, a cabin with life support, a flat plate, the stress craft.
  - **Nothing more could be deleted:** every old fixture still has users that need one of the gaps above (tear-out.md 4.2 says which). The old small rocket goes once parachutes, legs, cells and a build's thrusters exist; Falcon 9 after a cabin with life support.
- **What is left, in order** (FOUNDATION-2, 2026-12-07 night):
  1. As FLIGHT lands a build's thrusters and the free-fall start: `limbo_regime`, `hold_modes`, `maneuver`, `planned_burns`, `vessel_controls`, `ship_programs`, `warp_course`'s D1-D3 and restart tests, `vessel::tests`' attitude tests, `aerothermal`'s two burns, onto the thruster fixture (`craft/upper-stage.ron`).
  2. As PARTS lands parachutes and legs: `vessel_dynamics`' six descents, `terrain`'s drop, `chute::tests`, `contact`, `landing::tests`; with cells and the power network on the vessel, `limbo`'s year. Then the old small rocket's last users (the benches, `game::test_rocket`, `SimState::new`) and its deletion, then `game::test_rocket`.
  3. D4 (debris deletion at the epoch the 10 km rule is crossed, on a fixed lattice of epochs) and D5 (`run_until`'s altitude conditions at their epoch on a coast); D1's and D2's open parts.
  4. Module-map step 8's read adapter: the frozen interface's engine, tank and plume views from a build's interior.

- 2026-12-08 night, **FOUNDATION-3** (lead's order: wire into the vessel what blocks the deletions, for builds; move the remaining tests; delete in the ledger's order; measure the lines):
  - **(1) thrusters**: a build's cold-gas thrusters fly its holds and the pilot's translation (`vessel::thrusters`, `Interior::{couples, fire, rcs}`; `ShipCommand::Rcs` opens a build's isolation valves). Measured on `upper-stage`: 39.7 N along the axis from the four axial thrusters, a quarter turn to prograde in about 80 s on 1.1 kg of nitrogen, the six holds on rails to 1e-16 rad. Found: the fluid solver does not converge on a thruster duty of 0.001 in a 20 ms tick (duties under a 1 ms pulse are not fired, `MIN_PULSE`, E); a manifold behind a locked-up regulator carries nothing until solved with a thruster open (`couples` solves a copy 1 ms on).

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)

- **The warp_course tests on Dragon's consumables** (`crew_dragon_on_layer_1_stops_warp_…`, the 90-day uncrewed Dragon) prove a generic property (warp stops on consumables at their epochs, at every warp), so under D147 they move rather than go; but no catalogue type has a cabin or life support yet. Taken: they stay on `falcon9-crew` until a catalogue craft with batteries and life support exists (step D), and `falcon9-crew` goes after them (step F).
- **Old saves:** a backward-compatible field added to a saved type (`Helm::superseded`, serde default) did not bump `SAVE_VERSION`, as `Helm::taken` did not (431155d). Taken: no bump, so the playtest save still loads.

- **(FOUNDATION-2) Falcon 9 stays offered in the new-flight menu** as its second choice, "(old model)", now that the game starts with the catalogue launcher. Taken: D147 deletes it at step F with its tests; until then the menu keeps it reachable. Alternative: hide it now.
- **(FOUNDATION-2) In-orbit burns in the re-pointed tests use CORE's `model-small`**, a craft-model build (not an old fixture), because the launcher's stages fail to start in free fall. Taken as the honest stand-in until FLIGHT fixes the start; it is not a made-up part.

**Lead's answers, 2026-12-07 21:40** (to FOUNDATION's questions):
1. Yes: falcon9-crew is deleted last. Its consumables warp-stop tests move to a catalogue craft once one has batteries and life support.
2. Yes: a backward-compatible save field needs no bump (the owner accepted the same for FLIGHT-2's field).
3. D6: rotation input at rails warp drops the warp to 1x. That is neither of the two options asked: it follows D143 (answer 60, "for the ship to be turned or controlled ... time warp must drop to 1x").
