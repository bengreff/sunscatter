# Handoff: read this first in a fresh session

A SessionStart hook loads this file automatically after `/clear` or at startup. It is kept current by `/handoff`.

*Updated 2026-12-07 by the lead session (owner-directed this week; see below). Before that, 2026-11-10 by sun (the Director's worker). **From 2026-11-02 sunscatter is managed by the Director** (owner). Design session 1 (the craft data model) is consolidated; design session 2 (time and warp) runs with the Director (`docs/design/foundation/session-2-time-warp.md`, the Director's, untracked). The tree is clean. The research folders, the v0.1 strays and the dropped stashes' patches are in `~/sunscatter-notes/` (2026-12-07).*

## This week (owner, 2026-12-07): the foundation, proven by Falcon 1, by Friday 2026-12-11

**This session leads** (owner, 2026-12-07; not the Director this week): one lead plus up to 3 agents, up to ~60% of the weekly usage limit. The owner's goals: a full Falcon 1 orbital flight, the generalized ship model, and full spec physics (the D133 networks at the spec's fidelity).

**Read first:** [overview.md](../overview.md) (the whole simulation: every system, its status, how they connect, the procedural part principle), then [week-2026-12-07.md](week-2026-12-07.md) (the plan: TYPES, NETWORKS and FLIGHT streams; done-on-Friday; the cut order), then [interview-2026-12-07.md](interview-2026-12-07.md) (the owner's answers, b4ff1bb: the parts model first, Falcon 1 built from it like a player would and close rather than exact; CRUCIBLE will own engine performance; exterior physics is half the work).

**The owner's correction (2026-12-07):** "procedural part based, NOT blindly based on a real rocket's parameters". Falcon 1 is the exam, not the source: its craft file holds only its designers' choices, every property is derived by the types' laws, and its published numbers only validate (D134's calibration log). The morning's plan (networks hosted on today's craft through an adapter) is replaced by the procedural model on the critical path (interview question 84).

**Landed 2026-12-07:**
- CORE: `sim::craft_model`, the D130-D136 core types (*skeleton*, 30 tests; 6440f5c..93c2ad0; open choices in [brief-core.md](brief-core.md)).
- PHYSICS: [network-solvers.md](../technical/network-solvers.md) and three spikes (CoolProp-generated property tables bit-identical on arm64 and x86_64 under Rosetta, CoolProp at runtime not; CEA 3.3.4 tables; Kestrel's feed as a 12-unknown network); questions in [brief-physics.md](brief-physics.md). Spike code in the lead's scratchpad only (not in the repo).
- FALCON1-DATA: [falcon1.md](../vehicles/falcon1.md), the Flight 4 data sheet with pass bands (section 10.1).
- Disk fixes (the 2026-11-14 owner note): line-table debug info, none for dependencies or the pre-push mirror.
- Cleanup: the frozen and superseded plans archived (59ce9cd).

**Blocked on hands:** backhouse offline since 2026-12-06 (Tailscale, measured 2026-12-07 15:00), so cross-machine bits and the Windows run wait.

## State

- **CI:** green through 14bdd92 (`gh run list --limit 3`, 2026-11-10); the worker's commits a569acd to the handoff are pushed after it.
- **Design session 1 done** (2026-11-04 to 11-10): decisions D130-D136 (a569acd; D134 reverses D115's data rule, D132 refines D103) and the spec [craft-data-model.md](../technical/craft-data-model.md) (cacf05f): every item cites its ruling, 24 items open for the next session (its section 16), the Electron gaps (16 closed, 6 partly, 1 open), and the conflicts with canon listed, not resolved (its section 15: D100-D105, D027, D063; decisions.md open question 6).
- **Done overnight** (briefs in `docs/archive/briefs/`; the owner's answers in `archive/interviews/interview-2026-10-30-roadmap.md`):
  - decisions D128 (three software layers) and D129 (the same course of events at every warp) new; D120 and D126 revised; D063, D121, D123 extended;
  - PLANNER: closed-loop planned burns for craft of parts (nodes, `sim::systems::maneuver`, `kepler::propagate`); the Falcon 9 mission test raised its orbit with two nodes from warp 6;
  - ONEKIND: the test craft and the made-up path deleted; every craft is built from parts;
  - STATE: one state per vessel (`Runtime` merged into `ShipState`), typed owner handles, the engine rule in one place (F8), saves without static data, `powered()` from the ship's batteries and arrays;
  - AUDIT (`technical/warp-invariance.md`, `software-layers.md`), RESEARCH (`technical/landing-guidance.md`, `entry-ablation.md`, `water-landing.md`), DOCS-3, REVIEW (`technical/review-2026-10-31.md`, 13 findings routed into the briefs).
- **Frozen half-done (archived 2026-12-07; the craft data model replaces what LAYERS had left, scope section 4 replaces the interface):**
  - **LAYERS** ([brief-layers.md](../archive/briefs/brief-layers.md), LAYERS-4's State): `ship_os`, the fail-safe per engine, settling and the sequence as layer 2, the chutes from `Knowledge`, the program API with D126's switch, the warp stop with `notify` per craft, and the bare minimum proven (4d4478d: an uncrewed Dragon coasts 90 days, Crew Dragon's warp stops at +8.96 days, the same bits at 1× and 10⁵×). Finding 71 and MCP `run_until` ending on a warp stop **landed from `git stash@{0}`** on 2026-11-10 (5d16bc5, 2c7e7dc, 2c8090e, a6ca66e; brief-layers.md's last State entry), with a sim fix the stash's test found: a frame holds at a warp stop raised at its last lattice point (before, it ran up to 60 s past it). Left: `maneuver` into `ship_os`; bubble ticks and landed frames holding at a stop's epoch.
  - **INTERFACE** ([brief-interface.md](../archive/briefs/brief-interface.md), INTERFACE-12's State): the owner's request is done (the thermal mesh and part isolation, Esc one level, generated help, one rule per shown quantity, MCP parity with the player, the PROGRAMS tab with editable config). Left: a walk from a fresh ascent, the first minutes for a new player, a warp-stop program's `Line` editable.
- **Playtest save:** SAVE_VERSION 21, Dragon alone at 199 × 639 km; `./run play`, then Cmd+L.
- **Usage:** the night's 34 agents ran into the weekly limit (reset 2026-11-02 01:00 CT), past CLAUDE.md's 20 %-a-night cap: agents running to 300k+ cost far more than the earlier "5 agents ≈ 3 %".

## Next steps

1. **Done on the night of 2026-12-07:** the decisions D137-D146, and five agent runs (PARTS, NETWORKS, FLIGHT, PARTS-2, FLIGHT-2). What landed, and the next agents in order, are in [week-2026-12-07.md](week-2026-12-07.md) section 8. Each brief's State says where its stream stands.
2. **Next agents:** NETWORKS-2, FLIGHT-3 and PARTS-3, from their briefs. Launch only after a `/usage` reading: the night's agents ran to 349k-498k tokens each, against the 300k wrap.
3. The plan's day-by-day (section 4) is checked each morning; its State section is rewritten at each hand-off.

## Open for the owner

DROPPED (owner, 2026-11-03): the ~50 defaults in [owner-questions.md](../archive/plans/owner-questions.md) stay frozen in code; only those the new design still needs get re-asked (the stress craft's shape is still open: scope section 9).

## Gotchas

- **Agents follow [agent-rules.md](agent-rules.md):** private-index commits (run `git reset -q` before a commit in the shared index); an old patch goes in with `git apply --3way`; a change to what a save holds bumps `SAVE_VERSION` and the playtest save is flown again (`tools/playtest_flight.py <port> all`, ~10 min headless, under the game lock).
- **The stop hook tests the shared tree,** so a running agent's unfinished work fails it: `git diff HEAD --stat` before chasing a failure.
- **Agents stall at the stream watchdog** when a call shows no output for 600 s: keep blocking calls under ~5 minutes (`run_in_background`, narrower tests, shorter MCP spans). Pushes queue on `target/prepush.lock`: run them in the background.
- **Mission tests:** `./run headless <port>` plus MCP ([mcp.md](../technical/mcp.md)); fly with debug off (in debug, propellant does not drain). MCP `read` gives any screen as data. One game at a time under `target/demo.lock`.
- **A vessel's first warp-stop check (+60 s, `systems::STEP`) only records the risks it starts with** (`Watch::primed`): a test that breaks something before then gets no stop.
- **A linker error `Undefined symbols … _anon.….llvm`** is a corrupt incremental cache: `cargo clean -p sim`.
- **Disk:** keep ≥ 30 GB free; the pre-push mirror's `target/prepush/target` grew to ~45 GB in a night (delete it under the pre-push lock when no push runs; the next push rebuilds it).
- **Stale build artifacts:** clear now and then with `cargo clean --profile dev` (or `cargo sweep` if installed); 13 `libsyn` rlibs were in `debug/deps` on 2026-11-14.
- egui's proportional font lacks ▲ ▼ ▸ →: use ⏶ ⏷. egui areas default to 400 px tall: set the max height before a scroll area.
