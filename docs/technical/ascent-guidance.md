# Ascent guidance

**Status: skeleton** (FLIGHT-2, 2026-12-07): built and tested in `sim` on the Falcon 9 Crew of catalog parts; no game or MCP control to start it yet, and no build (`craft_model`) flies it until NETWORKS gives a build thrust. D145: "stage 1 flies a pitch-over and gravity turn, and the upper stage flies closed-loop linear-tangent steering to the target orbit"; "guidance takes a target orbit and reads the craft's performance from what the craft knows (D106). Nothing in it names a vehicle." The system: [avionics](../systems/avionics.md). Layer 2 of D128 ([software-layers.md](software-layers.md)).

## What it is

`sim::systems::ascent` (the program: pure functions and a phase machine) and `sim::vessel::ascent` (the vessel side). Its state is the vessel's software's (`ship_os::Software::ascent`, saved; absent from every save without it, so no `SAVE_VERSION` change), and a split leaves it with the vessel's own piece.

- **Settings** (the vehicle's only say, `ascent::Settings`): the target (perigee and apogee heights above the body's equatorial radius, inclination to its equator), the pitch-over's time after liftoff and its angle from the vertical, north or south of east, the wait between stage presses, the steering's cycle and the seconds it is held at the end. Defaults (E): 10 s, 2°, north, 2 s, 1 s, 5 s.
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

The Space Shuttle's powered explicit guidance in its plane form (the Orbiter wiki's derivation). The thrust's radial share is `f_r(t) = A + B·t + C(t)`, `C` the share that holds gravity less the centrifugal term, linear from now to insertion. With the rocket's acceleration `a(t) = vₑ/(τ − t)`, `τ = vₑ/a₀`, its integrals `b₀ = −vₑ ln(1 − T/τ)`, `b₁ = b₀τ − vₑT`, `c₀ = b₀T − b₁`, `c₁ = c₀τ − vₑT²/2` give `A` and `B` so the radius and the radial speed reach the insertion's (the target's perigee, no radial speed) at the time to go `T`. `T` comes from the angular momentum still wanting: the horizontal thrust's moment `∫ r·a·√(1 − f_r²) dt` (Simpson's rule, 64 intervals, the radius linear), a Newton step on its rate at the end, eight fixed iterations per solution. The plane is the one through the craft at the target's inclination nearest its own motion; the velocity out of it is taken out over the rest of the burn. Solved every cycle, held over the last seconds. The cutoff is on the target's energy: the speed vis-viva gives at the current radius, the committed tick and the tail-off counted (`maneuver::last_ticks`).

## Measured

- **Point-mass upper stage** (`ascent_tests.rs`: 150 kN, 340 s, 12 t with 1.5 t dry, from 80 km and 2.5 km/s at 20°, 30 m/s out of plane, 20 ms ticks): 200 × 250 km at 30° reached as 199.999 × 249.892 km at 30.0000°; 250 × 400 km at 51.6° as 249.998 × 399.606 km at 51.6000°; the same bits twice.
- **The Falcon 9 Crew from LC-39A** (`tests/ascent_guidance.rs`, the default pitch-over): to 200 × 300 km at 51.6°. Liftoff at +2.0 s, pitch-over at +12.0 s, gravity turn from +20.7 s, the booster's burnout at +152.5 s (propellant depleted: burned to depletion, no landing reserve), the presses MECO, separation and the second stage's ignition at +154.5, +156.5, +158.5 s, cutoff at +519.2 s with 0.03 m/s wanting: 198.76 × 300.77 km at 51.593° (osculating, just after cutoff; 198.76 × 299.88 km at +560 s, J2 and the field moving the osculating elements). The same bits in 10 s and 7 s frames. 18 s of test time per flight.

## Not yet

- A game or MCP control to start it and set its settings (the PROGRAMS tab, `configure_program`), D126's switch for it.
- A build (`craft_model`) has no thrust until NETWORKS' engines reach the bridge (exterior-physics-audit.md gap 5); Falcon 1 flies it then, with its settings.
- Insertion is at the perigee: no coast to a higher apogee and second burn (Falcon 1 Flight 4 inserted directly), no restart, no throttle-down for a g limit, no dog-leg beyond the plane's own correction, no launch window (the node is free).
- The software's body model is a point mass: J2 moves the osculating perigee by about a kilometre after cutoff.
