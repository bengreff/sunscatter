# Design session 2: time and warp (working draft)

Status: batch 1 ruled 2026-12-07 (owner, [interview-2026-12-07.md](../../plans/interview-2026-12-07.md) answers 59-67), recorded as D142 and D143; started 2026-11-10 (owner + Director, live). Inputs: [warp spike](../../archive/research/warp-spike-2026-11-03.md)
(section 6 is the proposal), [warp-invariance audit](../../technical/warp-invariance.md) (D1-D6), [scope](../../plans/scope-2026-11.md)
section 3.3, scope interview answers 21, 26, 27, 40, 41, 47, 49, game-layer interview answers 1-5 and 18. Canon: D029, D081,
D114, D119, D121, D127, D129. Session 1's decisions are D130-D136 (a569acd); this session's batch 1 is D142 and D143.

## Already answered (game-layer interview, 2026-11-05)
1. Chattering thermostats and relief valves become "hold at the set point"; wear from a cycle law: yes.
2. Quiet craft on repeating orbits copied from a certified cycle behind the no-switch guard: yes.
3. Physics warp: proximity drop narrowed to confirmed collision, padded; "1x warp is all that is needed for full physics warp."
4. Stochastic processes beyond fates (micrometeoroids, SEUs) in v0.2: yes, seeded by entity and epoch, each with a cause.
5. Across code versions a better integrator may move events by seconds: yes, saves record their version.
18. One event queue (the alarm clock) drives warp stops.

## Architecture (Director's call, answer 68; owner may overrule)
A. Warp never reaches the physics: it only sets how many canonical steps run per frame; a frame never splits a step.
B. Event contract: every threshold is an event function located at its root inside the step.
C. Law contract: one law per subsystem, exact or error-controlled over any step; step size from state only; chatter as sliding modes.
D. Quiescence: periodic-steady-state jumps for quiet craft, behind an event-exclusion guard; the craft's software is part of the certified state.
E. One scheduler for all domains, conservative lookahead, ties by (epoch, domain index, event sequence); two-way couplings take a one-step lag unless a measured error says iterate.
F. Player inputs logged with their epoch; any save replays exactly.
G. Compute-ahead for craft whose route depends only on bodies; any interaction or input cancels and recomputes from that epoch.
H. The audit's D1-D6 fixed in the rebuild.

## Questions (session 2, batch 1)
1. Compute short at 1x: clock slower than real time, shown; never a cheaper model. Default yes.
2. Long burns in vacuum, away from other craft, under a ship program: coast tier at any warp; stick input drops to 1x. Default yes, now.
3. Thin air: physics tier only above a dynamic-pressure threshold set by consequence; drag and heating as coast laws below it. Default yes.
4. Rehearsals: headless, real code, over the design's spread (Monte Carlo), never the real unit's seeds. Default yes.
5. Revert in career (D114 vs game-layer answer 12): sandbox keeps D114; career has none, rehearsals replace it. Default.
6. Warp to next alarm: uncapped, as fast as compute can prove quiet; manual ladder to 500,000x. Default yes.
7. Leaderboard entries verified by replaying the input log on any machine at the save's version. Default yes.

## Rulings
2026-12-07, owner (interview answers 59-67; the numbering here is the interview's):
- The architecture A-H: yes; the new networks are built to it from the start (66). D127's one fixed rate is replaced by multi-rate co-simulation on a canonical grid (67). Recorded as D142.
- 59, compute short at 1x: yes. "Should only be short at 1x if something crazy is going on with a bajillion parts."
- 60, long burns: coast tier at any warp; "for the ship to be turned or controlled or anything that breaks the planned burn static state time warp must drop to 1x."
- 61-65 (thin air, rehearsals, revert, warp to the next alarm, leaderboards): the defaults above. Recorded with 59 and 60 as D143.
- The owner asked whether there is a KSP-style physics warp (1-4x) with a lower tier above it, since "the change in how the craft is simulated over warp in KSP is unacceptable". Answer (D142): no. Warp only sets how many identical steps run per frame. The tier (physics or coast) is chosen by the craft's state, never by warp, and the coast tier's laws give the same events.
