# Ascent guidance

**Status: skeleton** (FLIGHT-2, 2026-12-07): built and tested in `sim` on the Falcon 9 Crew of catalog parts; no game or MCP control to start it yet, and no build (`craft_model`) flies it until NETWORKS gives a build thrust. D145: "stage 1 flies a pitch-over and gravity turn, and the upper stage flies closed-loop linear-tangent steering to the target orbit"; "guidance takes a target orbit and reads the craft's performance from what the craft knows (D106). Nothing in it names a vehicle." The system: [avionics](../systems/avionics.md). Layer 2 of D128 ([software-layers.md](software-layers.md)).

## What it is

`sim::systems::ascent` (the program: pure functions and a phase machine) and `sim::vessel::ascent` (the vessel side). Its state is the vessel's software's (`ship_os::Software::ascent`, saved; absent from every save without it, so no `SAVE_VERSION` change), and a split leaves it with the vessel's own piece.

- **Settings** (the vehicle's only say, `ascent::Settings`): the target (perigee and apogee heights above the body's equatorial radius, inclination to its equator), the pitch-over's time after liftoff and its angle from the vertical, north or south of east, the wait between stage presses, the steering's cycle and the seconds it is held at the end, and the flight-path angle at insertion (`fpa`: 0 inserts at the perigee, level; negative, a lofted insertion diving toward the perigee). Defaults (E): 10 s, 2°, north, 2 s, 1 s, 5 s, 0.
- **Inputs** (`ascent::Inputs`): the navigation solution relative to the body, the engines' readouts, the stage estimate of the engines the throttle runs (`estimate::lit` on `Knowledge`: thrust, mass, Isp), their tail-off and lowest level, whether the clamps hold, whether a stage is left, whether an ignition waits to settle (the computer's own ullage function), and the software's model of the body (μ, equatorial radius, pole, rotation).
- **Outputs** (`ship_os::program::Commands`): the maneuver hold along a direction (the engines' axis, SAS), the throttle, and the next stage (`Commands::stage`: an order from aboard, applied at the next tick's start as the player's Space).

## The phases

| Phase | Flies | Ends when |
|---|---|---|
| Pad | nothing: the launch (ignition, the release at full thrust) is the sequence's, by the player's presses | the clamps let go |
| Rise | up the local vertical | the pitch time after liftoff |
| PitchOver | leaning the pitch angle along the launch heading (the plane's inertial heading from the latitude, sin β = cos i / cos φ, less the ground's speed) | the velocity over the ground has turned as far (or 30 s) |
| Turn | along the velocity over the ground: no angle of attack | no engine burns (burnout) |
| Staging | the same; once every engine is quiet and none waits to settle, the next stage every wait | an engine burns (or none is left: Short) |
| Guided | closed-loop linear-tangent steering (below), full throttle; the last ticks throttled to the target's energy | the cutoff (or the engines stop: Staging again) |
| TailOff | throttle closed | the engines are quiet: Done |

Input that conflicts with what it commands hands the craft to the pilot as it was flying (D126, the planned burns' rule: `maneuver::conflicts`, `handover`): Manual.

## The steering

The Space Shuttle's powered explicit guidance in its plane form (the Orbiter wiki's derivation). The thrust's radial share is `f_r(t) = A + B·t + C(t)`, `C` the share that holds gravity less the centrifugal term, linear from now to insertion. With the rocket's acceleration `a(t) = vₑ/(τ − t)`, `τ = vₑ/a₀`, its integrals `b₀ = −vₑ ln(1 − T/τ)`, `b₁ = b₀τ − vₑT`, `c₀ = b₀T − b₁`, `c₁ = c₀τ − vₑT²/2` give `A` and `B` so the radius and the radial speed reach the insertion's at the time to go `T`: the target's perigee with no radial speed, or with `fpa` set the point of the target orbit near its perigee where its flight-path angle is `fpa` (`Target::insertion_at`: true anomaly ν = γ + asin(sin γ/e), from e·sin ν = tan γ·(1 + e·cos ν); |sin γ| held under e), its radius, radial and horizontal speed the terminal state (FLIGHT-4). With a negative `fpa` the stage climbs above the perigee and inserts diving toward it: a lofted insertion, which a low-thrust upper stage flies to spend less against gravity. `T` comes from the angular momentum still wanting: the horizontal thrust's moment `∫ r·a·√(1 − f_r²) dt` (Simpson's rule, 64 intervals, the radius linear), a Newton step on its rate at the end, eight fixed iterations per solution. The plane is the one through the craft at the target's inclination nearest its own motion; the velocity out of it is taken out over the rest of the burn. Solved every cycle, held over the last seconds. The cutoff is on the target's energy: the speed vis-viva gives at the current radius, the committed tick and the tail-off counted (`maneuver::last_ticks`).

## Measured

- **Point-mass upper stage** (`ascent_tests.rs`: 150 kN, 340 s, 12 t with 1.5 t dry, from 80 km and 2.5 km/s at 20°, 30 m/s out of plane, 20 ms ticks): 200 × 250 km at 30° reached as 199.999 × 249.892 km at 30.0000°; 250 × 400 km at 51.6° as 249.998 × 399.606 km at 51.6000°; the same bits twice.
- **The Falcon 9 Crew from LC-39A** (`tests/ascent_guidance.rs`, the default pitch-over): to 200 × 300 km at 51.6°. Liftoff at +2.0 s, pitch-over at +12.0 s, gravity turn from +20.7 s, the booster's burnout at +152.5 s (propellant depleted: burned to depletion, no landing reserve), the presses MECO, separation and the second stage's ignition at +154.5, +156.5, +158.5 s, cutoff at +519.2 s with 0.03 m/s wanting: 198.76 × 300.77 km at 51.593° (osculating, just after cutoff; 198.76 × 299.88 km at +560 s, J2 and the field moving the osculating elements). The same bits in 10 s and 7 s frames. 18 s of test time per flight.

- **A lofted insertion** (`ascent_tests::a_lofted_insertion_dives_to_its_perigee`, the same point-mass stage): to 200 × 1,000 km at 30° entered at γ −2°: by hand the insertion is at ν −39.51°, 282.487 km; flown, cutoff at +228.4 s at 282.485 km and γ −1.9982°, the orbit 200.013 × 998.732 km.

## A build flies it (FLIGHT-3)

A build of the craft model (`craft::interior`, its engines on `net::fluid`) flies the same program: its engines read Running while they give thrust and Off otherwise (a chamber still filling reads Off, so the steering never solves on no thrust; E until the data network carries the controllers' readouts), the stage estimate is the engines' output now over the mass, there is no throttling (the lowest level is full) and no tail-off (a shutdown shuts the valves at the tick's end; the cutoff counts the committed tick). Its stages are the build's sequence (`from_model::default_sequence`: from the lowest engines up, each segment's engines then each separation; on a pad the clamps' release after the first ignition), run by the vessel (`vessel::ship::build_stage`). Closing the throttle shuts every engine (D114). Started in flight (not on the ground) the program guides the burning stage, or presses the next stage of one waiting to light.

**Measured:** the generic launcher's upper stage made pressure-fed (`tests/interior_flight.rs`, a test variant: `engine-30kN-pf` on a 5° gimbal, its tank at 1.45 MPa from a 0.5 m³ helium bottle, 6,142 kg) from 100 km and 3.0 km/s at 15° in the target's plane to **200.000 × 250.282 km at 29.9999° for a 200 × 250 km, 30° target**: its stage pressed at +2.02 s, steering from +2.04 s, cutoff at +427.54 s with 0.08 m/s past the target's energy, 1,115.7 kg left; 37.70 → 37.08 kN at Pc 1.187 → 1.168 MPa. Its time series: `SUNSCATTER_FLIGHT_CSV=<dir> cargo test -p sim --test interior_flight -- --ignored guidance` (184 s).

## Not yet

- A game or MCP control to start it and set its settings (the PROGRAMS tab, `configure_program`), D126's switch for it.
- The whole generic launcher from the pad: its first stage's gas-generator cycle (NETWORKS); Falcon 1 then, with its settings.
- Insertion is near the perigee (at it, or lofted to a flight-path angle): no coast to a higher apogee and second burn (Falcon 1 Flight 4 inserted directly), no restart, no throttle-down for a g limit, no dog-leg beyond the plane's own correction, no launch window (the node is free).
- The software's body model is a point mass: J2 moves the osculating perigee by about a kilometre after cutoff.
