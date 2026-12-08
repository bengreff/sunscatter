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

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)

- **The warp_course tests on Dragon's consumables** (`crew_dragon_on_layer_1_stops_warp_…`, the 90-day uncrewed Dragon) prove a generic property (warp stops on consumables at their epochs, at every warp), so under D147 they move rather than go; but no catalogue type has a cabin or life support yet. Taken: they stay on `falcon9-crew` until a catalogue craft with batteries and life support exists (step D), and `falcon9-crew` goes after them (step F).
- **Old saves:** a backward-compatible field added to a saved type (`Helm::superseded`, serde default) did not bump `SAVE_VERSION`, as `Helm::taken` did not (431155d). Taken: no bump, so the playtest save still loads.

**Lead's answers, 2026-12-07 21:40** (to FOUNDATION's questions):
1. Yes: falcon9-crew is deleted last. Its consumables warp-stop tests move to a catalogue craft once one has batteries and life support.
2. Yes: a backward-compatible save field needs no bump (the owner accepted the same for FLIGHT-2's field).
3. D6: rotation input at rails warp drops the warp to 1x. That is neither of the two options asked: it follows D143 (answer 60, "for the ship to be turned or controlled ... time warp must drop to 1x").
