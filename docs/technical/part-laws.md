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
- **Holds for:** thin walls (r/t > 10), metallic isotropic walls, unstiffened barrels (no stringers or isogrid yet), pressure from one side at a time on the bulkhead.
- **Tests:** `shape::tests::propellant_tank_by_hand` (every piece by hand; bulkhead volumes; buckling governs under load and pressure relieves it; refusals), `laws::tests::{pressure_walls, buckling_walls, walls_say_what_governs}`.

### 2.2 Structural shell (`Builder::Shell`; types `shell.interstage`, `shell.thrust_structure`, `adapter.payload`)

A cylinder or a cone frustum of length l, unstiffened, its wall the thinnest that carries SF times its design load:
- cylinder: t = √(SF·P/(2π·γ·0.605·E)) (the same law as 2.1 with no pressure);
- cone of half-angle α: SP-8019's equivalent cylinder, P_cr = 2π·γ·0.605·E·t²·cos²α, so the cylinder's t over cos α;
- never below the minimum gauge. Mass: the lateral area π·(r₀ + r₁)·slant × t × ρ.

Source: NASA SP-8007 (cylinders), SP-8019 (cones). D, γ E. A thrust structure is a shell for now (brief-parts) whose design load is its engines' thrust, with an engine mount per engine on its bottom face (`engine_count`, `centre_engines`, `engine_circle`: geometry). A payload adapter's `fairing_diameter` gives two half-ring anchors for the fairing's halves. Holds for: unstiffened monocoque walls; no ring frames, stringers or isogrid; no local loads at the engine mounts. Tests: `shape::tests::shells_fairings_and_simulators`, `laws::tests::buckling_walls`.

### 2.3 Fairing half (`Builder::FairingHalf`; type `fairing.ogive_half`)

A cylinder under a tangent ogive (radius ρ = (R² + L²)/(2R); y(z) = √(ρ² − z²) − (ρ − R)), its area summed over 64 frustum bands, halved; a sandwich wall of two face sheets and a core, areal mass 2·t_f·ρ_f + t_c·ρ_c. The face and core thicknesses are the designer's (geometry); **no sizing check yet** (the max-q pressure and acoustic loads that size a real fairing's sandwich come later). D (geometry) with E thicknesses. Its primitives are the whole fairing's until a half-shell primitive exists, so the two halves draw one fairing. Test: `shape::tests::shells_fairings_and_simulators`.

### 2.4 Mass simulator (`Builder::MassSimulator`; type `payload.mass_simulator`)

A cylinder whose mass is its design value (answer 77): the one part whose mass is chosen, not derived.

### 2.5 The interim engine (`Builder::Engine`; type `engine.liquid_bipropellant`)

CORE's fixture builder: a cylindrical chamber and a conical nozzle whose wall is given, mass = area × wall × ρ. No turbomachinery, injector, gas generator or gimbal, so it is far below a real engine's mass (section 6). Section 4's engine type replaces it.

## 3. Component laws (`laws::Law`, named by a component type's `mass: Law(..)`)

### 3.1 Pressure vessel (`Law::Vessel`; type `bottle.pressurant`)

A sphere of inner volume V, r = (3V/(4π))^(1/3). Metal: t = max(SF·p·r/(2σu), gauge), m = 4π·r²·t·ρ, which is (3/2)·SF·p·V·ρ/σu for a thin wall. Overwrapped: the overwrap carries all the pressure at the same t (its own σu and ρ) and a metal liner of the given thickness adds 4π·r²·t_l·ρ_l. The overwrap's strength is `materials.ron`'s quasi-isotropic laminate's, conservative against a filament-wound overwrap (fibre-direction strength is several times higher): an 120 L, 300 bar bottle gives 24.5 kg. D. Test: `laws::tests::vessels_and_tubes`. To check against published bottle masses (the check of overview 2.2) when the data set exists.

### 3.2 Tube (`Law::Tube`; type `line.tube`)

t = max(SF·p·(d/2)/σu, gauge), m = π·(d + t)·t·L·ρ. A pump-fed line at a few bar is gauge-bound. The length is straight until routing (session 3) gives the routed one. D. Test: `laws::tests::vessels_and_tubes`.

### 3.3 Battery (`Law::Battery`; type `battery.cells`)

Cells: n = series × parallel, each C·V (Wh); their mass n·C·V/e (e: the cell's specific energy, Wh/kg), their volume n·C·V/ρ_e (energy density). Cylindrical cells in a square grid fill π/4 of their box; the case is a cube of that volume with a wall t_c, mass 6·a²·t_c·ρ. The cell's numbers are its datasheet's: a premade design picks a real cell (the Saft VES16: 4.5 Ah, 0.115 kg, 140 Wh/kg, 314 Wh/L, P, from the owner's research intake). D (geometry) on P cell data. Test: `laws::tests::springs_and_batteries`.

### 3.4 Spring pusher (`Law::Spring`; type `pusher.spring`)

A helical spring's wire is in torsion: a solid round wire stores τ²·V/(4G) at a surface shear stress τ, so V = 4·G·U/τ², m = V·ρ, with G = E/(2(1 + ν)), ν = 0.3, and τ = 0.45·σu (Shigley's *Mechanical Engineering Design*, ch. 10, static compression springs; E). The Wahl curvature factor and the coils' end turns are ignored. A 250 J spring of 301 stainless: 1.77 kg. D with E allowable. Test: `laws::tests::springs_and_batteries`.

### 3.5 A stated mass, until the data set (`Mass::Param`)

`valve.propellant`, `computer.flight`, `sensor.pressure`, `sensor.imu`, `release.pyro_bolt`, `release.clamp_band`, `thruster.cold_gas`: physics is thin, so D138 wants a correlation over a data set of many real units (section 5). Until each set is collected, the design states the mass with an E label and its reason. When a set lands, the type's `mass: Param("mass")` becomes `mass: Fit(set: …, x: …)` and the designs drop their mass: no code change.

## 4. The engine type (not built)

Planned (brief-parts step 6): chamber and nozzle geometry from throat area, area ratio, contraction ratio and characteristic length (L*); chamber wall from pressure and temperature; the nozzle extension from its area and an areal density; the turbopump and gas generator as components whose masses are fitted correlations (E) over a data set of real turbopumps (power, shaft speed, mass). Performance is not a part law: thrust and Isp come through NETWORKS' engine boundary (D139).

## 5. Correlations (`laws::DataSet`, `laws::Fit`, `Mass::Fit`)

A data set is a RON file in `data/craft_model/correlations/<id>.ron`: what it holds, y and its unit, optionally x and its unit, and rows (a unit's name, its class if any, x, y, its source, and `verify` when a value was given from memory, as `materials.ron`). At load, the set is fitted by least squares on the logarithms: y = a·x^b, or y = a (the geometric mean) without x, overall and per class with at least three units (`laws::MIN_ROWS`: never one vehicle). The fit records its scatter (the RMS of the ln residuals) and its x range. A type names a fit with `mass: Fit(set, x, class, count)`; the build reports the set and the number of units. Test: `laws::tests::fits`.

**No data set is committed yet** (2026-12-07): the sets below are the next job, in this order. The seed values are what the owner's research intake (`chatGPT/task-one/intake/`) holds with sources:

| Set | x | Classes | Seed rows (P, intake) |
|---|---|---|---|
| propellant valves | inlet diameter | ball, butterfly, poppet | none (the intake's Moog 50-1451 is a regulator: 1.36 kg, MEOP 186 bar) |
| flight and engine computers | none | channels | none |
| sensors | none | pressure, IMU | none |
| release devices | diameter (clamp bands), count (bolts) | clamp band, pyro bolt | RUAG PAS 381S clamp band: 3.7 kg at 381 mm |
| cold-gas thrusters | thrust | gas | Moog 58E142A: 16 g at 0.12 N |
| turbopumps and gas generators | shaft power | cycle | the intake's RL10A-3-3A turbopump flows (no mass) |

## 6. The generic launcher (`data/craft_model/craft/small-launcher.ron`)

Built from the catalogue like a player would: five 90 kN engines and one 35 kN vacuum engine (interim engine type), LOX/RP-1, 1.6 m both stages, a 150 kg mass simulator. `cargo run -p sim --example parts_report` prints the breakdown (measured 2026-12-07, run): stage 1 511 kg dry (tank 290, thrust structure 26, engines 5 × 24.5, interstage 73), stage 2 170 kg, fairing 47 kg, payload 150 kg, 878 kg in all.

That is far lighter than a real launcher of this class: Falcon 1, the nearest, has stages of 1,361 kg and 544 kg dry (P, [falcon1.md](../vehicles/falcon1.md) 3.3-3.4; a sanity check only, not a target for any type). Its own budget there puts about 470 kg of the first stage in the engine. What is missing, in the order it matters:
1. **The engine**: turbomachinery, injector, gas generator, gimbal and TVC actuators (section 4). The interim engine is its chamber and nozzle walls only.
2. **Stiffening**: ring frames at the head joints and the skirts, stringers or isogrid, weld lands (thicker metal at every weld), the thrust structure's beams and engine mounts. The walls here are unstiffened monocoque at minimum gauge or buckling thickness.
3. **The harness and avionics** beyond one computer, one IMU and one battery per stage; insulation; pressurisation plumbing (regulators, valves, lines from the bottles).
4. **Fairing sizing** against max-q pressure and acoustics (2.3).

Each is a law or a component to add, not a factor: D138 rules out the allowance that would hide them.
