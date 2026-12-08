# Brief: VERIFY, the physics the rocket flies in, checked law by law (2026-12-07 night onward)

Agent: VERIFY (Opus). Follows [agent-rules.md](agent-rules.md). Sim builds in the shared `CARGO_TARGET_DIR=target/agents/sim`. Wrap at about 400k tokens: commit, write the State below, stop; a successor continues from this file.

## Goal

The owner (2026-12-07, D147): "make sure the physics the rocket flies in is actually bug free and high fidelity. Convince me that you are making progress." D144: the exterior physics (the Solar System, collisions, decoupling, destruction, heating) is half the work.

VERIFY checks every exterior law against a known answer (an analytic solution, a published table or experiment, a conservation law), fixes what fails with a test that failed before, and records the result. It does not take anything on trust: a passing old test is not a verification unless it compares against an independent reference.

## The work, in order

1. **`docs/technical/physics-verification.md`** (new): one row per law: the law and its code owner (`docs/owners.md`), the reference (with source), the test, the measured error, the verdict (*verified*, *within tolerance*, *bug found → fixed in <hash>*, *gap*). Start from [exterior-physics-audit.md](../technical/exterior-physics-audit.md) and [overview.md](../overview.md) section 3.
2. **Cases, as sim tests** (each a pure, deterministic test with its reference):
   - gravity and orbits: two-body period and energy over many orbits; J2 nodal regression and apsidal rates against the analytic secular rates; the Moon's and Sun's third-body effect against a reference propagation where available;
   - the atmosphere: US76 density, pressure and temperature at tabulated altitudes;
   - aero: drag of reference shapes (sphere and cone against Mach from published data, a cylinder at angle of attack), the regimes' transitions without jumps;
   - heating: stagnation-point heating (Sutton-Graves, Fay-Riddell) against published entry cases; skin temperature against a lumped analytic case;
   - rigid-body motion: torque-free precession of an asymmetric body against the analytic solution, angular momentum and energy conservation;
   - contact: a body resting on the pad and the ground without drift or jitter over long times, restitution and friction against analytic bounces and slides, energy never created;
   - separation and collisions: momentum conserved exactly at a split; a recontact detected (E1's case) and its impulse bounded;
   - Earth's rotation and the launch site: the surface velocity against ωR·cos φ, a body at rest on the pad stays at rest.
3. **A bug hunt on the generic launcher** (`model-small-launcher`, with a pad): stand on the pad for an hour of sim time, lift off, pass max-q, stage, coast an orbit. Watch for NaNs, energy created, jitter, a force that changes with the frame length or the warp, a part that leaves the craft for no reason. Each finding is a reproduced test, then a fix.
4. **Data for the owner**: for three to five cases write the sim's curve beside the reference as CSV in your scratchpad (`verify/`), named in the State, so the lead can plot them (for example J2's node drift against the analytic rate over days, drag coefficient against Mach against the published data, a resting body's position over an hour).

## What you own

`docs/technical/physics-verification.md`, new tests under `crates/sim/tests/verify_*.rs`, and fixes in the exterior physics modules (`gravity`, `kepler`, `integrate`, `aero`, `thermal`, `contact`, `rigid`, `proximity`, `vessel`'s exterior paths) with a test that failed first. Coordinate with the other streams through their briefs: FLIGHT owns the bridge, the interior (`craft::interior`) and `systems::ascent`; NETWORKS owns `sim::net`; FOUNDATION deletes the old model (do not add tests on the old craft `falcon9-crew` or `small::rocket`: use the catalogue's `model-small-launcher` or new minimal fixtures).

## Rules

Determinism (rule 2), precision through the frame tree (rule 3), the stored trajectory is the truth (rule 4), one owner per piece of math (rule 5). Every number labelled measured, derived or guessed.

## State

- 2026-12-07 21:40: brief written by the lead. Not started.

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)
