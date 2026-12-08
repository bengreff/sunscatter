# Ascent guidance

**Status: skeleton** (FLIGHT-2, 2026-12-07; FLIGHT-5, 2026-12-08: the jettison rule, the program's switch and config menu in the game and MCP): built and tested in `sim` on the Falcon 9 Crew of catalog parts and the catalogue's builds. D145: "stage 1 flies a pitch-over and gravity turn, and the upper stage flies closed-loop linear-tangent steering to the target orbit"; "guidance takes a target orbit and reads the craft's performance from what the craft knows (D106). Nothing in it names a vehicle." The system: [avionics](../systems/avionics.md). Layer 2 of D128 ([software-layers.md](software-layers.md)).

## What it is

`sim::systems::ascent` (the program: pure functions and a phase machine) and `sim::vessel::ascent` (the vessel side). Its state is the vessel's software's (`ship_os::Software::ascent`, saved; absent from every save without it, so no `SAVE_VERSION` change), and a split leaves it with the vessel's own piece.

- **Settings** (the vehicle's only say, `ascent::Settings`): the target (perigee and apogee heights above the body's equatorial radius, inclination to its equator), the pitch-over's time after liftoff and its angle from the vertical, north or south of east, the wait between stage presses, the steering's cycle and the seconds it is held at the end, the flight-path angle at insertion (`fpa`: 0 inserts at the perigee, level; negative, a lofted insertion diving toward the perigee), and the free-molecular heating under which a jettison is pressed (`jettison`). Defaults (E): a 200 km circular orbit at 0°, 10 s, 2°, north, 2 s, 1 s, 5 s, 0, 1,135 W/m².
- **Started as a ship-computer program** (D126: a switch with a config menu; `Software::ascent_slot`, `ascent_settings`, both saved with serde defaults, no `SAVE_VERSION` change): `configure("ascent", …)` sets the settings (`Settings::configure`: all or none, checked), the switch on `press` by default, `auto` starts it once, a press starts it (again after it ended), `off` ends one waiting on the pad or flying and hands the craft to the pilot. It starts at the vessel's time in any phase (each pass of the advance: `Vessel::start_wanted_ascent`), with the helm's controls as its baseline. The game's PROGRAMS tab shows it as a row (`game::systems_screen::programs::ascent`), and MCP sets it with `configure_program` (`perigee_m`, `apogee_m`, `inclination_deg`, `pitch_time_s`, `pitch_deg`, `stage_wait_s`, `insertion_deg`, `jettison_w_m2`), `set_switch` and `press` (`program: "ascent"`), the player's way.
- **Inputs** (`ascent::Inputs`): the navigation solution relative to the body, the engines' readouts, the stage estimate of the engines the throttle runs (`estimate::lit` on `Knowledge`: thrust, mass, Isp), their tail-off and lowest level, whether the clamps hold, whether a stage is left, whether an ignition waits to settle (the computer's own ullage function), and the software's model of the body (μ, equatorial radius, pole, rotation).
- **Outputs** (`ship_os::program::Commands`): the maneuver hold along a direction (the engines' axis, SAS), the throttle, and the next stage (`Commands::stage`: an order from aboard, applied at the next tick's start as the player's Space).

## The phases

| Phase | Flies | Ends when |
|---|---|---|
| Pad | nothing: the launch (ignition, the release at full thrust) is the sequence's, by the player's presses | the clamps let go |
| Rise | up the local vertical | the pitch time after liftoff |
| PitchOver | leaning the pitch angle along the launch heading (the plane's inertial heading from the latitude, sin β = cos i / cos φ, less the ground's speed) | the velocity over the ground has turned as far (or 30 s) |
| Turn | along the velocity over the ground: no angle of attack; a jettison pressed when due (below) | no engine burns (burnout) |
| Staging | the same; once every engine is quiet and none waits to settle, the next stage every wait | an engine burns (or none is left: Short) |
| Guided | closed-loop linear-tangent steering (below), full throttle; the last ticks throttled to the target's energy; a jettison pressed when due | the cutoff (or the engines stop: Staging again) |
| TailOff | throttle closed | the engines are quiet: Done |

**The jettison** (a fairing's; layer 2, D128, from the craft's own state): while an engine burns (Turn, Guided), when the next stage of the sequence only lets ties go (a fairing's seam and, with it, its halves' hinges: `vessel::ascent::jettison_next`) and the free-molecular heating ½ρv³ the craft estimates (from the air it flies in, exact until air data and an atmosphere model fly) is under `Settings::jettison` (1,135 W/m², 0.1 BTU/ft²/s: the criterion launchers fly their fairing separation to, E), it presses Space, at most once a stage wait. A build's sequence has the jettison after its segment's ignition (`from_model::default_sequence`). The clamshell's halves then swing off their hinges on the seam's springs (`vessel::split::hinged_push`).

Input that conflicts with what it commands hands the craft to the pilot as it was flying (D126, the planned burns' rule: `maneuver::conflicts`, `handover`): Manual.

## The steering

The Space Shuttle's powered explicit guidance in its plane form (the Orbiter wiki's derivation). The thrust's radial share is `f_r(t) = A + B·t + C(t)`, `C` the share that holds gravity less the centrifugal term, linear from now to insertion. With the rocket's acceleration `a(t) = vₑ/(τ − t)`, `τ = vₑ/a₀`, its integrals `b₀ = −vₑ ln(1 − T/τ)`, `b₁ = b₀τ − vₑT`, `c₀ = b₀T − b₁`, `c₁ = c₀τ − vₑT²/2` give `A` and `B` so the radius and the radial speed reach the insertion's at the time to go `T`: the target's perigee with no radial speed, or with `fpa` set the point of the target orbit near its perigee where its flight-path angle is `fpa` (`Target::insertion_at`: true anomaly ν = γ + asin(sin γ/e), from e·sin ν = tan γ·(1 + e·cos ν); |sin γ| held under e), its radius, radial and horizontal speed the terminal state (FLIGHT-4). With a negative `fpa` the stage climbs above the perigee and inserts diving toward it: a lofted insertion, which a low-thrust upper stage flies to spend less against gravity. `T` comes from the angular momentum still wanting: the horizontal thrust's moment `∫ r·a·√(1 − f_r²) dt` (Simpson's rule, 64 intervals, the radius linear), a Newton step on its rate at the end, eight fixed iterations per solution. The plane is the one through the craft at the target's inclination nearest its own motion; the velocity out of it is taken out over the rest of the burn. Solved every cycle, held over the last seconds. The cutoff is on the target's energy: the speed vis-viva gives at the current radius, the committed tick and the tail-off counted (`maneuver::last_ticks`).

## Measured

- **Point-mass upper stage** (`ascent_tests.rs`: 150 kN, 340 s, 12 t with 1.5 t dry, from 80 km and 2.5 km/s at 20°, 30 m/s out of plane, 20 ms ticks): 200 × 250 km at 30° reached as 199.999 × 249.892 km at 30.0000°; 250 × 400 km at 51.6° as 249.998 × 399.606 km at 51.6000°; the same bits twice.
- **The Falcon 9 Crew from LC-39A** (`tests/ascent_guidance.rs`, the default pitch-over): to 200 × 300 km at 51.6°. Liftoff at +2.0 s, pitch-over at +12.0 s, gravity turn from +20.7 s, the booster's burnout at +152.5 s (propellant depleted: burned to depletion, no landing reserve), the presses MECO, separation and the second stage's ignition at +154.5, +156.5, +158.5 s, cutoff at +519.2 s with 0.03 m/s wanting: 198.76 × 300.77 km at 51.593° (osculating, just after cutoff; 198.76 × 299.88 km at +560 s, J2 and the field moving the osculating elements). The same bits in 10 s and 7 s frames. 18 s of test time per flight.

- **A lofted insertion** (`ascent_tests::a_lofted_insertion_dives_to_its_perigee`, the same point-mass stage): to 200 × 1,000 km at 30° entered at γ −2°: by hand the insertion is at ν −39.51°, 282.487 km; flown, cutoff at +228.4 s at 282.485 km and γ −1.9982°, the orbit 200.013 × 998.732 km.

## A build flies it (FLIGHT-3)

A build of the craft model (`craft::interior`, its engines on `net::fluid`) flies the same program: its engines read Running while they give thrust and Off otherwise (a chamber still filling reads Off, so the steering never solves on no thrust; E until the data network carries the controllers' readouts), the stage estimate is the engines' output now over the mass, there is no throttling (the lowest level is full) and no tail-off (a shutdown shuts the valves at the tick's end; the cutoff counts the committed tick). Its stages are the build's sequence (`from_model::default_sequence`: from the lowest engines up, each segment's engines then each separation; on a pad the clamps' release after the first ignition), run by the vessel (`vessel::ship::build_stage`). Closing the throttle shuts every engine (D114). Started in flight (not on the ground) the program guides the burning stage, or presses the next stage of one waiting to light.

**Measured:** the generic launcher's upper stage made pressure-fed (`tests/interior_flight.rs`, a test variant: `engine-30kN-pf` as a test design gimballing ±5° under two electromechanical actuators, 4 cm of stroke at 5 cm/s, so 12.5°/s (until FLIGHT-4 an ideal gimbal added to the type), its tank at 1.45 MPa from a 0.5 m³ helium bottle, 6,142 kg) from 100 km and 3.0 km/s at 15° in the target's plane to **200.000 × 250.746 km at 29.9999° for a 200 × 250 km, 30° target** (250.282 with the ideal gimbal): cutoff at +428.0 s, 1,115.8 kg left; 37.70 → 37.08 kN at Pc 1.187 → 1.168 MPa. Its time series: `SUNSCATTER_FLIGHT_CSV=<dir> cargo test -p sim --test interior_flight -- --ignored guidance` (184 s).

**From the pad, the catalogue's builds** (FLIGHT-5, 2026-12-08, `tests/launcher_flight.rs`, ignored, a release build, at 9ce725b: NETWORKS-3's regen jacket (4def05d), VERIFY-2's M1 (the fairing's surface flies), A1 and A3 (supersonic and base drag), T1; each stage loaded as its craft file loads it, the designers' fills for the engines' design mixture ratio; FLIGHT-4's `loaded_for_its_engines` is deleted):
- **Falcon 1 Flight 4** (pitch-over 3.5° at +12 s, 4 s between presses), against falcon1.md 10.1 and FLIGHT-4's flight (no fairing surface, the old drag, its first stage loaded down by 3.3 t of LOX for an O/F of 1.61):

  | Check | FLIGHT-5 | FLIGHT-4 | Flight 4 (band) | Why it moved |
  |---|---|---|---|---|
  | Liftoff mass (kg) | 26,836 | not recorded (3.3 t of LOX less) | 27,743 ± 1 % | the design loading; the build is 730 kg light (falcon1.md 10.2) |
  | Liftoff T/W | 1.325 | 1.4 (stated) | 1.275 ± 0.03 | heavier at the design loading |
  | Mach 1 (s) | 53.5 | 50.5 | 54 ± 4 | heavier; pass |
  | Max-q (s, kPa) | 67.0, 38.9 | 63.0, 38.6 | 68 ± 5 | heavier, the fairing's surface; pass |
  | MECO (s) | 145.7 (RP-1 out, 598 kg LOX left) | 126.7 | 157 ± 3 | the jacket: O/F 2.08 for the stage (was 1.61), so its RP-1 lasts 19 s longer; still 11 s early: the Merlin's flow on the network is about 7 % over the published 137.6 kg/s |
  | Separation, ignition (s) | 149.7, 153.7 | 130.8, 134.8 | MECO + 5, + 3 | follow MECO (one 4 s wait) |
  | 100 km (s) | 180.5 | 149.0 | 168 ± 6 | a lower trajectory with the heavier stage; fail |
  | Fairing | burns: past 620 K at +114.7 s (Mach 5) | not flown (no surface, M1) | jettisoned at 195 ± 3 s, 125-140 km | M1: the fairing now has a surface, and the catalogue's (0.6 mm CFRP faces on a sharp ogive, no TPS) cannot take Mach 5 at 40 km |
  | Adapter | past 750 K at +157.9 s: RatSat and the flight computer lost | intact | intact | exposed once the fairing burned |
  | SECO (s) | 469.5 | 476.7 | 571 ± 10 | the bare stage (no payload, adapter or fairing) |
  | Orbit (km, °) | 330.00 × 683.44 at 8.9999 | 329.99 × 555.64 at 9.0005 | 330.5 ± 15 × 650-685 ± 30 at 8.99 ± 0.15 | the jacket's Δv, and 400 kg less on the upper stage |

  Thicker CFRP faces (1.5 mm, 2.6 mm: up to the published fairing's 145 kg) only delay the burn (+124.9 s, +135.7 s); the adapter follows at +158 s. The real fairing (aluminium skin and stringers, a blunt nose) survived to its jettison at +195 s.
- **The jettison by the guidance** (`falcon_1_jettisons_its_fairing_when_the_air_no_longer_heats_it`, Falcon 1's upper stage separated above the air, climbing from 100 km at 3.4 km/s): the guidance lights the Kestrel and presses the jettison at +7.22 s at 110 km (½ρv³ 1,194 W/m² on the last half-second sample before, falling through 1,135); the seam's release fires and the halves swing off their hinges; the payload stays and the Kestrel burns on.
- **The generic launcher** (11° at +10 s): max-q 61.1 kPa at +58.0 s; the fairing past 620 K at +83.7 s; the adapter (flight computer, payload) past 750 K at +99.4 s; staged at +104.5 s with no flight computer, the stage tumbles and falls back.
- **The mission test (D122)** in the headless game through MCP (FLIGHT-5): Falcon 1 at Omelek, the guidance configured, switched on and launched by the player's agent's calls (`configure_program`, `set_switch`, two `stage`s); the same flight as the test's: the fairing and the adapter lost, the bare stage to 330.5 × 684.5 km (osculating at cutoff; the Orbital menu's 330.5 × 665.2 km above the ellipsoid under the predicted path's apsides) at 9.00°, "cutoff on the target (0.23 m/s left)".
- Time series (t, altitude, height, speed, ground speed, flight-path angle, angle of attack, q, Mach, mass, thrust, each engine's chamber pressure, phase; every 0.5 s): `SUNSCATTER_FLIGHT_CSV=<dir> cargo test -p sim --release --test launcher_flight -- --ignored`.

## Not yet

- Orbit from the pad: both builds fly the whole ascent but fall short of the target's energy (above); the regen jacket (NETWORKS) and A1's drag (VERIFY) are the gaps.
- Insertion is near the perigee (at it, or lofted to a flight-path angle): no coast to a higher apogee and second burn (Falcon 1 Flight 4 inserted directly), no restart, no throttle-down for a g limit, no dog-leg beyond the plane's own correction, no launch window (the node is free).
- The software's body model is a point mass: J2 moves the osculating perigee by about a kilometre after cutoff.
