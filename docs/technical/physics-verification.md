# Physics verification: every exterior law against a known answer

**Status: in progress** (VERIFY, [brief-verify.md](../plans/brief-verify.md); started 2026-12-07 night). One row per law the rocket flies in: its code owner ([owners.md](../owners.md)), the independent reference (an analytic solution, a published table or experiment, a conservation law), the test, the measured error, the verdict. A passing old test counts only when it compares against an independent reference. Every number is **measured** by the test named unless marked (derived) or (E, guessed).

Verdicts: **verified** (matches its reference within the reference's own accuracy), **within tolerance** (matches within a stated band, with the gap explained), **bug found → fixed in `<hash>`**, **gap** (a known shortfall, not fixed here, with who owns it), **finding** (correct physics, wrong behaviour elsewhere).

Start points: [exterior-physics-audit.md](exterior-physics-audit.md) (the gaps, ranked) and [overview.md](../overview.md) section 3. CSV curves for the owner (sim beside reference) are written by the tests when `VERIFY_CSV=<dir>` is set; this night's are listed in the brief's State.

## 1. The table

### 1.1 Gravity and orbits

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| Two-body motion by the coasts' integrator (DOP853 at `coast_tolerance`) | `sim::integrate`, `vessel::segment` | Kepler's solution (mean anomaly linear in time), solved in the test; energy and angular momentum conserved | `verify_orbits::two_body_coasts_follow_kepler_within_their_tolerance` | a day (15 orbits, 7,000 km, e 0.1): 32.2 m from Kepler, energy 7.5e-8; tolerance ×0.01: 0.218 m (error ∝ tolerance, steps ∝ tol^(−1/8): the 8th order holds). 1,000 orbits (67.5 d): energy 5.1e-6, **186.7 km** along-track; ×0.01: 1.38 km for 76 % more steps | **verified** (the integrator); the coast tolerance's long-arc drift is **open for the owner** (section 3) |
| J2 secular rates (node, periapsis) | `sim::gravity` (`Field::j2`) | Kozai's first-order secular rates from the orbit-averaged elements (Vallado 4th ed. eqs. 9-41, 9-42) | `verify_orbits::j2_turns_the_node_and_the_periapsis_at_the_secular_rates` | 30 days, 7,000 km, e 0.05, 40°: node +0.162 %, periapsis +0.225 %; J2/10 (tolerance ×0.01): +0.016 %, +0.025 % (the residual is the first-order theory's, of order J2). At the coast tolerance this orbit's periapsis drifts ~4e-4 °/day from the integrator | **verified** |
| The Moon's and Sun's pull on an orbit | `sim::forces`, `sim::world`, ephemeris | the orbit-averaged quadrupole torque of the Moon and Sun from the same DE440 ephemeris, with J2's precession, integrated in the test; published 0.75-0.95°/year (Soop, *Handbook of Geostationary Orbits*) | `verify_orbits::the_moon_and_sun_tilt_a_geostationary_orbit_at_the_averaged_rate` | a year at GEO from the equator: 0.8506° against 0.8409° (+1.15 %: the quadrupole theory leaves out (a/d)² = 1.2 % for the Moon, derived); the tilt's direction 0.06° from theory's | **verified** |
| Earth's field to degree 30 and the Moon's, Jupiter's | `sim::gravity` | pyshtools 4.14 on the published files (GGM05C, GRGM1200A, Juno) | `gravity_fields::shipped_fields_match_an_independent_evaluation_of_the_published_files` (existing) | per the test's own tolerance | **verified** (existing) |
| Orbits shaped by real fields | `sim::gravity` | Apollo 16's PFS-2 crash, PFS-1 survival, GEO drift to the stable longitudes, sun-synchronous precession, MRO's frozen orbit | `gravity_fields` (existing) | per each test | **verified** (existing) |

### 1.2 Earth's rotation and the launch site

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| Earth's spin rate | `sim::body` (rotation) | WGS84 ω = 7.292115e-5 rad/s (NIMA TR8350.2) | `verify_ground::the_ground_carries_the_pad_at_earths_rotation` | 7.2921154e-5 rad/s (+5e-8; the IAU W rate with its pole precession) | **verified** |
| The ground's velocity at the pad | `sim::vessel` (landed) | v = ω × r | same | |v − ω × r| under 1e-9 of 459.28 m/s | **verified** |
| A site's latitude | `sim::body` (`surface_point`, `terrain::lat_lon`) | WGS84 geodetic coordinates (how sites and ETOPO's map are published) | same | the sim takes 9.048° as **geocentric**: the pad stands at geodetic 9.108°, **6.6 km north** of Omelek (LC-39A: 17.9 km, derived; up to 21.4 km at 45°). ETOPO's geodetic rows are sampled at geocentric latitudes, so the whole terrain sits displaced poleward by the same amount and the pad still stands on its own terrain | **gap V1** (section 2) |

### 1.3 Ground contact

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| A body at rest stays at rest (on the pad's clamps, then on its engines) | `sim::contact`, `vessel` (landed) | conservation: no drift, no waking | `verify_ground::the_launcher_stays_put_on_its_pad_for_an_hour` | an hour each in 1/60 s frames: drift 3.9e-9 m (rounding), landed throughout | **verified** |
| Contact never creates energy | `sim::contact` | energy of the motion relative to the rotating ground (with spin, point-mass gravity, the centrifugal potential) never rises after the first contact | `verify_ground::a_drop_onto_the_engines_never_gains_energy` | drops of 5 cm, 0.5 m, 2 m: the most after the first contact is 0.29, 3.11, 15.36 J/kg below the start (58-79 % of the drop's energy gone); at rest in 1.2-1.9 s, intact. At rest it stays put: its height in Earth's body-fixed frame moves under 1e-5 m from 3 s to 6 s, 5.23 cm below where `landed_at` stood it (the hull springs' compression under its weight: they are held below the 2 ms substep's stability limit, audit gap 7). **The first CSV's slow sinking (−0.07 m at 1 s to −0.65 m at 6 s) was the measurement's**: heights were taken along the start's up in inertial axes, which the ground turns away from at ω, reading R·cos²φ·(1 − cos ωt) = 0.60 m at 6 s (derived); now in body-fixed axes | **verified** |
| Coulomb friction | `sim::contact` (`friction_force`) | a slide stops in v²/(2μg) (μ 0.5, g with J2's radial part), less the 2 ms explicit substep's bias v·dt/2 | `verify_ground::a_slide_stops_in_the_coulomb_distance` | 0.5-6 m/s: within 0.1 % and 0.2 mm of the reference (Coulomb alone: −1.6 % at 0.5 m/s, −0.17 % at 6 m/s: the substep's bias, explained) | **verified** |

### 1.3b Separation

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| A split by stored energy (springs) on the axis | `vessel::split` (`push_apart`) | conservation: momentum and angular momentum unchanged, kinetic energy (motion and spin, centre-of-mass frame) up by exactly E | `verify_separation::staging_conserves_momentum_and_adds_exactly_the_springs_energy` | the launcher's staging (1,000 J): momentum moved 4.2e-8 N·s of 2.0e8 (rounding), angular momentum 1.3e-6 N·m·s (rounding), kinetic energy +1,000.0000 J | **verified** |
| A push off the centre of mass (tip-off) | `vessel::split` | the same, with the energy shared between the parting and the spin: J = √(2E/c), c = Σ 1/m + (r×n)·I⁻¹(r×n) | `verify_separation::an_off_centre_push_adds_exactly_the_springs_energy` | the fairing's halves (400 J at the seam): **470.45 J before the fix** (+17.6 %: the push was √(2Eμ) from the masses alone, and the tip-off spun the halves up on top); 400.0000 J after; the halves part at 7.433 m/s (was 8.22) spinning at 1.40 and 1.53 rad/s | **bug S1 found → fixed** (this commit) |
| A recontact after staging (energy never created; the pieces do not pass through) | `vessel::bubble`, `sim::proximity` | conservation; the pieces touch | `verify_separation::a_recontact_after_staging_never_creates_energy` (ignored: fails today) | the first stage sent back at 3 m/s **passes through** the second and ends 20.6 m ahead: neither piece is controllable (a build has no control part) and both coast, so no bubble forms | **finding F2** (section 2) |

### 1.4 Aerodynamics

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| A slender body's normal force and pitching moment (the generic launcher) | `sim::aero` (`slender`, `crossflow`) | Munk's slender-body theory (C_Nα = 2 at the nose's l − V/S_b) with Allen-Perkins crossflow (Jorgensen, NASA TR R-474: η 0.66, C_dc 1.2), from the craft's own outline | `verify_aero::the_launchers_normal_force_and_moment_match_slender_body_theory` | α 1-4°, Mach 0.5-2: C_N +8.7 to +10.9 %, centre of pressure 1.0-1.1 m aft of theory's, **pitching moment about the CoM −1.5 to −3.3 %**. Statically unstable by 9.6 m (6 calibres), as a finless launcher is | **verified** |
| A sharp cone's supersonic drag | `sim::aero` (the regimes' blend, `wave`, `base`) | Taylor-Maccoll's exact conical flow (Anderson, *Modern Compressible Flow* §10.4), solved in the test (10° at Mach 2: C_p 0.1045; NACA 1135's charts agree) | `verify_aero::a_sharp_cones_supersonic_drag_matches_taylor_maccoll` (ignored: fails today) | forebody drag (axial less the base's), Cd₀ 0.4 as every build has: 10° cone 0.78, 0.68, 0.47, 0.26 at Mach 1.5, 2, 3, 4 against 0.124, 0.105, 0.088, 0.079 (**5-6 times theory**); 15° cone 0.84, 0.74, 0.53, 0.33 against 0.240, 0.202, 0.173, 0.161; Mach 6 (Newtonian): 0.056 and 0.124 against 0.072 and 0.150 | **finding A1** (section 2) |
| Newtonian sphere and cone, free molecular sphere, the Wilmoth bridge, flat-plate friction (Blasius, turbulent, van Driest), base pressure | `sim::aero` | Anderson's Newtonian integrals; Cd = 2 free molecular; Wilmoth et al. AIAA 97-2510; Blasius; van Driest | `aero::tests` (existing) | per each test (3 % for the Newtonian cases) | **verified** (existing) |

### 1.5 The atmosphere

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| US76 density, pressure, temperature | `sim::body::atmosphere` | US Standard Atmosphere 1976, Table I at 10 heights from 0 to 1,000 km | `body::atmosphere::tests::earth_matches_the_us_standard_atmosphere_1976` (existing) | within 0.1 % (p, ρ), 0.02 K | **verified** (existing) |
| US76 below 80 km, everywhere | `sim::body::atmosphere` | US76's defining equations (geopotential layers, lapse rates, hydrostatics; NOAA-S/T 76-1562 Table 4), evaluated in the test | `verify_atmosphere::the_atmosphere_is_us76_from_its_defining_equations` | every 100 m: T within 0.0006 K, p 5.6e-4, ρ 4.6e-4 (worst at 10.5 km: the 1 km rows' log-linear interpolation, 5.7e-4 there, derived) | **verified** |

### 1.6 Heating

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| Stagnation heating (Sutton-Graves), radiative (Tauber-Sutton), flat plate, wedge, cone, hemisphere (Lees), free molecular | `sim::thermal` | Sutton & Graves NASA TR R-376 points; Tauber-Sutton 1991 (Stardust, lunar return); the classic correlations | `thermal::heating_tests` (existing) | per each test | **verified** (existing; tolerances to be catalogued) |
| A skin cell's and a heated node's temperature | `sim::thermal` | radiative equilibrium (q = εσT⁴); a node's analytic steady state; energy conserved by conduction | `thermal::tests::an_isolated_cell_relaxes_to_radiative_equilibrium`, `a_heated_node_settles_at_the_analytic_temperature`, `conduction_conserves_energy` (existing) | per each test | **verified** (existing) |

### 1.7 Rigid-body motion

| Law | Owner | Reference | Test | Measured | Verdict |
|---|---|---|---|---|---|
| Torque-free rotation (exact, Jacobi elliptic), symmetric top | `sim::rigid` | a fine RK4 integration; the symmetric top's analytic precession | `rigid::tests` (existing) | per each test | **verified** (existing) |
| An asymmetric body's wobble and the intermediate axis's flip | `sim::rigid` (`tick`, `FreeRotation`) | Landau & Lifshitz §37: Ω₂'s period 4K(k)/√((I₃−I₂)(M²−2EI₁)/(I₁I₂I₃)), Ω₃ between its analytic extremes; K(k) by the AGM in the test | `verify_rigid::an_asymmetric_body_wobbles_and_flips_at_the_analytic_period` | moments 1:2:3, full tensor: wobble period 6.3311 s, live RK4 at 20 ms +1.3e-9, closed form −5e-11; the flip (k² 0.9999) 39.1057 s, +7e-11 and −7e-11; Ω₃'s extremes within 2e-9 rad/s | **verified** |

### 1.8 The generic launcher's bug hunt (rule 4 and the ascent)

| Check | Test | Measured | Verdict |
|---|---|---|---|
| The launcher lit on its pad, released, climbing 12 s under the generic guidance (contact, clamps, the fluid network, aero, the attitude hold all live) gives the same bits in 1/60 s frames, 0.25 s frames and one jump | `verify_aero::the_launcher_lifts_off_the_same_in_any_frames` (ignored, ~100 s) | identical bits, climbing at 56 m/s after 12 s | **verified** |
| An hour on the pad, an hour on its engines | `verify_ground::the_launcher_stays_put_on_its_pad_for_an_hour` | drift 3.9e-9 m | **verified** |
| Through max-q | `verify_aero::the_launcher_holds_its_attitude_through_max_q` (the catalogue's launcher, its own 5° gimbals) | tumbled from +33 s; with the hold scheduled on the air (FLIGHT-4) the angle of attack stays under 0.01° from +19 s through max-q (40.5 kPa at +57 s), its largest 1.3° at +14 s in the pitch-over (q 2.8 kPa) | **F1 fixed** |
| Staging in orbit; a recontact | `verify_separation` | energy exact after S1's fix; pieces pass through each other | **S1 fixed; finding F2** |

## 2. Bugs, findings and gaps

| # | What | Size | Status |
|---|---|---|---|
| F1 | **The generic launcher loses attitude near max-q** (FLIGHT-3's run, the lead's lead). Not the aero (its moment is theory's within 3 %) nor the gimbal (5° gives 292 kN·m against 43 kN·m at the onset): SAS's hold is a PD loop of fixed natural frequency `HOLD_OMEGA` = 1 rad/s (stiffness I·ω²), and the launcher's aerodynamic negative stiffness M_α/I passes ω² = 1 s⁻² at +29 s (q 15 kPa), reaching 2.0 s⁻² at max-q. The loop ë + 2ωė + (ω² − M_α/I)e = 0 diverges: AoA 0.12° (+33 s) to 18° (+42 s), ×1.75 a second, then it tumbles. | A for Falcon 1 | **fixed** (FLIGHT-4): a craft of parts' hold has stiffness I·ω² plus the air's stiffness the craft estimates from its own aero model each tick (fed forward at any error), ω raised to √(M_α/I) where the air is unstable and capped per axis by the authority and by the gimbal actuators' bandwidth (attitude-holds.md); the reproduction is un-ignored and passes |
| V1 | **Site latitudes are geocentric; Earth's map is geodetic.** `BodyPhysical::surface_point` and `terrain::lat_lon` use geocentric latitude; ETOPO 2022 (Earth's heightmap) is on WGS84 geodetic coordinates. Every Earth surface feature, pads included, sits poleward of its true place by φ_geodetic − φ_geocentric (6.6 km at Omelek, 17.9 km at LC-39A, 21.4 km at 45°, derived). Self-consistent (what is drawn is what is touched; the pad stands on its own terrain); it moves the launch latitude (Omelek's minimum inclination 9.108° for 9.048°), ground tracks and the sites against the stars. Mars's MOLA map is planetocentric and the Moon is a sphere, so the fix is per body: a map-latitude convention in `body.ron`, geodetic conversion in `surface_point` and the map sampling, and every landed save moved. | B | **gap**, open for the owner (it touches the game's terrain, the sites and saves) |
| S1 | **A separation push off a piece's centre of mass created energy.** `split::push_apart` took the impulse √(2Eμ) from the masses alone and added the tip-off spin on top: the fairing's halves took 470.45 J from 400 J (+17.6 %). | B | **fixed** (a2544f7): J = √(2E/c), c the pieces' compliance at the push (`split::push_compliance`) |
| F2 | **A build's pieces never collide with each other.** Craft collide only in a bubble around a live, controllable leader (D082); a build has no control part (FLIGHT reverted one: nothing in the data names the flight computer), so its pieces never lead one, and in orbit coasting pieces never fly live. After staging, a first stage sent back at 3 m/s passes through the second; E1's fix (only the overlapping part pairs exempt) never runs for a build. When FOUNDATION deletes Falcon 9, E1's reproduction goes with it. | A for Falcon 1 Flight 3's recontact | **finding**: the control part is FLIGHT's (the data must name the flight computer); the bubble rule for uncontrolled pieces near each other (audit gap 15) is D082's, open for the owner |
| A1 | **Supersonic drag of slender shapes is several times too high.** The subsonic Cd₀ drag (a craft property, 0.4 for every build: audit gap 7) is kept through the supersonic range, and from Mach 1.2 to 5 the force is a straight line from Mach 1.2's force to the Newtonian one at Mach 5, not the wave drag at the Mach flown. A 10° cone at Mach 2 takes 0.68 of forebody drag where the exact solution is 0.105. The launcher's axial coefficient (friction off) is 0.63 at Mach 1.1, 0.51 at Mach 2, 0.41 at Mach 3 against about 0.5, 0.3, 0.25 for slender launchers (guessed from typical published curves, not yet sourced), so its drag losses through Mach 1-3 run high. | B | **finding**, the aero is VERIFY's: next, the fix (from Mach 1, Cd₀ fades to the base's share and the wave drag is taken at the Mach flown, blended toward Newtonian by Mach 5), with the regimes' continuity, the sphere's published curve and the launcher's ascent re-measured; it moves every ascent's numbers (FLIGHT's tests) |
| T1 | **The coasts' tolerance drifts along-track over long arcs.** `coast_tolerance` (10 cm, 10 µm/s per step) gives its documented ~10-30 m a day in LEO, but the energy error is secular, so the along-track error grows quadratically: 187 km after 1,000 LEO orbits (67.5 days). ×0.01 gives 1.4 km for 76 % more steps; ×0.001, 101 m for 136 % more. | B | **open for the owner** (a performance-accuracy trade-off; changes every coast's golden hash) |

## 3. Open for the owner

Questions met while the owner is away; each answer taken is in the brief's "Open for the owner".

## 4. Not yet verified (next)

In order: the recontact's energy once F2 lets pieces collide (the test is written: un-ignore it); A1's fix (above) with a sphere against published data (Bailey and Hiatt 1972) and the launcher's C_D through transonic; the heating tests' tolerances catalogued; the launcher's ascent past max-q now that F1 is fixed (staging in flight, the upper stage's burn, coasting an orbit chunked and in one pass).

## 5. Curves for the owner

Written by the tests with `VERIFY_CSV=<dir>` (none in CI): `verify_two_body.csv` (position error and energy error against orbits, at the coast tolerance and ×0.01), `verify_j2_secular.csv` (node and periapsis by orbit beside the secular theory's lines), `verify_geo_inclination.csv` (a year's inclination, sim beside the averaged theory), `verify_drop_2m.csv` (height in Earth's body-fixed frame and energy over a drop onto the engines; VERIFY-2's corrected one in `verify2/`), `verify_max_q.csv` (the launcher's angle of attack and the aero stiffness against the hold's through max-q). This night's are in VERIFY's scratchpad, named in the brief's State.
