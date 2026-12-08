# Part laws: how the catalogue's masses are derived

Status: *skeleton moving to playable* (2026-12-07, PARTS, [brief-parts.md](../plans/brief-parts.md)). Decisions: D137 (the parts model first, for a regime), D138 (every mass from its type's law). Code: `sim::craft_model::laws` (the laws), `shape` (the builders that call them), `catalogue` (the data's loader and the breakdown report). Data: `data/craft_model/`.

Every law is a pure function with a table test. Each entry below gives the equation, its inputs, where it holds, its source and its label (P published, D derived, E estimated). A real vehicle's number is never a law or a default (D125, D137).

## 1. Conventions

- **Materials** come only from `data/materials.ron` (answer 11). Walls are sized at the ultimate strength at **295 K** (`laws::SIZING_K`), where tanks are proof-tested; conservative for cryogenic tanks, whose alloys are stronger cold.
- **No allowance fractions** (answer 10, D138): a part's mass is the sum of its sized pieces and its components. What is not modelled is missing, not hidden in a factor (section 6 lists it).
- **Field levels** move ranges (answer 79). The catalogue reads levels 0 to 3 as about 1960, 1980, 2000 and today's best (E, a working scale until the career sets it): sizes and gauges on F6 (process science), pressures on F5 (materials), cells on F4 (electrochemistry).
- **The safety factor** is one design value used on ultimate strength under pressure and on the limit load (default 1.4, NASA-STD-5001's ultimate factor for metallic structure: a standard, not a vehicle's number).
- **The design load** of a barrel or shell is the designer's load case: the compressive limit load it carries, axial plus bending's equivalent (2M/R). The catalogue's premade designs state theirs by hand in their headers.

## 2. Part laws (the shape builders, `craft_model::shape`)

### 2.1 Propellant tank (`Builder::PropellantTank`; types `tank.single`, `tank.common_bulkhead`)

The tank is a barrel between two ellipsoidal heads of height k·r, with a skirt out to each head's tip, so its outer shape is a cylinder of length L = B + 2k·r. A `bulkhead_station` s adds a common bulkhead: a head like the others with its equator at s·B, bulging into the lower compartment.

| Piece | Thickness | Mass |
|---|---|---|
| barrel | max(SF·p·r/σu, buckling at the stabilising pressure, gauge) | 2π·r·B·t·ρ |
| each head and the bulkhead | max(SF·p·r/(2k·σu), (1/(2k²) − 1)·SF·p·r/σu, gauge) | A_head·t·ρ |
| each skirt | max(unpressurised buckling, gauge) | 2π·r·k·r·t·ρ |

- **Hoop:** σ = p·r/t (thin wall). **Head:** the crown's membrane stress p·r/(2k·t) (an ellipse a²/(2b·t) with a = r, b = k·r) and, for k below 1/√2, the equator's compressive hoop stress (1/(2k²) − 1)·p·r/t. k = 1 is a hemisphere (SF·p·r/(2σ)). Source: Roark's Formulas for Stress and Strain, thin shells of revolution; Huzel and Huang, *Modern Engineering for Design of Liquid-Propellant Rocket Engines*, ch. 8 (tank heads). D.
- **Buckling:** the barrel must carry SF·N − p·r/2 per metre of circumference (N = load/(2π·r); the pressure on the head carries p·π·r² of it), against the unpressurised line load γ·0.605·E·t²/r with the knockdown γ = 0.33 (`catalog::KNOCKDOWN`, NASA SP-8007 for r/t near 500) raised by SP-8007's pressure gain Δγ (`systems::structure::pressurised_buckling`, the runtime structure check's own law, so a sized wall passes the check that flies it). Solved for t by bisection. D (E for γ and Δγ's fit, as the runtime check).
- **Head area:** half a spheroid, π·a²·(1 + (1 − e²)/e·atanh e), e² = 1 − k² (`laws::dome_area`). **Volumes:** single, π·r²·B + 2·(2/3)·π·r²·k·r; with a bulkhead, lower π·r²·s·B, upper π·r²·(1 − s)·B + 2 heads.
- **Inputs (geometry):** diameter, barrel length, dome ratio (0.5 to 1, default √2/2), material (a design value: the walls derive from it), design pressure, safety factor, minimum gauge (its floor moves with F6), design load, stabilising pressure (at most the design pressure), the fluids (fixed by the design, answer 38).
- **Holds for:** thin walls (r/t > 10), metallic isotropic walls, monocoque or stringer barrels (2.6; no isogrid), pressure from one side at a time on the bulkhead.
- **Tests:** `shape::tests::propellant_tank_by_hand` (every piece by hand; bulkhead volumes; buckling governs under load and pressure relieves it; refusals), `laws::tests::{pressure_walls, buckling_walls, walls_say_what_governs}`.

### 2.2 Structural shell (`Builder::Shell`; types `shell.interstage`, `shell.thrust_structure`, `adapter.payload`)

A cylinder or a cone frustum of length l, unstiffened, its wall the thinnest that carries SF times its design load:
- cylinder: t = √(SF·P/(2π·γ·0.605·E)) (the same law as 2.1 with no pressure);
- cone of half-angle α: SP-8019's equivalent cylinder, P_cr = 2π·γ·0.605·E·t²·cos²α, so the cylinder's t over cos α;
- never below the minimum gauge. Mass: the lateral area π·(r₀ + r₁)·slant × t × ρ.

Source: NASA SP-8007 (cylinders), SP-8019 (cones). D, γ E. A thrust structure is a shell for now (brief-parts) whose design load is its engines' thrust, with an engine mount per engine on its bottom face (`engine_count`, `centre_engines`, `engine_circle`: geometry). A payload adapter's `fairing_diameter` gives two half-ring anchors for the fairing's halves. Holds for: monocoque or stringer walls with ring frames (2.6); no isogrid; no local loads at the engine mounts. Tests: `shape::tests::shells_fairings_and_simulators`, `laws::tests::buckling_walls`.

### 2.3 Fairing half (`Builder::FairingHalf`; type `fairing.ogive_half`; `laws::sandwich_under_pressure`)

A cylinder under a tangent ogive (radius ρ = (R² + L²)/(2R); y(z) = √(ρ² − z²) − (ρ − R)), its area summed over 64 frustum bands, halved; a sandwich wall of two face sheets and a core, areal mass 2·t_f·ρ_f + t_c·ρ_c.

**Sized at max-q** when the design gives a crush pressure p (`design_pressure`, the designer's load case; 0 leaves the faces and core as given): each face carries half the hoop compression, so t_f = SF·p·r/(2σu); the wall must not buckle, p_cr = 3·D/r³ for a long cylinder (Timoshenko and Gere, *Theory of Elastic Stability*, 7.2) with the sandwich's bending stiffness D = E_f·t_f·h²/(2(1 − ν²)), h the faces' centroid spacing (core plus one face), ν = 0.3, knocked down by 0.56 (SP-8007's lateral-pressure factor, E). The given faces and core are minimums. The generic fairing at 25 kPa and 1.4: the hoop needs microns, so the 0.6 mm faces stand; the core comes out 22.6 mm. D (E knockdown). Not yet: acoustic loads, the nose's own buckling (the ogive is taken as the cylinder), local loads at the separation joint. Its primitives are the whole fairing's until a half-shell primitive exists, so the two halves draw one fairing.

**Skin and stringers** (`construction: "stringer"`, PARTS-4): an aluminium skin at least the hoop wall against the crush pressure and the designer's `skin_thickness`; stringers by Farrar's optimum panel (2.6) against the `design_load` (axial plus bending's equivalent at max-q, the designer's load case) between ring frames at most `ring_spacing` apart, the smeared wall the greater; half ring frames by Shanley's criterion (2.6) at each bay's end, all at the cylinder's radius (an upper bound over the nose). Falcon 1's half (7075, 1.2 mm, 50 kN): the gauge governs, 23.6 kg of skin and stringers and 4.3 kg of eight half frames (measured). **Acoustic blanket**: `blanket_thickness` of `blanket_material` (`melamine-foam`, 9 kg/m³, BASF's data, P, `verify`) over the half's area: Falcon 1's 5 cm (P) is 3.2 kg a half. Not yet: the separation rails along the seam, the access door's frame, the blanket's facing and fasteners.

**The base: a clamshell hinge or a half ring** (`base`, a design's choice; owner, 2026-12-07: "like the real one, hinging at its base and releasing along its seam"; other release options stay designs). A hinged half's base is an articulated surface (`Articulated(Hinge)`) whose axis is its shape's `hinge` anchor: the base ring's tangent at the point farthest from the seam (the half lies at −Y, so (0, −r, 0) along +X), a positive turn swinging the half's top outward; it lets the half go at the end of `hinge_range` (default 30°, E) and resists with `hinge_stiffness` (default 0: the seam's pushers swing it). The adapter's matching surfaces (`fairing_base: "hinge"`) state no axis. The seam keeps its release and pushers. What the flight side reads: section 8. Tests: `laws::tests::fairing_sandwich`, `shape::tests::shells_fairings_and_simulators`, `catalogue::tests::the_mass_breakdown_by_hand`, `catalogue::tests::hinges_and_gimbals_give_the_flight_side_their_data`.

### 2.4 Mass simulator (`Builder::MassSimulator`; type `payload.mass_simulator`)

A cylinder whose mass is its design value (answer 77): the one part whose mass is chosen, not derived.

### 2.5 The liquid engine

Section 4: the engine is a part type whose thrust chamber is its shape. CORE's fixture keeps its own interim engine (`Builder::Engine`, walls given); the catalogue no longer uses it.

### 2.6 Stiffening: stringers, ring frames, weld lands (`laws::{stiffened_thickness, ring_area, land_mass}`)

Each comes from the type's optional parameters; when a type gives none, there is none (no hidden default in code). The catalogue's tank and shell types give defaults: monocoque, 40 mm frames, weld lands at 0.65.

- **Stringers** (`construction: "stringer"`, `stiffener_efficiency` F, `ring_spacing`): an optimum stringer-stiffened panel between frames L apart carries a line load N at σ = F·√(N·E/L) (Farrar, J. Royal Aeron. Soc. 1949; Bruhn, *Analysis and Design of Flight Vehicle Structures*, C7), so its smeared thickness (skin and stringers) is t̄ = √(N·L/E)/F, F = 0.81 for Z stringers (E). It replaces the monocoque buckling thickness; the skin stays at least the hoop wall and the gauge. A length is split into the fewest bays no longer than the spacing. N is SF·load/(2π·r) (over cos α on a cone's meridian), less p·r/2 on a pressurised barrel.
- **Ring frames** (`ring_depth` h): one at each end of a shell, at each head's junction and each skirt's end of a tank, and between stiffened bays. Each keeps the shell from general instability by Shanley's criterion EI ≥ M·D²/(16,000·L) (Shanley, J. Aeron. Sci. 16, 1949; Bruhn C8), with the bending M taken as the whole equivalent load, load·r/2 (an upper bound: the design load is axial plus 2M/r), and I = A·h²/6 for a Z or hat section with flanges of h/3 (E); never below that section in sheet of the minimum gauge (h + 2h/3 of it). On the small launcher every frame is at that floor (80 mm² at 40 mm and 1.2 mm).
- **Weld lands** (`weld_efficiency` η, `land_width`, `panel_length`, `panel_width`, `dome_gores`): a weld is weaker than its parent metal, so the metal beside it is thickened to what the wall needs over η (0.65 for TIG-welded 2219, 0.8 and up friction-stir; its upper bound moves with F6, E), over the land's width. Welds: round the barrel between segments `panel_length` long and at each head, `panel_width` sheets round the barrel (its long welds), `dome_gores` meridians per head (a quarter of the ellipse r by k·r, Ramanujan). Where the gauge already covers the need, no land: the 1.2 mm first-stage barrel needs 0.90/0.65 = 1.39 mm at its welds, 1.7 kg over 62 m; the second stage's needs none.
- Tests: `laws::tests::stiffening`, `catalogue::tests::the_mass_breakdown_by_hand` (the first-stage tank's frames and lands, the stringer interstage by hand).

### 2.7 Landing leg (`Builder::Leg`; type `leg.landing`; `laws::landing_leg`)

A strut on a hinge, a crush core inside it and a foot pad. The designer's load case: the landed mass m the legs share, their count n, the vertical touchdown speed v. Each leg takes its share of the kinetic energy, E = ½·(m/n)·v², in its crush core over the stroke s along the strut, so the core's plateau force is F = E/s (an ideal absorber: constant force). The core's area is F/σc (σc the honeycomb's crush strength, default 1 MPa for 5052 near 50 kg/m³, E, to verify against a datasheet), its length s/0.7 (`CRUSH_USABLE`: a core densifies near 70-75 % strain, E), its mass at the core material's density. The strut is a tube of the designer's diameter whose wall carries SF·F against Euler buckling between pins (π²E·πr³t/L²) and its compressive strength, never below gauge; the foot a disc clamped at its rim under SF·F spread over it (Roark 11.2 10b); the hinge a pin and lugs at SF·F (`laws::hinge_fitting`: the gimbal block's proportions with one pin). Derived for the contact model: `stroke`, `crush` (N, along the strut), `stiffness` (the strut's EA/L), `foot_radius`, `energy`. The foot primitive has `foot: true`.

The hinge is articulated (`Articulated(Hinge)`, range `deploy_angle`): built hanging along its host (the strut down −Z from the hinge), a positive turn swings the foot outward. A host offers hinges with `leg_count` on `shell.thrust_structure` (round its bottom ring, or a `leg_circle` at a `leg_station`). A deploy spring or actuator goes in the leg's `actuator` slot. Holds for: vertical landings; not yet the work of gravity over the stroke (it adds m·g·s per leg, a third more for the fixture on Earth), side loads at touchdown, secondary struts, the leg's own stowed latch. D (E for σc and the usable crush). Tests: `laws::tests::legs_and_hinges`, `catalogue::tests::the_cut_over_fixtures`.

### 2.8 Crew cabin (`Builder::Cabin`; type `cabin.pressurised`)

A pressure shell: a cylinder or a cone frustum between two ellipsoidal heads of height k·r, inside skirts out to each head's tip (the outer shape a skirt, a frustum and a skirt; z = 0 at the lower skirt's end). The barrel holds the cabin's design pressure p by a cone's hoop stress at its widest end, t = SF·p·r/(σu·cos α); each head by 2.1's head law at its own radius; each skirt carries the design load by cylinder buckling (2.1); never below gauge. Its air is the volume of the frustum and both heads, the `cabin` element (`gas_volume`). The safety factor defaults to 2.0 for a crewed vessel (E). Slots: life support, bottles, regulators, batteries, power, harness, computer, sensors, radios, parachutes, arrays (body cells on its wall), thrusters. Not yet: seats, windows, the hatch and its frame (a cut-out's reinforcement), the heat shield (its own part, D146), insulation. A sea-level cabin of 2 m is gauge-bound everywhere. D. Test: `catalogue::tests::the_cut_over_fixtures`.

### 2.9 Flat plate (`Builder::Plate`; type `plate.flat`)

A rectangular plate `length` × `width` × `thickness` of a material: mass l·w·t·ρ, its `area` derived; a box primitive, `bottom` and `top` faces. A test part (radiation pressure on a known area, `craft/plate.ron`), or a deck with an `equipment` slot. The thickness is the designer's (no load case yet). D. Test: `catalogue::tests::the_cut_over_fixtures`.

## 3. Component laws (`laws::Law`, named by a component type's `mass: Law(..)`)

### 3.1 Pressure vessel (`Law::Vessel`; type `bottle.pressurant`)

A sphere of inner volume V, r = (3V/(4π))^(1/3). Metal: t = max(SF·p·r/(2σu), gauge), m = 4π·r²·t·ρ, which is (3/2)·SF·p·V·ρ/σu for a thin wall. Overwrapped: the overwrap carries all the pressure at the same t (its own σu and ρ) and a metal liner of the given thickness adds 4π·r²·t_l·ρ_l. The overwrap's strength is `materials.ron`'s quasi-isotropic laminate's, conservative against a filament-wound overwrap (fibre-direction strength is several times higher): an 120 L, 300 bar bottle gives 24.5 kg. D.

**Wound** (`construction: "wound"`, PARTS-4): a filament-wound overwrap by netting analysis. Fibres laid evenly in every direction of the sphere's surface carry its equal biaxial membrane stress at half their strength along the fibre, p·r/2 = σ₁·t/2, so t = max(SF·p·r/σ₁, gauge) (twice a metal wall of strength σ₁; `laws::netting_thickness`), over the liner. The wound lamina is `cfrp-wound` in `materials.ron` (T700-class fibre at 60 % by volume, 2.55 GPa along the fibre, Toray's data sheet, P, `verify`). Falcon 1's 0.2 m³, 31 MPa bottle with its 0.8 mm Inconel liner: 27.8 kg (was 47.6 kg as a laminate; measured). The liner carries nothing in the law (conservative); the polar bosses are not counted. D on P fibre data. Test: `laws::tests::wound_vessels`. Test: `laws::tests::vessels_and_tubes`. To check against published bottle masses (the check of overview 2.2) when the data set exists.

### 3.2 Tube (`Law::Tube`; type `line.tube`)

t = max(SF·p·(d/2)/σu, gauge), m = π·(d + t)·t·L·ρ. A pump-fed line at a few bar is gauge-bound. The length is straight until routing (session 3) gives the routed one. D. Test: `laws::tests::vessels_and_tubes`.

### 3.3 Battery (`Law::Battery`; type `battery.cells`)

Cells: n = series × parallel, each C·V (Wh); their mass n·C·V/e (e: the cell's specific energy, Wh/kg), their volume n·C·V/ρ_e (energy density). Cylindrical cells in a square grid fill π/4 of their box; the case is a cube of that volume with a wall t_c, mass 6·a²·t_c·ρ. The cell's numbers are its datasheet's: a premade design picks a real cell (the Saft VES16: 4.5 Ah, 0.115 kg, 140 Wh/kg, 314 Wh/L, P, from the owner's research intake). D (geometry) on P cell data. Test: `laws::tests::springs_and_batteries`.

### 3.4 Spring pusher (`Law::Spring`; type `pusher.spring`)

A helical spring's wire is in torsion: a solid round wire stores τ²·V/(4G) at a surface shear stress τ, so V = 4·G·U/τ², m = V·ρ, with G = E/(2(1 + ν)), ν = 0.3, and τ = 0.45·σu (Shigley's *Mechanical Engineering Design*, ch. 10, static compression springs; E). The Wahl curvature factor and the coils' end turns are ignored. A 250 J spring of 301 stainless: 1.77 kg. D with E allowable. Test: `laws::tests::springs_and_batteries`.

### 3.5 A stated mass, until the data set (`Mass::Param`)

`valve.propellant`, `regulator.gas`, `computer.flight`, `controller.engine`, `sensor.pressure`, `release.pyro_bolt`, `release.clamp_band`: physics is thin, so D138 wants a correlation over a data set of many real units (section 5). Until each set is collected, the design states the mass with an E label and its reason. When a set lands, the type's `mass: Param("mass")` becomes `mass: Fit(set: …, x: …)` and the designs drop their mass: no code change.

### 3.6 Harness (`Law::Harness`; type `harness.wire`)

`pairs` circuits in parallel, each a conductor out and one back, of cross-section A (default 20 AWG, 0.519 mm², ASTM B258) in an insulating wall t (default 0.25 mm), L long: m = 2·pairs·L·(A·ρ_c + π((r + t)² − r²)·ρ_i), r = √(A/π); its loop resistance R = 2·ρ_e·L/(pairs·A), derived as `resistance` (ρ_e the conductor's resistivity, default IEC 60028's annealed copper 1.7241e-8 Ω·m, P). Materials: `copper-c11000` and `etfe` in `materials.ron` (new; the `Polymer` kind added for insulation). The power network's `wire` reads its `length` (and may read the derived resistance in place of its own per-metre constant). The length is the designer's until routing (session 3). The generic launcher's 3 m first-stage bundle of two 20 AWG pairs: 0.072 kg, 0.100 Ω (measured, `parts_report`). D on P material data. Test: `laws::tests::harnesses_actuators_and_gimbals`, `catalogue::tests::every_load_is_on_a_battery`.

### 3.7 Avionics, radios and power distribution by their data sets (`Mass::Fit`)

`sensor.gnss` (class `packaging`: board or unit), `radio.s_band` (class `role`: transmitter, transceiver; transponder needs a third unit), `power.distribution` (x: its rated output power): section 5's sets. Each is a load on the power network at its design's rated `power` (the distribution unit at its own `power` parameter, its housekeeping draw).

### 3.8 Parachute (`Law::Parachute`; type `parachute.canopy`; `laws::parachute`)

A packed parachute is a component until deployed, then a deformable part (D146); a cluster of identical canopies is one component (`count`). The design opening load of one canopy is F = Cx·q·Cd·S₀·f_r: Knacke's opening-load factor Cx (default 1.4, E), the highest dynamic pressure it opens at, its drag coefficient on S₀ = π·D₀²/4 and, reefed, the first stage's fraction f_r (the disreef load is taken as lower: true when the reefing is designed right). Pieces of one canopy:
- **cloth**: S₀ × the cloth's areal mass (the designer picks a cloth by its specification: MIL-C-7020 Type I ripstop nylon, 1.1 oz/yd², is 0.037 kg/m², P);
- **suspension lines**: n lines (one per gore), each L_s = `line_ratio`·D₀ long plus its radial over the canopy to the vent (D₀/2), each carrying SF·F/(n·cos θ) at the confluence angle tan θ = (0.7·D₀/2)/L_s (`INFLATED_RATIO`: a canopy inflates to about 0.67-0.70 of D₀, E), its area that over the cord's strength;
- **riser**: SF·F over the cord's strength, `riser_length` long;
- **bag**: a cube round the canopy and lines at the packed density (default 600 kg/m³, E), its six faces of bag cloth (default 0.25 kg/m², E).

The cord is a material: `nylon-66-cord` (420 MPa on its solid area, D from MIL-C-5040H Type III's 550 lb at about 225 ft/lb) or `kevlar-29-cord` (1.46 GPa: the fibre's 2.92 GPa at a braid's efficiency of about one half, E); both new in `materials.ron`, flagged `verify`. The safety factor defaults to 1.6 (E, textile members). Derived for the descent model (`chute::Canopy`): `cd_area` (the cluster's Cd·S₀), `max_load` (the load that breaks it, SF times the design load, the cluster's), `design_load`, `side`. Its other parameters map to `chute::Canopy` directly: `diameter`, `fill_constant` (Knacke's n), `reef_fraction` and `reef_time` (one reefed stage), `deploy_max_q`; `role` (drogue, main, pilot) and the operational `deploy_height` say where it sits in the sequence. The deploy command (mortar or pilot, reefing cutters) is a data `actuator`. Not counted: the mortar or pilot chute, the reefing line and cutters, the canopy's reinforcing bands beyond the radials, swivels and links. The fixture's three 15 m mains, reefed to 12 % at 1.5 kPa: 33.3 kg (measured, `parts_report capsule`). D on P cloth and cord data, E for Cx, the inflation and the packing. Test: `catalogue::tests::the_cut_over_fixtures`.

### 3.9 Body-mounted solar cells (`Law::BodyCells`; type `array.body_cells`)

Cells bonded to a part's wall: their area times the cells' areal mass (cell, coverglass and interconnects from the cell's datasheet; default 0.84 kg/m², the triple-junction finish in `materials.ron`, P); the substrate is the host's wall. The power network's `solar_array` reads `area` and `efficiency` (by level F4: silicon about 0.14 in 1960, triple junction about 0.30 now, E) and its facing from the fill's `at`. D on P cell data. Test: as 3.8.

### 3.10 Life support: CO₂ sorbent (`Law::SorbentBed`; type `life_support.sorbent`)

Open-loop CO₂ removal for a crew over a mission: m = crew × days × r / (c × u), with r the CO₂ a crew member breathes out (1.04 kg/day, NASA's Baseline Values and Assumptions Document, NASA/TP-2015-218570, P), c the sorbent's capacity (lithium hydroxide, 2 LiOH + CO₂ → Li₂CO₃ + H₂O: 44.01/47.90 = 0.919 kg/kg, D) and u its utilisation before change-out (0.75, E); in a cubic canister of the bed's volume at its bulk density (450 kg/m³, E) with a sheet wall. The cabin fan is its `load` (`power`, the designer's). The oxygen and nitrogen are `bottle.pressurant` components (now also `O2`) through regulators into the cabin's `supply`. Not yet on the fluid network: the scrubbing itself (a `scrubber` model, NETWORKS), humidity, trace contaminants. Three crew for five days: 22.6 kg of LiOH, 24.4 kg with its canister (measured). D on P rates. Test: as 3.8.

## 4. The liquid engine (`Builder::LiquidEngine`; types `engine.liquid_gas_generator`, `engine.liquid_pressure_fed`; `craft_model::chamber`)

The engine is its thrust chamber (the part's shape) plus components: a turbopump and a gas generator on the gas-generator cycle, the main and gas-generator valves, a controller, a turbine exhaust duct. **Its performance is not a part law:** thrust, Isp and c* come through NETWORKS' engine boundary (`sim::net::engine`, D139), which reads the design point below. No design states a thrust.

**What the boundary reads.** Parameters: `chamber_pressure`, `mixture_ratio`, `throat_radius`, `area_ratio`, `contraction_ratio`, `characteristic_length`, `cycle` (`gas_generator` or `pressure_fed`, one per type), `oxidizer`, `fuel`, and the design's rated `cstar_efficiency` (answer 8a, E). Derived (`Shaped.derived`, also read by `BuiltPart::value`): `throat_area`, `chamber_radius`, `chamber_length`, `convergent_length`, `exit_radius`, `exit_area`, `nozzle_length`, `length`, `chamber_volume`, `wall`. The whole contour r(x): `chamber::Contour::of`. The design mass flow for sizing an injector is Pc·A_t/(η_c*·c*_CEA(Pc, O/F)), from the table, not from a rating.

### 4.1 Contour (`chamber::Contour`)

- r_c = r_t·√CR, r_e = r_t·√ε. The chamber volume to the throat is V_c = L*·π·r_t². The convergent cone of half-angle θc (default 30°) is L_conv = (r_c − r_t)/tan θc long and holds π/3·L_conv·(r_c² + r_c·r_t + r_t²); the cylinder takes the rest, L_cyl = (V_c − V_conv)/(π·r_c²), refused below zero (L* too short for the cone).
- The throat: a downstream arc of radius 0.382·r_t from 0 to θn. The upstream blend arc is not drawn (the cone meets the throat).
- The bell: L_n = f·(r_e − r_t + 0.382·r_t·(sec 15° − 1))/tan 15° (f the fraction of the 15° cone, default 0.8), and a quadratic Bézier from the arc's end to the exit, tangent to θn there and θe at the exit (Rao's thrust-optimised parabola). θn and θe are the designer's, read off Rao's chart (E). Equal angles give a straight cone.
- Source: Huzel and Huang, *Modern Engineering for Design of Liquid-Propellant Rocket Engines*, ch. 4; Rao, Jet Propulsion 28 (1958). D. Areas are summed over frustum bands of the contour (8 points on the arc, 48 on the bell).
- Test: `chamber::tests::contour_by_hand`.

### 4.2 Walls (`chamber::Layers`)

A wall has a hot layer (a regenerative liner or an ablator, the designer's thickness: its thermal sizing belongs to the jacket's model, NETWORKS and thermal), the lands between coolant channels (land fraction × channel height of the liner's material) and a structural shell. The shell is the hoop wall SF·p·r/σu(T) at the outer radius r (inside radius plus hot layer plus channels), the material's ultimate strength **at its design temperature** (`materials.ron`'s table), never below the minimum gauge. What it holds:

| Cooling | Hot layer | Pressure on the structure |
|---|---|---|
| regenerative | copper or Inconel liner, channels, lands | the coolant, k·Pc along the cooled length (k default 1.5, E) |
| ablative | silica-phenolic (`materials.ron`, all `verify`) | the gas: Pc to the throat, Pc/ε past it |
| radiative | none | the gas, as ablative, at the wall's glowing temperature |

Pc/ε bounds the isentropic wall pressure from above past ε ≈ 1.1 for any γ > 1 (at γ = 1.2 and ε = 2 the real p/Pc is 0.09 against 0.5), so the wall is on the safe side without a γ. Past `cooled_area_ratio` the **radiative extension** is its area times its thickness times its density (its gas pressure is a few kPa: no sizing check). Holds for thin walls; not modelled: hat bands, tube-wall bundles, flanges, the coolant manifolds. D (E for k and the design temperatures). Test: `chamber::tests::walls_by_hand`, `shape::tests::liquid_engine_by_hand`.

### 4.3 Injector (`chamber::injector`)

A flat plate clamped at the chamber radius a under the manifold pressure Pc·(1 + Δ) with the chamber empty (a start or a shutdown): σ = 3·p·a²/(4·t²) at the edge, so t = a·√(3·SF·p/(4·σu)) (Roark, *Formulas for Stress and Strain*, table 11.2, case 10b), plus a hemispherical manifold dome of radius a at the same pressure. Δ is the injector's drop over Pc (default 0.2: Sutton and Biblarz's 0.15-0.25 against chugging, E). No posts, rings or element bores: the plate is conservative, the manifold rings are missing. D. Test: `chamber::tests::walls_by_hand`.

### 4.4 Gas generator (`Law::GasGenerator`; type `gas_generator.liquid`)

The chamber of 4.1 with no nozzle, an uncooled wall holding its chamber pressure at its design temperature (fuel-rich LOX/RP-1 runs about 900-1,000 K, E), and its injector (4.3). Physics rather than the fit the plan named: no data set of gas-generator masses could be sourced, and D138 puts physics first. A 1 kg/s generator at 5 MPa is 0.28 kg (gauge-bound walls); its flanges, igniter and the turbine's inlet manifold are missing. Test: `laws::tests::pumps_and_gas_generators`.

### 4.5 Turbopump (`Law::PumpPower` and `Mass::Fit` over `turbopumps`; type `turbopump.liquid`)

The design point is geometry: each pump's flow and pressure rise, the inlet temperatures, the pumps' efficiency, the shaft speed, the drive. The shaft power is P = Σ ṁ·Δp/(ρ·η), ρ from `data/fluids.ron` at the inlet temperature. The mass is the fit over `correlations/turbopumps.ron`: NASA SP-8107 (1974) Table I, the 16 turbopump assemblies of flown engines, 1955-1973 (weight and specific horsepower, so power = their product). Least squares on the logarithms (measured 2026-12-07): **m = 0.1218·P^0.4896** (kg, W), scatter 0.56 (about ±75 %), data from 262 kW to 57 MW; outside that range the build says "extrapolated". By class (not used: the direct-drive units are all large): geared, 10 units, m ∝ P^1.01, scatter 0.30; direct, 6 units, m ∝ P^0.33, scatter 0.57. The data are 1960s machines; the field level should move the fit (specific power rose fivefold from Redstone to the F-1) once the career sets the scale. E. Test: `catalogue::tests::engines_by_their_laws`, `laws::tests::pumps_and_gas_generators`.

The pumps and turbine are network elements (`pump`, `turbine`; the gas generator's chamber `gas_generator`), names NETWORKS has reserved until its gas-generator cycle runs them.

### 4.6 The gimbal as a mount

An engine type's `mount` choice is `fixed` (a ring) or `gimbal` (the default, its range 0 until stated, as a bay's `engine_mounts`): an articulated surface (`Articulated(Gimbal)`) whose axis anchor `gimbal` is the mount's centre, its normal the thrust's neutral direction on the craft; it tilts any way up to `gimbal_range` (deg), against `gimbal_stiffness` (0: the actuators hold it). A thrust structure takes it with `engine_mounts: "gimbal"`. What the flight side reads: section 8.

### 4.7 Thrust vector actuators (`Law::HydraulicActuator`, `Law::ElectromechanicalActuator`; types `actuator.hydraulic`, `actuator.electromechanical`)

**Hydraulic:** the piston's area F/p (the rated force over the supply pressure), bore r = √(F/(π·p)); a barrel the stroke plus two bore diameters long (the piston and the gland, E) at the hoop wall SF·p·r/σu (never below gauge); two end caps and the piston as clamped plates, t = r·√(3·SF·p/(4σu)) (Roark table 11.2, case 10b); the rod, as long as the barrel, against Euler buckling between pins at full stroke, d = (64·SF·F·l²/(π³·E))^¼, never below its compressive area. Its rated no-load `speed` (default 0.1 m/s, the low end, E: launchers' TVC servoactuators run about 0.1-0.3 m/s) is a parameter of the type: the flight side turns it into the gimbal's rate, and the servovalve's flow at that speed is derived (`flow` = π·bore²·speed, m³/s) for the hydraulic supply's draw. Not counted: the servovalve and manifold, the position sensor. The supply (a tap off a pump's discharge, as an engine whose fuel is its hydraulic fluid, or its own power pack) is not on the fluid network yet. The 90 kN engine's two 5 kN, 50 mm actuators on 7 MPa of fuel: 0.060 kg each (measured): **a floor**. Flown TVC actuators with their servovalves, feedback and end fittings weigh far more (several kg at this size, E), so physics is thin here in D138's sense: a data set of flown actuators against rated force should replace this law (Left, in the brief).

**Electromechanical:** its mass by the fit over flown launch-vehicle actuators against their stall load (`electromechanical_actuators`, 7 units from Moog's datasheet, section 5; PARTS-4): **m = 0.00728·F^0.711** (kg, N), scatter 0.34, data from 3.3 to 181 kN, the whole flown unit (motor, gearing, ball screw, brake, feedback, end fittings). The design's `force` is read as the stall load. The old law (a ball screw against Euler buckling, its nut, a housing at gauge, a motor of power F·v at 1 kW/kg, `MOTOR_SPECIFIC_POWER`, E) stays as the fit's `law`: it derives the motor's power and no mass; as a mass it was a floor (0.12 kg at 2 kN against the fit's 1.6 kg). Its draw is a load on the engine's power input at its `power` (E).

D (E proportions and motor). Test: `laws::tests::harnesses_actuators_and_gimbals`.

### 4.8 Gimbal block (`Law::GimbalBlock`; type `gimbal.block`)

A cross on two pins between a clevis on the engine and one on the structure, carrying SF times the rated load (the thrust and margin, the designer's): each pin in double shear, d = √(2·SF·F/(π·τ)), τ = 0.577·σu (von Mises, E); four lug ears each bearing half the load over d·t at 1.5·σu (Bruhn D1's ultimate bearing near e/D 1.5, E), each 2.5·d square less its hole; the cross a cube of 2·d less its bores; each pin through two ears and the cross. A static-strength minimum: 0.16 kg for 100 kN at 1.5 in Ti-6Al-4V (measured, `parts_report`). Real blocks are sized for stiffness, fatigue and their bearings too, so this is a floor; missing, not hidden. D (E proportions). Test: as above.

### 4.9 Igniter (`Law::Vessel`; type `igniter.pyrophoric`)

A pyrophoric (TEA-TEB) cartridge: a metal pressure vessel (3.1) of its stated volume (its slugs, one a start) at its pressure, safety factor 2 by default (E). Its valve and lines are not counted, and the fluid is not on the fluid network yet.

### 4.10 Not yet

The regenerative manifolds and the coolant as a network element (`jacket`, reserved; its drop and heat at the design point are lumped into the chamber's fuel inlet, 4.11), pump-inlet ducting, the turbine's manifold, the hydraulic supply line. Each is a law or a component to add, not a factor.

### 4.11 Regenerative channels (`chamber::channels`; the engine types' `coolant_velocity`, `channel_aspect`)

The jacket's milled channels are sized at the throat from the design's choices: the coolant's velocity there v (E: a kerosene jacket runs about 10-40 m/s) and the channels' depth over width a (1 is square; the range rises with F6, about 2 in 1960 to 8 now, E). The fuel's design flow is ṁ_f = Pc·A_t/c*/(1 + O/F), c* the combustion table's ideal value at the design's Pc and O/F (the rated c* efficiency is a rating, not geometry, so the real flow is about 5 % higher and the channels that much faster), its density the fuel table's at 290 K. The flow area A = ṁ_f/(ρ·v) spreads round the circumference behind the liner, C = (1 − land)·2π·(r_t + liner): every channel is A/C deep whatever its shape, and N = ⌊C·a/depth⌋ of them (at least 8), each C/N wide at the throat (widening with the radius elsewhere: N is fixed along the wall). Derived: `channel_height`, `channel_width`, `channel_count`; the jacket model (`net::jacket::stations_of`) reads the count, so deep narrow channels wet more wall (their fins) at the same flow and speed. The lands' mass (4.2) takes the derived depth. D on P table data, E for v and a. Test: `chamber::tests::channels_by_hand`, `shape::tests::liquid_engine_by_hand`.

**The design check** (NETWORKS-3's finding at c0e0443: square channels at 12 m/s let both catalogue engines' NARloy-Z throats reach 1,605 and 1,706 K, past its 1,330 K): at its design point every regenerative chamber's hottest liner wall (Bartz on the hot side, `net::jacket::heat`) must stay below 0.8 of its liner's destruction temperature (E: the margin; 1,064 K for NARloy-Z) on a jacket drop under 30 % of Pc (E: what the pump's rise affords). Square channels cannot do it at a sane drop (the 90 kN engine: 1,682 K at 15 m/s, 1,226 K at 35 m/s with the drop 81 % of Pc; measured); deep channels can. The designs now: the 90 kN engine 15 m/s, aspect 5 (336 channels 0.68 × 3.41 mm, 974 K, drop 18 %); the 35 kN engine 15 m/s, aspect 4 (341 channels 0.45 × 1.81 mm, 911 K, 22 %); Falcon 1's Merlin 18 m/s, aspect 5 (340 channels 1.26 × 6.27 mm, 996 K, 17 %) (measured). None reaches NARloy-Z's 811 K service temperature at a sane drop: what real kerosene engines add (fuel film cooling at the injector's rim, the carbon layer kerosene lays on the hot wall, Bartz's known over-prediction at the throat) is not modelled. Test: `catalogue::tests::regenerative_throats_hold_at_their_design_points` (a test, not yet a build warning: the design point is the fluid network's).


### 4.12 Manifolds and ducts (`Law::Torus`; type `manifold.torus`; the engine types' `manifolds` and `ducts` slots)

A regenerative jacket's inlet ring (at the cooled end) and outlet ring (at the injector) are tori: a tube of radius a bent round a ring of radius R holds p by its hoop stress, greatest at the inner equator, p·a/t·(2R − a)/(2(R − a)) (Roark, thin shells of revolution), so t = max(SF·p·a/σu·(2R − a)/(2(R − a)), gauge) and m = 4π²·R·a·t·ρ (`laws::torus`). The ducts from the pumps to the main valves are `line.tube`s in the engine's `ducts` slot, routed between them on the fluid network (pump out, duct, valve in). The designer sizes the rings and ducts by flow (E: about 10-15 m/s). Falcon 1's Merlin: rings of 0.95 and 0.48 m at 8.85 MPa, 3.1 and 1.6 kg; ducts of 85 and 68 mm, 1.5 and 1.2 kg (measured; gauge-bound at 0.5 and 0.7 mm). The manifolds carry no network element (the jacket is lumped into the chamber's fuel inlet). Not counted: flanges, bosses, the castings real manifolds are. D. Test: `laws::tests::toroidal_manifolds`.
## 5. Correlations (`laws::DataSet`, `laws::Fit`, `Mass::Fit`)

A data set is a RON file in `data/craft_model/correlations/<id>.ron`: what it holds, y and its unit, optionally x and its unit, and rows (a unit's name, its class if any, x, y, its source, and `verify` when a value was given from memory, as `materials.ron`). At load, the set is fitted by least squares on the logarithms: y = a·x^b, or y = a (the geometric mean) without x, overall and per class with at least three units (`laws::MIN_ROWS`: never one vehicle). The fit records its scatter (the RMS of the ln residuals) and its x range. A type names a fit with `mass: Fit(set, x, class, count)`; the build reports the set and the number of units. Test: `laws::tests::fits`.

**Committed:** `turbopumps` (section 4.5), `cold_gas_thrusters` and `imus` (below), and (PARTS-3) `gnss_receivers`, `radios` and `pdus`, all three from NASA's *State-of-the-Art of Small Spacecraft Technology* (2024): Tables 5-10, 9-3 and 3-9. The others are the next job, in this order. The seed values are what the owner's research intake (`chatGPT/task-one/intake/`) holds with sources:

| Set | x | Classes | Seed rows (P, intake) |
|---|---|---|---|
| propellant valves | inlet diameter | ball, butterfly, poppet | none (the intake's Moog 50-1451 is a regulator: 1.36 kg, MEOP 186 bar) |
| flight and engine computers | none | channels | none |
| IMUs | none | gyro technology | **committed** (`imus.ron`, 9 units, NASA's *State-of-the-Art of Small Spacecraft Technology* 2024, Table 5-9): MEMS 5 units, geometric mean 0.078 kg; FOG and RLG two units each, too few for a class fit |
| pressure sensors | range | none | none |
| release devices | diameter (clamp bands), count (bolts) | clamp band, pyro bolt | RUAG PAS 381S clamp band: 3.7 kg at 381 mm |
| cold-gas thrusters | thrust | none | **committed** (`cold_gas_thrusters.ron`, 5 Moog heads, the same report's Table 4-5): 0.04-3.6 N, mass nearly independent of thrust (16-115 g); a launcher's larger roll thrusters are extrapolated |
| turbopumps | shaft power | drive | **committed** (`turbopumps.ron`, 16 units, SP-8107 Table I; section 4.5) |
| electromechanical actuators | stall load | role (TVC, surface) | **committed** (`electromechanical_actuators.ron`, 7 flown units, Moog Form 500-1022, 2019; section 4.7): m = 0.00728·F^0.711, scatter 0.34 |
| C-band tracking transponders | none | none | **committed** (`c_band_transponders.ron`, 3 units: Ultra MD50C-5 0.567 kg and Kratos 252/253 0.510 kg read from their sheets, CPI 248G 0.200 kg `verify`): geometric mean 0.387 kg, type `radio.c_band` |
| hydraulic TVC actuators | stall load | none | none found: Moog's hydraulic units are not tabulated publicly (its CEHA self-contained units, 34-70 klbf at 420-450 lb, are a different kind); NASA's 1971 weight trade (NTRS 19710001584) not read. The hydraulic law stays a floor (4.7) |
| GNSS receivers | none | packaging | **committed** (`gnss_receivers.ron`, 9 units, Table 5-10): boards 4 units, geometric mean 0.036 kg; enclosed units 5, 0.51 kg |
| S-band radios | none | role | **committed** (`radios.ron`, 15 units, Table 9-3): transmitters 5, 0.11 kg; transceivers 8, 0.27 kg; transponders 2 (too few) |
| power distribution units | peak output power | none | **committed** (`pdus.ron`, 18 units, Table 3-9): mass rises slowly with power, wide scatter (cubesat boards to 7 kW units) |

## 6. The generic launcher (`data/craft_model/craft/small-launcher.ron`)

Built from the catalogue like a player would: five 90 kN gas-generator engines and one 35 kN vacuum gas-generator engine (section 4), LOX/RP-1, 1.6 m both stages, a 150 kg mass simulator. `cargo run -p sim --example parts_report` prints the breakdown (measured 2026-12-07, run):

| | Before the engine type | With it |
|---|---|---|
| first-stage engine | 24.5 kg (walls only) | 101.2 kg: thrust chamber 28.7 (chamber 5.8, convergent 1.3, regenerative nozzle 19.3, injector 2.3), turbopump 62.8 (fit, 347 kW), gas generator 0.3, valves 5.3 (stated), controller 3.0 (stated), exhaust duct 1.2 |
| upper-stage engine | (walls only) | 60.6 kg: thrust chamber 18.7 (of it the niobium extension 12.6), turbopump 35.4 (fit, 99 kW: extrapolated below the data), valves 2.8, controller 3.0, the rest 0.7 |
| stage 1 dry | 511 kg | 895 kg (tank 290, thrust structure 26, engines 5 × 101, interstage 73) |
| stage 2 dry | 170 kg | 197 kg |
| fairing, payload | 47, 150 kg | 47, 150 kg |
| dry total | 878 kg | 1,289 kg |

Then stiffening (2.6) and the regulators (7): the tanks gain frames and lands (first stage 290 → 299 kg with its two 1.4 kg regulators), every shell gains end frames, and the interstage on Z stringers falls from 73 to 45 kg. The IMU by its data set (5): 2.5 kg stated → 0.08 kg, a MEMS unit. The fairing sized at max-q (2.3): 47 → 49 kg. **Stage 1 878 kg, stage 2 206 kg, fairing 49 kg, payload 150 kg, dry total 1,283 kg** (measured 2026-12-07, run). Then (PARTS-3) the engines' gimbal blocks, TVC actuators and igniters (4.7-4.9), each engine bay's battery, distribution unit and harness (3.6, 3.7), and the equipment bay's GNSS receiver, radio, distribution unit and harness: **stage 1 883 kg, stage 2 211 kg, fairing 49 kg, dry total 1,294 kg** (measured, `parts_report`). Falcon 1 Flight 4 from the same catalogue: [falcon1.md](../vehicles/falcon1.md) 10.2.

A real launcher of this class is still heavier: Falcon 1, the nearest, has stages of 1,361 kg and 544 kg dry (P, [falcon1.md](../vehicles/falcon1.md) 3.3-3.4; a sanity check only, not a target for any type). What is missing, in the order it matters:
1. **The thrust structure's beams and engine mounts** (it is still a shell), isogrid, stiffened tank skirts apart from their barrel (one `construction` covers both today).
2. **The engine's remaining pieces** (4.6): gimbal and TVC actuators, igniter, manifolds.
3. **The harness and avionics** beyond one computer, one IMU and one battery per stage; insulation; pressurisation plumbing (regulators, valves, lines from the bottles).
4. **Fairing acoustics** and the nose's own buckling (2.3; the crush pressure is sized).

Each is a law or a component to add, not a factor: D138 rules out the allowance that would hide them.

## 7. Checks across parts (`craft_model::checks`, at build)

(Section 8, the data the flight side reads, follows.)

What one part's laws cannot see alone. A refusal is an error of the build; what the build cannot check goes to `Built::warnings`.

- **A pressure-fed engine against its tanks** (`checks::feeds`): every tank compartment whose outlet reaches the engine's chamber through links only (lines, valves, joined ports; never through a node or a pump) must have a design pressure of at least Pc·(1 + Δ), the chamber pressure plus the injector's drop. The lines' and valves' losses come on top and are the fluid network's, so passing is necessary, not sufficient. A pump-fed engine's tanks need only feed its pumps. An engine that states no `cycle` and `chamber_pressure` (the `small` fixture's interim engine: 5 MPa class on a tank rated to 0.6 MPa) is not checked, and a warning says so. Test: `catalogue::tests::feeds_are_checked` (the 1 MPa pressure-fed design needs 1.2 MPa: refused on the 3 bar upper-stage tank, built on a 1.5 MPa one).
- **Pressurisation:** each pressurant bottle reaches its compartment through a regulator (`regulator.gas`: `set_pressure`, `inlet_pressure`, `cda`, the fluid network's `regulator` element). The generic launcher's regulators are set between the pressure held in flight and the design pressure (3 bar first stage, 2.5 bar second), their flow area for the stage's full draw at a tenth of the bottle's 300 bar (helium choked at 30 bar, E). No isolation valve yet: the bottles feed from the start.

## 8. What the flight side reads (FLIGHT owns the motion)

- **Articulated joints** (`Built::articulation(j)`, `mount::Articulation`): for a joint whose surfaces are articulated and one of which names an `axis` anchor, the moving part, the axis point and direction in craft axes, the range and the stiffness. A hinge turns right-handed about the axis from 0 (as built) to its range, then lets go (a clamshell half). A gimbal tilts any way about axes through the point, perpendicular to its axis (the thrust's neutral direction), up to its range. A slider moves along the axis. The joint's load path while closed is the ring of the surface's diameter (the bridge's `from_model::joint` reads it).
- **Component places** (`BuiltComponent::place`, from a fill's `at: (pos, dir)` in its part's frame): a point and the unit direction it acts along, for a thruster its push on the craft (D104: torques from geometry). A fill without `at` has no place (its mass sits in its part's shell, as before).
- **Conditional layouts** (`When` on a surface or a port): a type offers several layouts by a choice parameter (the fairing's `base`, the engine's `mount`, a thrust structure's `engine_mounts` and `power_bus`); a built part has only the surfaces and ports its values select.

