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
- **The lead's lead first: the generic launcher losing attitude near max-q (FLIGHT-3's run) is the attitude hold, not the aero.** (22:40; numbers measured, `tests/verify_aero.rs`.)
  - **The aero moment is right.** The launcher's normal force and pitching moment about its centre of mass against slender-body theory (Munk's potential term at the ogive's centre of pressure l − V/S_b = 18.21 m, plus Allen-Perkins/Jorgensen crossflow, η 0.66, C_dc 1.2, from the craft's own outline): at α 1-4°, Mach 0.5-2, C_N is 9-11 % above theory and the centre of pressure 1.0-1.1 m aft of it, so the moment about the CoM is 1.5-3.3 % below theory (`the_launchers_normal_force_and_moment_match_slender_body_theory`). The launcher is statically unstable by about 9.6 m (6 calibres), as a finless launcher is.
  - **5° of gimbal is ample.** At the divergence's onset (AoA 2.3° at +39 s, q 27.8 kPa) the aero moment about the CoM is 43 kN·m; the gimbal gives 292 kN·m (463 kN × sin 5° × 7.2 m). It could hold AoA up to about 13° at max-q.
  - **The cause: SAS's hold bandwidth.** `vessel::attitude::command` holds the aim with a critically damped PD loop at the fixed natural frequency `HOLD_OMEGA` = 1 rad/s: stiffness I·ω², no knowledge of the aero. The launcher's aerodynamic negative stiffness M_α/I (measured each 0.1 s from the bake about the live CoM, I 5.6e5 kg·m²) passes ω² = 1 s⁻² at +29 s (q 15 kPa), 1.5 at +35 s, 2.0 at max-q (+41 s, q 30 kPa). The closed loop ë + 2ωė + (ω² − M_α/I)e = 0 is unstable once M_α/I > ω². The AoA grows 0.12° (+33 s), 0.27, 0.74, 2.3, 8.4, 18.3° (+42 s): about ×1.75 per second. Then it tumbles.
  - **For FLIGHT's successor (the controller is theirs):** the hold's stiffness must exceed the aero's with margin while in air: e.g. the natural frequency from the state, ω² ≥ k·M_α/I with k about 2-4 (launch vehicle autopilots put the rigid-body control frequency well above the aerodynamic divergence frequency √(M_α/I), here 1.42 rad/s at max-q), within the gimbal's rate (the Limits' `gimbal_step`) and authority; or feed the aero moment forward (I·ω² + M_α as the stiffness). M_α/I can come from the bake (`aero::aero_forces` at a small α about the CoM), which the craft knows. The reproduction: `the_launcher_holds_its_attitude_through_max_q` (ignored, ~3 min; fails today with the AoA past 3°).

- **First batch landed** (bbff754): `docs/technical/physics-verification.md` (the table); `tests/verify_orbits.rs` (two-body against Kepler, J2's secular rates, a year at GEO against the averaged lunisolar torque), `tests/verify_ground.rs` (Earth's spin, the pad an hour, drops never gain energy, Coulomb slides), `tests/verify_aero.rs` (the launcher against slender-body theory; the max-q reproduction, ignored).
- **Second batch** (the commit after bbff754): **bug S1 fixed**: a separation push off a piece's centre of mass created energy (the fairing's halves took 470.45 J from 400 J of springs: the impulse came from the reduced mass alone and the tip-off spin came on top); the impulse is now √(2E/c) with c the pieces' compliance at the push (`split::push_compliance`), so the parting and the spin share exactly E (`tests/verify_separation.rs`; FLIGHT-2's fairing test now expects 7.433 m/s, not 8.22). Verified: the asymmetric body's wobble and the intermediate axis's flip against Landau-Lifshitz's 4K(k) period (live RK4 +1.3e-9, closed form −5e-11; `tests/verify_rigid.rs`); US76 below 80 km against its defining equations every 100 m (5.6e-4 worst, the interpolation's own; `tests/verify_atmosphere.rs`).

- **Third batch** (the commit after a2544f7): two more findings, each with an ignored reproduction that fails today. **F2: a build's pieces never collide** (a first stage sent back at 3 m/s after staging in orbit passes through the second and ends 20.6 m ahead): craft collide only in a bubble around a live controllable leader (D082), a build has no control part, and coasting pieces never fly live; E1's fix never runs for a build (`verify_separation::a_recontact_after_staging_never_creates_energy`). **A1: supersonic drag of slender shapes is 5-6 times theory** (a 10° cone at Mach 2: forebody 0.68 against Taylor-Maccoll's 0.105): the subsonic Cd₀ is kept past Mach 1 and Mach 1.2-5 is a straight line to Newtonian (`verify_aero::a_sharp_cones_supersonic_drag_matches_taylor_maccoll`). Bug hunt: the launcher lit, released and climbing 12 s gives the same bits in 1/60 s, 0.25 s frames and one jump (`the_launcher_lifts_off_the_same_in_any_frames`, ignored, ~100 s).
- **CSVs for the owner** (sim beside reference; VERIFY's scratchpad `/private/tmp/claude-501/-Users-ben-sunscatter/75f9a899-87ee-47f6-858e-90d6c67063ba/scratchpad/verify/`): `verify_two_body.csv`, `verify_j2_secular.csv`, `verify_geo_inclination.csv`, `verify_drop_2m.csv`, `verify_max_q.csv` (the launcher's AoA with the aero stiffness against the hold's through max-q). Rerun any with `VERIFY_CSV=<dir> cargo test -p sim --test verify_<name> [-- --ignored]`.
- **Pushes:** bbff754's and a2544f7's pushes were refused by the pre-push check for `net::fluid_tests::a_pressure_fed_upper_stage_from_the_catalogue_burns` (its craft did not build at those commits after the catalogue's cut-over; not VERIFY's files; it passes on the tree at b8d4d08). The push of b8d4d08 and later carries all of VERIFY's commits.
- **What is left, in order** (for VERIFY's successor):
  1. **A1's fix** (the aero is VERIFY's): from Mach 1, Cd₀ fades to the base's share and the wave drag is taken at the Mach flown, blended toward Newtonian by Mach 5; keep `regimes_join_continuously`; check a sphere against Bailey and Hiatt (1972) and the launcher's C_D through transonic; re-measure FLIGHT's ascents (their numbers move).
  2. When FLIGHT's successor fixes F1 (the hold's bandwidth), un-ignore `the_launcher_holds_its_attitude_through_max_q` and carry the bug hunt on: max-q, staging in flight, the upper stage's burn, an orbit coasted chunked and in one pass.
  3. F2: once the data names a control part (FLIGHT) and the owner rules on uncontrolled pieces near each other (D082, audit gap 15), un-ignore the recontact test.
  4. The heating tests' tolerances catalogued in the table; planet IR and albedo (audit gap 10) against a published LEO thermal case.

## Open for the owner

(Questions met while the owner is away, each with the answer taken.)

1. **Site latitudes are geocentric while Earth's map (ETOPO) is geodetic** (physics-verification.md V1): every Earth feature sits up to 21 km poleward of its true place; Omelek's pad is 6.6 km north. Answer taken: not fixed tonight (it moves the terrain the game draws, the sites and every landed save); recorded as a gap with its fix (a per-body map-latitude convention, geodetic conversion in `surface_point` and the map sampling). The owner decides when.
2. **The coasts' tolerance** (physics-verification.md T1): 187 km along-track after 1,000 LEO orbits from integration error alone; ×0.01 costs 76 % more coast steps for 1.4 km. Answer taken: unchanged tonight (a performance trade-off under D121's scale target, and it changes every coast's golden hash); the measured curve is in `verify_two_body.csv`.
3. **Uncontrolled pieces near each other** (physics-verification.md F2): today they never collide unless a live controllable craft leads a bubble (D082). Answer taken: not changed tonight (D082 is the owner's rule; the control part is FLIGHT's); reproduction written, ignored.
