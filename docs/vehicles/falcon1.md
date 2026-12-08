# Feature data: Falcon 1, Flight 4 (RatSat), 28 September 2008

## State

Started 2026-12-07 by FALCON1-DATA. **All 11 sections drafted** (first pass). Sections 1 to 8 rest on the PUG Rev 7 (primary), SpaceX/Musk statements via Spaceflight Now, SatNews, Space.com, a SpaceX data set in a NASA 2011 environmental assessment, and Wikipedia where marked E. Sections 9 to 11 are the model mapping, calibration and gaps. Not obtained (blocked, 403): the 2007 SSC07-III-6 and 2008 IAC Flight 3 papers, the SpaceX Falcon 1 press kits, the 2007 USAF Falcon EA. Downloaded files: `/private/tmp/claude-501/-Users-ben-sunscatter/75f9a899-87ee-47f6-858e-90d6c67063ba/scratchpad/falcon1/` (`pug.pdf`, `pug.txt`, the layout drawing `fig-000.png`, `rp_ea.txt`).

Corrections to the earlier research file `electron-falcon1.md` section 4: stage 1 propellant is 21,491 kg (not 21,487); the vacuum thrust is resolved (4.1: 405 kN, D); the "Stage 2 ignition 3.2 g to 6.0 g" load row is not an ignition value (3.5); the PUG's 169 s burn does not match the flown 157 s (4.1).

## 0. How to read this sheet

Same tags as [falcon9.md](falcon9.md): **P** published (source given), **D** derived (the arithmetic is shown), **E** estimate (basis given), **U** unknown. Sources are `[F#]` at the end. Where sources disagree, the range is given and one value is picked with the reason.

Primary sources are scarce. The only primary document that is public and complete is the SpaceX Falcon 1 Payload User's Guide Rev 7 (May 2008) [F1]; its Figure 2-5 is a dimensioned layout drawing. The rest is SpaceX press updates carried by Spaceflight Now [F2, F3], SpaceX's 2007 Merlin 1C announcement [F5], and Musk's post-flight updates carried by SatNews [F6, F7]. Wikipedia's Falcon 1, Merlin and Kestrel pages cite SpaceX papers (Bjelde, Vozoff, Shotwell, SSC07-III-6; IAC papers) that could not be downloaded in this pass (403 from the host), so their numbers are tagged **E** (secondary), not P.

**Frame.** The PUG layout uses a station axis X in inches, 0 at a datum below the first-stage nozzle exit, increasing up the stack; the engine's gimbal axis is at station 100.00 [F1 Fig 2-5]. This sheet keeps those stations and gives metres (z = station x 0.0254). Angles about the axis are not published (U).

**A warning on vehicle versions.** Flight 4 flew the **Falcon 1 with Merlin 1C (regeneratively cooled) and Kestrel 2** [F1 Table 2-1]. Flights 1 and 2 flew Merlin 1A (ablative); Flight 3 was the first Merlin 1C. Wikipedia and Astronautix mix figures for the Falcon 1e (125,000 lbf, 1C at full rating) and the Falcon 9 Merlin 1C (94-95k lbf SL) into their Falcon 1 pages. Only the numbers marked Falcon 1 below are for the flown stage.

---

## 1. Stack geometry

### 1.1 Overall

| Quantity | Value | Tag | Source, or derivation |
|---|---|---|---|
| Stages | 2, both LOX / RP-1 (kerosene) | P | [F1] 2.1.1 |
| Length quoted | 70 ft (21.3 m), "both stages with fairing and interstage" | P | [F1] Table 2-1 |
| Length from the layout drawing | station 891.83 in = **22.65 m** (datum to nose tip); about 22.0 m from the nozzle exit (exit at station about 25, D below) | P/D | [F1] Fig 2-5. The 21.3 m and 22.0 m do not agree; the drawing is dimensioned, the table is rounded or counted differently. **Pick the drawing.** |
| Stage diameter | 66.16 in = **1.680 m** (first-stage tank; "5.5 ft" in the table) | P | [F1] Fig 2-5, Table 2-1 |
| Fairing diameter | 60.00 in = **1.524 m** (text: 1.54 m; table: "5 ft") | P | [F1] Fig 2-5 and 2.1.1.4. **Pick 1.524 m** (the drawing dimension). |
| Liftoff mass with RatSat | **27,743 kg** | D | 1,361 + 21,491 + 544 + 4,037 + 145 + 165 (section 3). Astronautix gives 27,670 kg [F8], Wikipedia 28,000 kg [F9]: both within 1 % of this, so the stage masses are consistent. |
| Liftoff thrust | 78,000 lbf = **347 kN** (sea level) | P | [F1] Table 2-1; [F2] "ramped to 78,000 lb" |
| Liftoff thrust to weight | **1.275** | D | 347.0 kN / (27,743 kg x 9.80665). PUG quasi-static axial load at liftoff 1.2 +/- 0.4 g [F1 Table 3-6]. Consistent. |

### 1.2 Stations along the axis (from the PUG layout drawing)

The labelled stations are P (dimension text on the drawing [F1 Fig 2-5]). The unlabelled ones are D: I measured them off the drawing image in pixels against the labelled stations 100.00 and 756.36 (1.932 px per inch), so each carries about +/- 3 in (0.08 m).

| Feature | Station (in) | z (m) | Tag |
|---|---|---|---|
| Datum | 0 | 0 | P |
| First-stage nozzle exit plane | about 25 | about 0.65 | D |
| Engine gimbal axis | **100.00** | **2.540** | P |
| Aft end of first-stage tank (thrust-structure ring, "launch mount") | about 135 | about 3.43 | D |
| Common bulkhead, rim of its dome (convex aft) | about 311 (apex about 290) | about 7.90 (7.37) | D |
| Forward end of first-stage tank (forward dome apex) | about 540 | about 13.7 | D |
| Interstage starts (first-stage tank forward skirt) | about 526 | about 13.4 | D |
| Stage separation plane (top of the interstage) | about 653 | about 16.6 | D |
| Second-stage tanks (both domes) | about 653 to 745 | about 16.6 to 18.9 | D |
| Fairing separation plane | **756.36** | **19.212** | P |
| Payload mounting plane (top of the payload adapter) | **768.03** | **19.508** | P |
| End of the fairing cylinder | **817.20** | **20.757** | P |
| End of the first cone | **847.32** | **21.522** | P |
| Nose tip | **891.83** | **22.652** | P |

Assembly lengths:

| Assembly | Length | Tag | Basis |
|---|---|---|---|
| First stage tank (barrel plus domes) | about 405 in = **10.3 m** | D | stations 135 to 540. |
| Of which RP-1 tank (aft) | about 4.5 m | D | stations 135 to 311 (rim of the common bulkhead); the bulkhead dome intrudes into it. |
| Of which LOX tank (forward) | about 5.8 m (6.35 m with the bulkhead dome) | D | stations 311 (290) to 540. |
| Interstage (stays with the first stage) | about 127 in = **3.2 m** from the tank forward end to the separation plane | D | The Kestrel nozzle lives inside it (drawing). |
| First stage with interstage, nozzle exit to separation plane | about 628 in = **16.0 m** | D | 653 - 25. |
| Second stage tank section | about 92 in = 2.3 m | D | 653 to 745. |
| Payload adapter | 768.03 - about 745 = about 0.6 m | D | the stage 2 forward dome to the payload mounting plane. |
| Fairing | 135.47 in = **3.441 m** | P (derived from P stations) | 891.83 - 756.36. Cylinder 60.84 in (1.545 m), cone 1 30.12 in (0.765 m), nose cone 44.51 in (1.131 m). Biconic with a blunt tip. |
| Fairing payload volume ("dynamic envelope") | Figure 2-1 in [F1] (not transcribed; the figure is dimensioned in m and inches) | P | to digitise if payload volume matters; RatSat is 1.5 m long and hexagonal, so it sits well inside. |

**Check of the tank stations by volume (D).** With 2:1 ellipsoidal domes 16.5 in deep, the bulkhead dome 21 in deep, and the stations above, the RP-1 tank holds 8.82 m3 and the LOX tank 13.38 m3. At 3 % ullage, 1,141 kg/m3 LOX and 815 kg/m3 RP-1, that is 14,808 kg LOX + 6,970 kg RP-1 = 21,778 kg, within 1.3 % of the PUG's usable 21,491 kg (usable excludes residuals and the engine's start and shutdown losses, so the loaded mass should be a little higher). The loaded mixture ratio from the geometry is 2.12 (D). This is the strongest evidence that the stations above are right.

### 1.3 The engines in the stack

- **Merlin 1C**, first stage, one, on the axis, gimbal axis at station 100.00; the nozzle bell extends below the gimbal axis by about 75 in (1.9 m) (D, drawing); the turbopump and gas generator sit beside the chamber, and the turbine exhaust duct points down and out [F1 Fig 2-5].
- **Kestrel 2**, second stage, one, on the axis, in the interstage under the second stage; a large niobium nozzle extension fills much of the interstage's height [F1 Fig 2-5; section 4].
- Two spherical vessels sit next to the Kestrel chamber at the base of the second stage (the drawing shows one large sphere beside the engine and one smaller one above it): the helium COPVs and/or the cold-gas bottle (section 5; their identity is E).

---

## 2. Structure and materials

### 2.1 First stage

| Quantity | Value | Tag | Source, or reasoning |
|---|---|---|---|
| Architecture | "patent pending, graduated monocoque, common bulkhead, flight pressure stabilized"; "a blend between a fully pressure stabilized design, such as Atlas II and a heavier isogrid design, such as Delta II"; keeps the mass efficiency of pressure stabilisation but supports its own weight on the ground | P | [F1] 2.1.1.1 |
| Alloy | "space grade aluminum alloy" (the guide does not name it). 2219 friction-stir-welded is the secondary claim | P / E | [F1]; Wikipedia, citing SpaceX's 2007 small-satellite paper [F9]. Pick `al-2219` as the material, tagged E. |
| Tank order, top to bottom | LOX (forward), RP-1 (aft), one common bulkhead between them; the dome of the bulkhead is convex aft (into the RP-1 tank) | P (common bulkhead), D (order and dome direction) | [F1]; drawing [F1 Fig 2-5]: a perforated dome with the feedline leaving its apex |
| LOX feedline | a straight line from the bulkhead apex through the centre of the RP-1 tank to the engine, about 4.5 m long | D | drawing, the long tube in the section view. Whether it is insulated or double-walled is U. |
| Wall thickness | **U** (not published). Estimate **2 to 3 mm** in the barrel (E) | E | Reasoning in 3.3: a 59.4 m2 tank surface at 3 mm of 2219 is 506 kg, the largest share of the 893 kg left of the dry mass after the engine. Pressure alone needs only 0.7 mm (hoop, 2 bar gauge, 0.84 m radius, 250 MPa design stress), so the walls are set by axial load and the pressure-stabilised buckling margin, not by the ullage pressure. Axial load at burnout is 6.4 g (PUG) on about 4.9 t above, about 0.3 MN, 57 kN/m on the 5.28 m circumference; a 2 mm 2219 cylinder has a classical buckling line load of about 0.6 x E t/R = 105 MPa x 2 mm = 210 kN/m, knocked down to 0.3 gives 63 kN/m unpressurised. So 2 mm is the thinnest that holds unpressurised; thicker where the bending is (aft). |
| Domes | 2:1-class ellipsoids: about 0.42 m deep on a 0.84 m radius (depth/radius 0.5); bulkhead dome deeper, about 0.53 m (0.64) | D | measured on the drawing, +/- 0.08 m |
| Rings and seams | about 12 circumferential seams or ring bands show along the barrel; they are the friction-stir seams between rolled panels and the stiffening bands of the "graduated" skin | D | drawing |
| Stage 1 fatigue and margins | "over 190 cryogenic pressure cycles with no evidence of fatigue" on a flight stage; designed for reuse, so higher margins than an expendable stage | P | [F1] 2.3 |
| Interstage | aluminium, no construction stated; 3.2 m long, stays with the first stage; the Kestrel and its nozzle sit inside it; the drawing shows a plain cylinder with a few access panels and one large panel near the top | P (stays with S1: [F1] Fig 2-5 geometry; the Kestrel nozzle inside it), U (skin type) | A skin-and-stringer shell is the fairing's construction ([F1] Table 2-1); take the same for the interstage (E). |
| Thrust structure | a four-leg open truss from the tank aft ring to the engine gimbal at station 100, with the "launch mount" ring at the tank aft end | D | drawing |
| Hold-down | the vehicle is held down after ignition until the engine is verified | P | [F1] 2.3 |

### 2.2 Second stage

| Quantity | Value | Tag | Source, or reasoning |
|---|---|---|---|
| Alloy | aluminium-lithium, "the highest strength to weight ratio of any aluminum and currently used by the Space Shuttle External Tank" (the ET alloy is 2195 in its Super Lightweight form); the guide does not name the alloy. Wikipedia says 2014 aluminium with Al-Li planned for Falcon 1e | P (Al-Li), E (2195) | [F1] 2.1.1.2; Wikipedia [F9] cites the 2007 paper, which is older. **Pick Al-Li per the Rev 7 PUG**, material `al-li-2195` (E for the exact alloy). |
| Construction | "precisely machined from thick plate with integral flanges and ports" to minimise welds; the major circumferential welds by an automated welding machine | P | [F1] 2.1.1.2. So the walls are machined (integrally stiffened) rather than rolled sheet. |
| Common bulkhead | yes: LOX forward, RP-1 aft, a feedline from the bulkhead apex through the RP-1 tank to the engine | P (common bulkhead: "in tanks with a common bulkhead", SpaceX data via [F14]), D (order and feedline: the drawing, which shows the same layout as stage 1) | |
| Tank length with domes | about 2.3 m (stations 653 to 745) | D | drawing |
| Wall thickness | **U**; estimate **3 to 5 mm** (E) | E | The stage is pressure-fed at about 13 bar (1.3 MPa, see 5.2), so the pressure sets the walls: hoop t = 1.4 x 1.3 MPa x 0.84 m / sigma. With sigma 300 MPa (a welded Al-Li allowable) that is 5.1 mm, with 400 MPa (parent plate) 3.8 mm. Machined from plate with integral stiffening, so the equivalent smeared thickness is 3 to 5 mm. Check: about 17 m2 of tank surface (barrel 7.9, two domes 6.1, bulkhead dome 3.1) at 4 mm and 2,700 kg/m3 is 185 kg, one third of the stage's 544 kg dry mass (3.4). |
| Operating pressure | about 13 to 15 bar absolute (E) | E | see 5.2: the 9.8 kg of helium for stage 2 matches 13 bar at 250 K. |
| Pressure stabilisation | not a stage 2 property (the guide only says the first stage is flight pressure stabilised) | P (absence) | |

### 2.3 Fairing

| Quantity | Value | Tag | Source |
|---|---|---|---|
| Type | "Aluminum skin & stringer, biconic", two halves split along a longitudinal line | P | [F1] Table 2-1 and Fig 2-5 ("fairing split line") |
| Mass | 320 lb = **145 kg** | P | [F1] |
| Diameter / length | 1.524 m / 3.441 m (section 1.2); payload envelope: the guide's Figure 2-1, 1.54 m text | P | [F1] |
| Access door | one 0.2 m (8 in) diameter door, contingency only | P | [F1] 2.1.1.4 |
| Acoustic blankets | nominal 5 cm blanket inside | P | [F1] Table 3-9 header |
| Internal pressure decay | at most 0.23 psi/s during ascent | P | [F1] 3.4.4.6 |
| Skin thickness | **U**; about 11 m2 of surface at 13 kg/m2 including stringers, rings, blankets and the separation hardware | D | 145 kg / 10.4 m2 (cylinder, cone, nose areas from section 1.2) = 13.9 kg/m2. A bare 1.5 mm skin is 4 kg/m2, so about two thirds of the mass is stringers, frames, joint hardware and blanket (E). |

### 2.4 Payload adapter and avionics bay

The drawing shows an avionics bay on the second stage's forward skirt (stations about 745 to 756) and a payload adapter cone with a lattice (isogrid) pattern between the avionics bay and the payload mounting plane at 768.03 in (19.508 m). The payload interface is a 38 in (0.9652 m) Marmon band as standard [F1 2.1.1.5]. On Flight 4 RatSat was bolted on and not released (section 7). Adapter mass **U**.

---

## 3. Masses

### 3.1 The published masses (all P, [F1] Table 2-1)

| Quantity | lb | kg | Tag |
|---|---|---|---|
| First stage dry mass (tank structure, engine, plumbing, avionics share, parachute recovery kit, interstage?) | 3,000 | **1,360.8** | P (what the dry figure includes is U; see 3.3) |
| First stage usable propellant | 47,380 | **21,491** | P |
| Second stage dry mass | 1,200 | **544.3** | P |
| Second stage usable propellant | 8,900 | **4,037** | P |
| Fairing | 320 | **145.1** | P (aluminium skin and stringer, biconic) |
| Payload, Flight 4 (RatSat) | 364 | **165** | P ([F3], [F4]) |
| Payload mass limit in the guide | 2,200 | 1,010 | P ([F1] Table 3-1, a mass-properties limit shared with the Falcon 1e; the performance charts [F1 Fig 2-3, 2-4] and Astronautix [F8] give the Falcon 1 about 420 kg to 200 km at 9.1 deg) |

The earlier research file listed the first stage propellant as 21,487 kg; 47,380 lb x 0.45359237 = 21,491 kg. Use 21,491.

### 3.2 Propellant split (the load by fluid)

The PUG gives only the sum. A SpaceX data set quoted in NASA's 2011 routine-payload environmental assessment [F14] gives the split, so the split is P (secondary, SpaceX numbers) and the mixture ratio follows from it.

| Quantity | Value | Tag | Basis |
|---|---|---|---|
| Stage 1 LOX / RP-1 (SpaceX via NASA EA) | 14,490 kg (31,940 lb) / 6,737 kg (14,850 lb); total 21,227 kg | P | [F14] section 2.2.1.2. 1.2 % below the PUG's 21,491 kg usable. |
| Stage 1 loaded O/F | **2.151** | P/D | 14,490 / 6,737. Geometry check (section 1.2) gave 2.12. |
| Stage 1 tank capacity ("potential maximum") | 15,587 kg LOX + 7,159 kg RP-1 = 22,746 kg | P | [F14] Table 2-2; 6 % above the PUG usable, as expected for ullage and margin. |
| **Pick: stage 1 LOX / RP-1 scaled to the PUG's 21,491 kg** | **14,670 kg / 6,821 kg** | D | 21,491 x 2.151 / 3.151 and / 3.151. The PUG total is the later (May 2008) and flight-consistent number: with 137.7 kg/s (section 4.1) it burns 156.1 s against the observed 157 s MECO; 21,227 kg would give 154.2 s. |
| Stage 2 LOX / RP-1 (SpaceX via NASA EA) | 2,511 kg (5,537 lb) / 1,083 kg (2,387 lb); total 3,594 kg; "in tanks with a common bulkhead" | P | [F14]. **This does not match the PUG's 4,037 kg usable (12 % more) and its own tank-capacity row (2,695 + 1,142 = 3,837 kg) is lower than the PUG usable.** |
| Stage 2 loaded O/F | **2.32** (EA) | P/D | 2,511 / 1,083. Geometry check (drawing, section 3.4): 2.24. |
| Which stage 2 total to pick | **PUG 4,037 kg** | D | The flight needs it: Kestrel at 6,900 lbf burned about 413 to 421 s in total on Flight 4 (first burn 406 to 414 s plus the 6.8 s restart). 3,594 kg would last 364 s at 317 s Isp (9.88 kg/s) and 370 s at 327 s. The EA's second stage numbers are the older, smaller tank (Falcon 1 before the Kestrel 2 stage); the PUG is the Rev 7 vehicle. |
| **Pick: stage 2 LOX / RP-1** | **2,818 kg / 1,219 kg** | D | 4,037 x 2.32 / 3.32 and / 3.32 |
| Propellant not usable (residual, trapped, start and shutdown losses), both stages | **U** | U | The PUG says "usable". Stage 1 burns to depletion (section 4). Take 0.5 to 1 % of the load as a first value (E). |
| Density used for geometry checks | LOX 1,141 kg/m3 at 90 K; RP-1 about 815 kg/m3 (E; Falcon 9 sheet used 825 at 266 K) | E | NIST / [falcon9.md] 7 |

### 3.3 First stage dry mass: the budget (all E unless marked; the sum is checked against the P total)

PUG dry mass **1,361 kg** (P). What the number includes is U; the layout drawing shows the engine, tanks, thrust structure and interstage, so I take it to include all of those, the helium COPVs, and the recovery kit if it was fitted (U whether the Flight 4 stage carried its parachutes; SFN says the stage was not expected to survive reentry for lack of thermal protection, which suggests the kit was aboard).

| Item | Mass (kg) | Tag | Basis |
|---|---|---|---|
| Merlin 1C (Falcon 1 rating) | **468** | D | Thrust-to-weight 92 (sea level) from SpaceX [F5] x 95,000 lbf (422.6 kN) rated: 422.6 kN / (92 x 9.80665) = 468 kg. Wikipedia's 630 kg [F9] is uncited and gives a thrust-to-weight of 68, which contradicts the 92; not used. The turbopump alone is 68 kg (150 lb) per Wikipedia, E. |
| Tank walls and domes (59.4 m2 at 2 to 3 mm 2219, 2,840 kg/m3) | 340 to 510 | E | section 2.1; pick **430** |
| Common bulkhead (included in the 59.4 m2: the dome is counted once as a wall; its second skin is none) | 0 extra | E | one wall, a single dome |
| Interstage (17.0 m2 skin and stringer at 4 to 6 kg/m2) | 70 to 100 | E | pick **85** |
| Thrust structure, launch mount ring, tank aft ring | 50 to 80 | E | pick **65** |
| LOX feedline, RP-1 line, bleed and fill, vents, pressurisation plumbing | 30 to 50 | E | pick **40** |
| Helium COPVs (Arde Inconel-lined composite) | 30 to 50 | E | 16.5 kg of helium is carried (P, [F14]). At an assumed 31 MPa and 300 K that is about 0.35 to 0.40 m3 of vessel (ideal gas 50 kg/m3, real gas about 42); the stored energy PV is about 11 MJ, and a COPV with a performance factor PV/(m g) of 25 km weighs about 45 kg. Pick **40** (the pressure 31 MPa is E; U in the sources). |
| Avionics share, harness, batteries, engine computer, sensors | 40 to 70 | E | pick **50** |
| Parachute recovery system (drogue, main, canopy, harness, deployment) | 60 to 100 | E | pick **80** (U whether it flew) |
| Separation system (explosive bolts, pneumatic pushers and their bottle) | 15 to 30 | E | pick **20** |
| Sum of picks | **1,278** | D | |
| Unmodelled mass (brackets, fasteners, TPS on the engine bay, paint, anything above) | **83** | D | 1,361 - 1,278. The model reports the gap rather than spreading it over parts (as the Falcon 9 sheet does). |

### 3.4 Second stage dry mass: the budget

PUG dry mass **544 kg** (P).

| Item | Mass (kg) | Tag | Basis |
|---|---|---|---|
| Kestrel engine | **50** | E | Wikipedia and Astronautix list 52 kg (uncited); thrust-to-weight 65 gives 48 kg. Pick 50. |
| Tank walls (17.1 m2 at 3 to 5 mm Al-Li, 2,700 kg/m3) | 140 to 230 | E | section 2.2; pick **185** |
| Helium COPVs (9.8 kg He, [F14]) plus the heat exchanger | 25 to 40 | E | pick **30** |
| Cold-gas RCS (thrusters, valves, plumbing) | 8 to 20 | E | pick **12** |
| Avionics bay: flight computer, IMU, GPS, S-band and C-band transmitters, batteries, video downlink | 50 to 90 | E | pick **70** |
| Payload adapter cone and avionics bay structure | 40 to 70 | E | pick **55** |
| Plumbing, feedline, wiring, TEA-TEB igniter hardware | 30 to 50 | E | pick **40** |
| Separation system (stage 2 side of the stage joint, Marmon clamp, pushers, payload ring) | 15 to 35 | E | pick **25** |
| Sum of picks | **467** | D | |
| Unmodelled mass | **77** | D | 544 - 467 |

### 3.5 Totals check

| Quantity | Value | Tag |
|---|---|---|
| Stage 1 loaded: dry 1,361 + propellant 21,491 | 22,852 kg | D |
| Stage 2 loaded: dry 544 + propellant 4,037 | 4,581 kg | D |
| Upper composite at stage 1 burnout: stage 2 + fairing + RatSat | 4,581 + 145 + 165 = 4,891 kg | D |
| Mass at liftoff | 27,743 kg | D (Astronautix 27,670; Wikipedia 28,000; NASA EA 27,200: [F8, F9, F14]) |
| Mass after MECO (stage 1 empty + upper composite) | 1,361 + 4,891 = 6,252 kg (plus unusable propellant, U) | D |
| Mass at stage 2 ignition (stage 2 + fairing + RatSat, interstage gone) | 4,891 kg | D |
| Mass after fairing jettison | 4,746 kg | D |
| Mass at SECO (burned about 4,037 kg less the residual) | about 709 + residual kg | D |

At stage 1 burnout the acceleration is 400 kN / 6,252 kg = 6.5 g (D). The PUG's design load there is 6.4 +/- 1.25 g steady (Table 3-6) and its example acceleration history (Figure 3-4, digitised by eye: 1.25 g at liftoff, 6.4 g at first stage burnout, a gap of about 7 s, then 0.65 g at stage 2 ignition rising to 3.4 g just before stage 2 cutoff): consistent. The stage 2 ignition value 0.65 g matches 30.7 kN / (4,891 + payload differences) (0.64 g, D). Stage 2 cutoff at 3.4 g implies a final mass of 30.7 kN / (3.4 x 9.80665) = 921 kg, so the example in the guide has a payload of roughly 350 kg. **Do not use Table 3-6's "Stage 2 ignition 3.2 g to 6.0 g" row as a check on ignition**: with 6,900 lbf thrust 3.2 g needs a 980 kg stage; it describes the range of the stage 2 burn's accelerations in the loads analysis and its text does not match the figure (Flag for the lead: the earlier research file reproduced the row without noting this.)

## 4. Propulsion

### 4.1 Merlin 1C as flown on Flight 4 (the Falcon 1 configuration)

**Version.** Flight 4 flew the regeneratively cooled Merlin 1C, its second flight (the first was Flight 3, 2 Aug 2008) [F4, F6, F12]. Merlin 1A (ablative chamber) flew on Flights 1 and 2. The PUG Rev 7 text in its reliability list still says "an ablative chamber" [F1 2.3]; that sentence was not updated, and SpaceX's own Flight 3 and 4 statements say regenerative cooling (Space.com, SpaceX update via Musk [F13]; SFN/SpaceX [F4]). **Pick regenerative.**

**What is published for the engine as flown (P, [F1] Table 2-1):** liquid LOX / kerosene, "pressure fed on gas generator cycle" (the Table's phrase; it means a gas-generator turbopump cycle), turbopump (one engine, one shaft for both LOX and RP-1: [F1] 2.3), hydraulic TVC, roll control by turbopump exhaust, burn to depletion, no restart, heated-helium tank pressurisation, thrust 78,000 lbf sea level, vacuum Isp 300 s, nominal burn 169 s (see the check below), pintle injector (2.3).

| Quantity | Value | Tag | Source, or derivation |
|---|---|---|---|
| Cycle | gas generator, open, fuel-rich; one shaft driving LOX and RP-1 pumps; gas generator exhaust leaves through a movable duct (roll control) | P (GG, single shaft: [F1]); E (fuel-rich, open: Wikipedia citing Sutton) | [F1] 2.3, Table 2-1; [F9] |
| Injector | pintle, "selected for both engine stages for its inherent combustion stability" | P | [F1] 2.3 |
| Chamber and nozzle cooling | regenerative with RP-1; at the F9 rating 100 lb/s (45.4 kg/s) of kerosene cools the chamber and nozzle and can absorb 10 MW | P | SpaceX Nov 2007 [F5] (the rating is the higher F9 one; the Falcon 1 flow is lower, 87 % of it, so about 39 kg/s and 8.7 MW, D) |
| Thrust, sea level, Falcon 1 | **347 kN (78,000 lbf)** | P | [F1] Table 2-1; [F2] |
| Isp, vacuum, Falcon 1 | **300 s** | P | [F1] Table 2-1 |
| Thrust, sea level, F9 rating | 95,000 lbf = 422.6 kN | P | [F5] |
| Thrust, vacuum, F9 rating | "over 108,000 lbf" = 480.4 kN | P | [F5] |
| Isp, vacuum, F9 rating | 304 s | P | [F5] |
| Propellant flow, F9 rating | 350 lb/s = 158.8 kg/s | P | [F5] |
| Thrust-to-weight, sea level, F9 rating | 92 | P | [F5] |

**The vacuum thrust discrepancy, resolved (the research file's section 5 item 7).** The numbers in the search snippets are two different power settings of the same engine, and the primary source (SpaceX's own November 2007 announcement [F5]) gives both end points:

- *F9 rating* (Wikipedia's infobox 420 / 480 kN, which cites the same SpaceX announcement): sea level 95,000 lbf (422.6 kN), vacuum over 108,000 lbf (480.4 kN), Isp 304 s, flow 350 lb/s (158.8 kg/s), chamber pressure 6.77 MPa (E, [F9] citing an NSPO document). Check: 480.4 kN / (304 x 9.80665) = 161.1 kg/s vs 158.8 kg/s (1.4 % apart: the "over 108,000" is a lower bound).
- *Falcon 1 as flown*: sea level **78,000 lbf = 347.0 kN** (P, PUG), vacuum Isp 300 s (P, PUG). The vacuum thrust is not in the PUG; derive it. The step from sea level to vacuum at fixed nozzle exit area is Pa x Ae. At the F9 rating it is 480.4 - 422.6 = 57.8 kN, which gives Ae = 57.8 kN / 101.325 kPa = **0.570 m2** (exit diameter **0.852 m**; D, lower bound because of the "over"). With expansion ratio 14.5 (E: Astronautix [F8], Wikipedia 1D section) the throat area is 0.0393 m2, **throat diameter 0.224 m** (D).
  Then Falcon 1 vacuum thrust = 347.0 + 57.8 = **404.8 kN (91,000 lbf)** (D); mass flow = 404.8 kN / (300 x 9.80665) = **137.6 kg/s**; sea-level Isp = 347.0 / 137.6 / 9.80665 x 1000 = 257 s.
- *Checks against independent numbers:* Wikipedia's Falcon 1 section says 350 kN SL / 400 kN vacuum (90,000 lbf), 140 kg/s (300 lb/s), 255 s SL Isp [F9, E]: all within 1.5 % of the derived values. Burn time 21,491 kg / 137.6 kg/s = **156.2 s against the observed MECO at T+157 s** (P, [F2]): 0.5 %. Stage 1 burnout acceleration 6.5 g (section 3.5) against the PUG's 6.4 g.
- **Verdict:** vacuum thrust of the Falcon 1 Merlin 1C is **405 kN (91,000 lbf), D**, with the Wikipedia 400 kN / 90,000 lbf as E agreement. The 110,000 lbf / 480 kN figure is the F9 rating and never flew on Falcon 1; the 125,000 lbf figure (Astronautix, PUG column 1) is the Falcon 1e's 1C. The remaining uncertainty is the exact Isp trend with chamber pressure, about +/- 1 %.
- **The PUG's "169 s nominal burn" and "169 s" in its example profiles do not fit this engine.** At 137.6 kg/s, 169 s needs 23,260 kg. The PUG's 21,491 kg at 169 s implies 127.2 kg/s and, at 300 s, a vacuum thrust of 374 kN (the SL thrust would be 316 kN, 71,000 lbf), not 78,000 lbf. The flight's MECO at 157 s agrees with 78,000 lbf and the PUG's own propellant. Treat 169 s as a legacy number (E; it matches Merlin 1A era profiles, U).

**Derived engine state at the Falcon 1 rating (D / E):**

| Quantity | Value | Tag | Derivation |
|---|---|---|---|
| Chamber pressure | **about 5.9 MPa (850 psi)** | E | F9 rating 6.77 MPa (E) scaled by mass flow 137.6 / 158.8 = 0.867 (c* about constant). Cross-check: c* = pc At / mdot = 6.77e6 x 0.0393 / 158.8 = 1,675 m/s, 94 to 96 % of the ideal 1,750 to 1,780 for LOX/RP-1: plausible. |
| Thrust coefficient (vacuum) | 1.80 at the F9 rating | D | 480.4 kN / (6.77 MPa x 0.0393 m2). Ideal for eps 14.5, gamma 1.2 is 1.786: the 1 % excess is the uncertainty on pc, At and "over 108,000". Use the ideal CF x 0.98 for the model: 1.75. |
| Mixture ratio (overall, loaded) | **2.15** | P/D | section 3.2. Chamber O/F a little higher (the gas generator burns fuel-rich, so the main chamber sees less fuel than the stage's tanks carry): E 2.25 to 2.35. |
| Gas generator flow | 3 to 5 % of total (E): 4 to 7 kg/s | E | typical for open-cycle LOX/RP-1 at this size; not published. |
| Turbopump power | about 1.7 MW (E; Wikipedia 1.9 MW for the 1B turbine) | E/D | RP-1 pump: 0.054 m3/s x 9 MPa / 0.60 = 0.81 MW; LOX pump 0.083 m3/s x 7.1 MPa / 0.65 = 0.90 MW. |
| Shaft speed | 20,000 to 22,000 rpm (Merlin 1A, 1B) | E | [F9]; the 1C uses a modified 1B-model pump, so about 22,000 rpm. The 36,000 rpm figure Wikipedia quotes from a 2018 interview is for the later 1D. |
| Dry mass | 468 kg | D | section 3.3 |
| Nozzle exit diameter | 0.85 m (D); the drawing shows the bell about 1.9 m long | D | above; drawing |
| Residual thrust after cutoff | chamber pressure about 10 psi (69 kPa) in the tail; about **1.2 % of full chamber pressure, so 4 to 5 kN in vacuum** | P/D | Musk [F13]: "about 10 psi" on the Flight 3 engine; thrust scales with pc: 405 kN x 10/850 = 4.8 kN (D, upper end; E). With the first stage at 6,252 kg that is 0.77 m/s2. |

**Ignition and start.** "highly reliable, redundant ignition system" (P, [F1] 2.3). The engine is lit on the pad and the vehicle held down until the engine's trends are verified, with an autonomous abort if anything is off (P, [F1] 2.3). Ground start used helium to spin the turbopump (P: the NASA EA quotes 16.5 kg of helium for "first-stage pressurization, engine spin start, and purging" [F14]). The igniter is TEA-TEB pyrophoric (E: Wikipedia says Merlin 1B onward, the Falcon family uses it and later EAs list dual-redundant TEA-TEB igniters; Falcon 1 is not named). Start and ramp times are U; the hold-down duration is U (Falcon 9's 3 s is the only analogue, E).

**Throttling.** None (E): the Falcon 1 Merlin 1C ran at one setting. PUG Figure 3-4 shows a smooth acceleration rise to burnout with no throttle step.

**Gimbal and TVC.** Pitch and yaw by hydraulic TVC whose fluid is RP-1 tapped from the high-pressure side of the pump (P, [F1] 2.3): "eliminates the separate hydraulic system" and the running-out-of-fluid failure mode. Gimbal range **U** (E: plus or minus 5 degrees, the figure later Merlins used; no source for the 1C). Gimbal axis at station 100 in (2.54 m) [F1 Fig 2-5].

**Roll control.** "a redundant gimbal actuates the exhaust gas for roll control" (P, [F1] 2.3), i.e. the gas generator exhaust duct is on a gimbal and the exhaust is vectored sideways. Authority: the exhaust thrust is about 4 to 7 kg/s at a low exhaust velocity of 1.5 to 2 km/s (E: fuel-rich GG gas, Isp 150 to 200 s) = 6 to 14 kN, acting at an arm of about 0.5 m from the axis (D, drawing): a roll torque up to 3 to 7 kN m. Roll inertia of the stage at liftoff is 0.5 x 27,743 kg x 0.84 m radius squared with the mass spread = about 9.8e3 kg m2 (D, solid-cylinder value 0.5 m r2; a thin shell would be twice that; the real value is U), so the roll angular acceleration capacity is 0.3 to 0.7 rad/s2 (E). Not published, so a calibration unknown.

### 4.2 Kestrel 2 as flown on Flight 4

| Quantity | Value | Tag | Source, or derivation |
|---|---|---|---|
| Feed | pressure-fed (helium-pressurised tanks), no pump | P | [F1] Table 2-1 |
| Injector | pintle | P | [F1] 2.3 |
| Chamber and throat cooling | ablative | E | Wikipedia [F9], citing SpaceX press kit. The PUG does not say. |
| Nozzle | radiatively cooled, high-strength niobium alloy extension; the nozzle has **stiffeners jettisoned at T+173 s** (8 s after ignition) | E (niobium, radiative); P (stiffeners jettisoned: [F2]) | [F9]; [F2] |
| Thrust, vacuum | **6,900 lbf = 30.69 kN** | P | [F1], [F2] |
| Isp, vacuum | **317 s** in the PUG; 327 s (Wikipedia infobox) or 330 s (body) from the 2007 paper | P / E | **Pick 317 s for the model start and test 324 s** (see check below) |
| Mass flow | 30.69 kN / (317 x 9.80665) = **9.87 kg/s** | D | 9.43 kg/s at 330 s |
| Nominal burn time | 418 s (PUG); the guide's 4,037 kg / 418 s = 9.66 kg/s, which implies **Isp 324 s** | P / D | [F1] Table 2-1 |
| Chamber pressure | 9.3 bar (135 psi) | E | Wikipedia infobox [F9] |
| Expansion ratio | not published; **about 50 to 55 (E)** | E | Real CF 1.82 to 1.85 needed for 317 s at pc 0.93 MPa (c* about 1,680 m/s, 95 % efficiency). That CF is the ideal vacuum value of eps 40 to 60 at gamma 1.2 (1.88 to 1.92) times 0.97. The drawing shows a bell exit diameter of about 1.1 m (D, +/- 0.1 m), which gives eps = (1.1 / 0.151)2 = 53. |
| Throat | At = 30.69 kN / (1.84 x 0.93 MPa) = 0.0179 m2, dt = **0.151 m** | D | |
| Exit | De about 1.1 m | D | drawing, with the extension out; the nozzle sits inside the interstage until stage separation |
| Mixture ratio | **2.32 (loaded, stage 2)** | P/D | section 3.2; the chamber ratio is the same, there is no gas generator |
| Dry mass | 50 kg | E | Wikipedia 52 kg (thrust-to-weight 65 = 48 kg) |
| Ignition | TEA-TEB pyrophoric, dual-redundant (E; Falcon 9 EAs say so, Astronautix says "dual redundant torch igniters" for Kestrel) | E | [F8], [F14] |
| Pitch and yaw | electro-mechanical actuator TVC (P) on the engine dome (E); range U | P / U | [F1] Table 2-1; [F9] |
| Roll and coast attitude control | cold gas thrusters (helium; see 5.4) | P | [F1] Table 2-1 |
| Restart | yes | P | [F1] Table 2-1. **Flight 4 did one restart**: 43.5 min coast, a 6.8 s burn [F7]. |
| Shutdown | "predetermined velocity" cutoff | P | [F1] Table 2-1 |
| Ignition ramp | to 6,900 lbf "ramps" (SFN) | P | the ramp time is U; E 1 to 3 s |
| Burn times on Flight 4 | first burn from T+165 to T+571 (SpaceX update) or T+579 (live timeline): **406 to 414 s**; second burn 6.8 s | P | [F2], [F7], [F10] |

**Kestrel Isp check against the flight (D).** Total burn 406 to 414 s + 6.8 s = 413 to 421 s. At 317 s and 30.69 kN the stage needs 4,078 to 4,155 kg of usable propellant, 1 to 3 % more than the PUG's 4,037 kg (itself rounded: 8,900 lb). At 327 s it needs 3,953 to 4,028 kg, which fits 4,037 kg with 0.2 to 2 % left. At the PUG's implied 324 s: 3,986 to 4,061 kg. So **324 to 327 s fits the flight best**; this is a calibration target (section 10). The residual at SECO is not published.

### 4.3 What the first-stage separation needs from the engine

See section 8.5: the Merlin's thrust tail after the shutdown command is the property the separation depends on. Flight 3: chamber pressure about 10 psi in the tail, 1.5 s command-to-separation gap, recontact. Flight 4: 5 s gap, no recontact.

## 5. Fluid systems

### 5.1 Propellant feed

| Quantity | Value | Tag | Basis |
|---|---|---|---|
| Stage 1 LOX line | from the apex of the common bulkhead down the axis through the RP-1 tank, about 4.5 m, to the engine inlet at the thrust structure | D | drawing [F1 Fig 2-5]; the catalog's `conduit.feed_tunnel` |
| Stage 1 RP-1 line | from the tank aft dome to the engine inlet (short) | D | drawing |
| Stage 1 line sizes | **U**; E: LOX 140 to 150 mm bore, RP-1 130 mm | E | LOX flow 93.9 kg/s (D: 137.6 x 2.15 / 3.15) at 5 m/s and 1,141 kg/m3 gives 0.0165 m2, 145 mm; RP-1 43.7 kg/s at 4 m/s and 815 kg/m3 gives 0.0134 m2, 131 mm. |
| Stage 2 feed | LOX from the common bulkhead apex through the RP-1 tank to the engine; RP-1 from the aft dome | D | drawing, which shows the same layout as stage 1 |
| Stage 2 line sizes | **U**; E: LOX about 50 mm, RP-1 about 40 mm | E | flows 6.9 kg/s LOX and 3.0 kg/s RP-1 (D: 9.87 x 2.32 / 3.32), at 3 m/s |
| Prevalves, main valves, filters | **U** | U | "pressure fed", pintle engine; Falcon 9 analogues only |
| Stage 1 start | the engine is started on the pad with the vehicle held down | P | [F1] 2.3 |
| Stage 1 propellant to the engine, spin start | helium (the vehicle's own COPV helium) spins the turbopump at start | P | NASA EA via SpaceX: "pressurization, engine spin start, and purging" [F14] |

### 5.2 Pressurant and tank pressures

| Quantity | Value | Tag | Source, or derivation |
|---|---|---|---|
| Pressurant | helium, "heated helium" on both stages | P | [F1] Table 2-1 |
| Vessels | composite over-wrapped, Inconel-lined, by Arde; "the same model used in Boeing's Delta IV" (the PUG) or Delta III (Wikipedia) | P (PUG) / E (Wikipedia) | [F1] 2.1.1.1; [F9]. **Pick the PUG's Delta IV wording** and note the conflict; the vessel size is unaffected. |
| Helium mass, first stage | **16.5 kg** (pressurisation, engine spin start and purging; "required for Falcon processing") | P | NASA routine-payload EA, from SpaceX [F14] |
| Helium mass, second stage | **9.8 kg** (pressurisation) | P | [F14] |
| Flow control | solenoid valves | P | [F14] |
| Regulation | "bang-bang controller for tank pressure regulation" (avionics, on the vehicle computer) | P | [F1] 2.1.1.3 |
| Number, volume, storage pressure of the COPVs | **U**. The drawing shows two spheres beside the Kestrel at the base of stage 2, a large one and a small one above it; none is visible in the stage 1 section view | U (drawing: D for stage 2) | E: stage 1 vessels hold the 16.5 kg at about 31 MPa (0.35 to 0.4 m3 total, section 3.3); stage 2, 9.8 kg at 31 MPa is 0.2 to 0.25 m3. |
| Stage 2 tank pressure | **about 13 to 15 bar absolute** | E | The helium needed to displace the load: propellant volume 3.97 m3 (2,818 kg LOX at 1,141 + 1,219 kg RP-1 at 815 kg/m3 = 2.47 + 1.50). Mass = p V M / (R T): at 13 bar and T = 250 K that is 9.9 kg; at 15 bar and 290 K, 9.9 kg. The EA's 9.8 kg therefore fixes the pressure at 13 to 15 bar for a mean helium temperature of 250 to 290 K (after the heat exchanger). Also consistent with Kestrel pc 9.3 bar plus a 25 % injector drop plus line and valve loss (D: 9.3 x 1.25 + 1.5 = 13.1 bar). |
| Stage 1 tank pressure | **about 2 to 3 bar absolute** (E) | E | Pump-fed: tank pressure only has to give the pump NPSH, and flight pressure stabilisation. The 16.5 kg of helium less about 4 to 6 kg for spin start and purges (E) leaves 10 to 12 kg; 21.3 m3 of displaced propellant at 2.5 bar and 220 K gives 11.6 kg. |
| Ullage gas heating | stage 2: the heat exchanger on the nozzle at the ablative/niobium boundary passes waste heat to the helium (titanium). Stage 1: "heated helium" (the heat source is U; E: a heat exchanger on the gas generator or turbine exhaust) | E / P | [F9] citing the Flight 3 press kit; [F1] |
| Helium use in flight | tank pressurisation, the stage 2 cold-gas thrusters, and the collision-avoidance manoeuvre | P | [F1] 2.1.1.6 |
| Loading | helium loading is slow; it delayed the first Flight 3 attempt | P | Wikipedia [F9] (citing SpaceX) |
| Tank pressure at loading and prelaunch | U | U | |
| Cryogenic cycles on the flight stage | over 190 | P | [F1] 2.3 |

### 5.3 Settling (ullage) and the restart

- The first burn: Kestrel ignites **3 s after stage separation** (Flight 4: 162 to 165 s). No settling thrust is documented. The stage is in free flight with a small relative velocity from the pushers (U), so the propellants are nearly weightless at ignition. The tanks' common-bulkhead layout with the feed outlets on the axis at the aft dome and the bulkhead apex suggests the propellants are not constrained by a PMD (none documented; the catalog's `screen.capillary_pmd` is unused for this vehicle). The first start therefore depends on the residual acceleration from the first stage's thrust tail and the pusher, which is **U**.
- The restart: "propellant accumulation before restart" is done with the helium cold-gas thrusters (E: Wikipedia from SpaceX [F9]). After a 43.5 min coast [F7] the thrusters fire to settle, then the Kestrel's second TEA-TEB igniter lights it. Coast duration, settling burn duration and thrust are U.
- Boil-off and warming over 43.5 min: the stage has no insulation documented. LOX at 13 bar stays liquid up to about 120 K (E: oxygen vapour pressure), so a 13 bar helium-pressurised LOX tank does not boil over the coast. Heat input U, E 30 to 60 W/m2 over the 17 m2 of tank skin in sun or shade.

### 5.4 Stage 2 attitude control

| Quantity | Value | Tag | Source, or derivation |
|---|---|---|---|
| Roll control (stage 2 burn) and coast attitude | cold-gas thrusters, "heated helium" ("Cold gas thrusters" in the PUG table) | P | [F1] Table 2-1, 2.1.1.6 |
| Pitch and yaw during the burn | Kestrel electro-mechanical actuator TVC | P | [F1] Table 2-1 |
| Gas | helium | P (CAM uses "heated helium pressurant and the RCS thrusters"); E (all coast control) | [F1] 2.1.1.6 |
| Thruster count | **U**; E: 8 to 12 (two pods of four or six: a three-axis cold-gas set) | E | The drawing is not detailed enough. The guide says the thrusters are "tilted forward by 20 degrees" for the collision-avoidance manoeuvre and positioned to limit impingement on the spacecraft [F1 2.1.1.6]. |
| Thrust per thruster | **U**; E: 5 to 20 N | E | Roll inertia of the stage with RatSat at SECO (about 750 kg; the tank shell carries about 200 kg at 0.84 m): I = about 200 kg m2 (E). A tangential pair of 10 N at 0.84 m gives 16.8 N m, alpha = 0.084 rad/s2 = 4.8 deg/s2, and a 20 ms pulse gives 0.1 deg/s, the PUG's stated body-rate accuracy at separation. |
| Attitude and rate accuracy at payload separation | roll +/- 2 deg, pitch and yaw +/- 0.5 deg, body rates +/- 0.1 deg/s per axis | P | [F1] 2.1.1.5 |
| Time to reach an attitude before separation | up to 15 minutes for some attitudes | P | [F1] 2.1.1.5 (implies a low-thrust, rate-limited system) |
| Collision-avoidance manoeuvre | 10 s after payload separation, with heated helium and the RCS thrusters (not performed on Flight 4: the payload did not separate) | P | [F1] 2.1.1.6 |
| Helium mass for attitude control | within the 9.8 kg of stage 2 | D | the EA gives one number for stage 2 |

### 5.5 First-stage roll control

By the turbopump (gas generator) exhaust duct on a redundant gimbal (section 4.1). Its working fluid is the same fuel-rich gas generator exhaust as the turbine's. There is no separate cold-gas roll system on the first stage (P: [F1] Table 2-1, 2.3).

---

## 6. Power, avionics, data and sensors

| Item | Value | Tag | Source |
|---|---|---|---|
| Flight computer | "ruggedized flight computer": PC/104 based, Pentium class 586 (Geode), analog and digital I/O | P | [F1] 2.1.1.3 |
| Interfaces | Ethernet to the payload on the ground and to the engine computer on the first stage in flight; "Ethernet backbone" avoids serial cable bundles | P | [F1] 2.1.1.3, 2.3 |
| Engine computer | a separate computer on the first stage; it watches engine trends during the hold-down and commands an autonomous abort | P | [F1] 2.1.1.3, 2.3 |
| IMU | an inertial measurement unit; maker, type, bias and rate are **U** | P (exists) / U | [F1] 2.1.1.3. E: a ring-laser or fibre-optic unit of tactical grade; the PUG's orbit accuracy (perigee +/- 5 km, apogee +/- 15 km, inclination +/- 0.1 deg, "until verified by actual operations") bounds the navigation error. Flight 4 hit 330.5 km against a 330 km target and 8.99 deg against 9.0 deg [F7]. |
| GPS | a GPS receiver "for navigation updates, supporting the IMU" | P | [F1] 2.1.1.3 |
| Guidance modes in flight | inertial mode from T+140 s; terminal guidance at T+529 s | P | [F2] |
| Telemetry and tracking | S-band telemetry; S-band video downlink; C-band transponder | P | [F1] 2.1.1.3. Rates, power and number of antennas U. |
| Pressure regulation | "bang-bang controller for tank pressure regulation" | P | [F1] |
| Power | "batteries and power distribution"; chemistry, voltage, capacity **U** | P / U | [F1]. The stage 2 battery lasted until at least the stage's next pass over Kwajalein one orbit after the restart (about 53 + 97 min = 150 min after liftoff; video and data were collected then [F7]); Wikipedia says mission control tracked RatSat "until the second stage's battery ran out" [F11]. So capacity is for **at least 2.5 h** (D). |
| First stage power | a separate first-stage battery and engine computer; U | U | |
| Sensors known from the flight | tank pressures, engine chamber pressure and trends, stage separation signal (microswitch or breakwire per the guide, for the payload), a "simulated separation command" at the end | P (some) | [F1], [F3] |
| Video | S-band video downlink; cameras on the stage (the webcast shows views) | P | [F1], [F2] |
| Flight termination system | **U**. Range safety at the Reagan Test Site required one; a NASA autonomous flight termination (GPS + IMU) test article flew on Demo Flight 2 (21 March 2007) [secondary, search result], not on Flight 4 | U | |
| Redundancy | "dual initiated" bolts; redundant ignition; redundant roll gimbal; computer redundancy not stated | P | [F1] |

---

## 7. Separation

### 7.1 Stage separation (first to second stage)

| Quantity | Value | Tag | Source |
|---|---|---|---|
| Release | "dual initiated separation bolts" (explosive) | P | [F1] 2.1.1.1, Table 2-1 |
| Push | "pneumatic pusher system" | P | [F1] |
| Heritage | "All components are space qualified and have flown before on other launch vehicles" | P | [F1] |
| Flight 3 verdict | "all bolts fired and the pneumatic pushers delivered the correct impulse" | P | Musk, [F13] |
| Interface | at the top of the interstage and the aft end of stage 2, station about 653 in (16.6 m), diameter 1.68 m | D | drawing |
| What stays with which | **the interstage stays with the first stage**; the Kestrel nozzle, which lies inside the interstage, slides out; stage 2 keeps the nozzle extension | D | drawing (the nozzle bell is shown inside the interstage); [F2] "nozzle stiffeners jettisoned" at T+173 s |
| Clear distance before the Kestrel nozzle exit leaves the interstage | about 2.4 m (the nozzle exit is about 96 in below the aft end of stage 2's tank) | D | drawing. Ignition 3 s after separation needs a mean relative speed of 0.8 m/s to clear it, or the engine lights partly inside the interstage (U). |
| Number of bolts, number of pushers, pusher impulse, stroke | **U** | U | |
| Separation delay after the engine shutdown command | Flight 3: 1 s by the timeline (the existing sequence 1.5 s); Flight 4: **5 s** | P | [F12], [F13], [F2] |
| Kestrel ignition after separation | Flight 3: 4 s; Flight 4: 3 s | P | [F12], [F2] (to the nearest second) |

### 7.2 Fairing

| Quantity | Value | Tag | Source |
|---|---|---|---|
| Halves | two, split along a longitudinal line | P | [F1] Fig 2-5 |
| Release and push mechanism | **U**. The PUG does not describe it. The later Falcon User's Guide describes mechanical latches released by high-pressure helium with four pneumatic pushers; that is a later vehicle | U (Falcon 1); E (pneumatic by analogy) | search result on the later Falcon guide |
| Jettison time | Flight 4: T+195 s ("about 30 s after second-stage ignition"); PUG example: 194 s at 130.8 km altitude | P | [F2], [F1] Fig 5-4 |
| Mass per half | about 72.6 kg | D | 145 kg / 2 |
| Flight 3 | "the fairing separated correctly" | P | [F13] |
| Fairing separation delta-v | **U** | U | |

### 7.3 Payload

| Quantity | Value | Tag | Source |
|---|---|---|---|
| Standard system | 38 in (0.9652 m) Marmon band, separation springs; tip-off below 1 deg/s; payload may be spun to about 6 rpm | P | [F1] 2.1.1.5 |
| Flight 4 | **no payload separation**: RatSat remained bolted to the second stage; a "simulated separation command" was sent | P | [F3], [F11] |
| Separation timing in a normal flight | "timed event referenced to the second stage burnout"; direct insertion at about 570 s | P | [F1] 2.1.1.5, 5.2.3 |

### 7.4 First stage after separation

The first stage re-enters. A parachute recovery was designed but "never demonstrated" (Wikipedia). SpaceX said before Flight 4 that the first stage would not survive reentry because there was no time to add thermal protection, with the upgrade planned for Flight 5 [F3]. The stage is not part of the Flight 4 mission test beyond separation (E: its trajectory after separation need not be matched).

---

## 8. Flight 4

### 8.1 Launch

| Quantity | Value | Tag | Source |
|---|---|---|---|
| Date and time | 28 September 2008, **23:15 UTC** (7:15 pm EDT). Kwajalein is UTC+12, so 11:15 on Monday 29 September local | P / D | [F3], [F10]; the local time is derived |
| Window | 5 hours; liftoff 15 minutes into it | P | [F10] Wikipedia Flight 4 |
| Site | Omelek Island, Reagan Test Site, Kwajalein Atoll | P | [F1] 4.4 |
| Island coordinates | 9.0479 N, 167.7430 E (9 deg 02 min 52.3 s N, 167 deg 44 min 34.8 s E) | P (island, from Wikipedia [F11]); the pad's own coordinates are U | the island is about 32,000 m2 |
| Pad elevation | **U**; the island is a coral islet a few metres above the sea. **Pick 3 m (E)** for the launch point; sea level for the geoid is within the noise | E | no source states it |
| Launch azimuth | Flying east; to reach 9.3 deg from 9.05 N the azimuth is about 88 deg (D) | D | the target 9.0 deg inclination at 9.05 N is a near due-east (azimuth about 90 deg) launch; the exact azimuth is U. A launch at latitude 9.05 with inclination 9.3 has sin(az) = cos(i)/cos(lat) = 0.98686/0.98753 = 0.99932, azimuth 87.9 or 92.1 deg. |
| Hold-down | Engine started, vehicle held down until the engine is verified, then released | P | [F1] 2.1.1.1; [F6] "hold before liftoff" |

### 8.2 Timeline (T+ in seconds; from the SpaceX webcast and update, via Spaceflight Now [F2])

| Event | T+ | Seconds | Tag | Note |
|---|---|---|---|---|
| Liftoff | 0:00 | 0 | P | Merlin 1C ramps to 78,000 lbf |
| Tower clear | 0:04 | 4 | P | |
| Mach 1 | 0:54 | 54 | P | |
| Max Q | 1:08 | 68 | P | PUG modal table uses 73.5 s as the max Q point for a nominal profile ([F1] Table 3-7) |
| Guidance to inertial mode | 2:20 | 140 | P | |
| Stage 2 tanks pressurised | 2:25 | 145 | P | |
| MECO (first-stage cutoff) | 2:37 | **157** | P | burn to propellant depletion |
| Stage separation | 2:42 | **162** | P | 5 s after MECO. On Flight 3 it was 1 s after MECO (2:38 to 2:39 [F12]); the planned gap was "1.5 s" in the sequence [F13] |
| Kestrel ignition, ramps to 6,900 lbf | 2:45 | **165** | P | 3 s after separation (Flight 3: 4 s after) |
| Passes 100 km | 2:48 | 168 | P | |
| Kestrel nozzle stiffeners jettisoned | 2:53 | 173 | P | the nozzle extension's launch restraints |
| Fairing jettison | 3:15 | **195** | P | PUG nominal profile: 194 s at 429,000 ft = 130.8 km ([F1] Fig 5-4); SFN: "about 30 s after second-stage ignition" |
| Terminal guidance | 8:49 | 529 | P | |
| Orbital velocity (7.5 km/s quoted) | 9:34 | 574 | P | SFN corrected a typo |
| SECO | 9:39 per SFN timeline; **9:31** per the post-flight orbit report | 579 or 571 | P, two values | Wikipedia and the SpaceX update say 9 min 31 s [F10]; the SFN live timeline says 9:39. Pick 9:31 (571 s) from the post-flight statement; the 8 s spread is the same size as the live webcast's clock. |
| Loss of signal at Kwajalein | 10:18 | 618 | P | |
| Coast, 43.5 minutes | | | P | [F7] Musk |
| Second burn (restart) | about 53 min | about 3,180 | D | 571 + 43.5 x 60 = 3,181 s. Burn lasted **6.8 s**, 4 s longer than needed to circularise. Most of the burn was sideways (raised perigee). |
| Payload separation | none | | P | RatSat stayed bolted to the stage; a simulated separation command was sent [F3] |

### 8.3 Orbit reached

| Quantity | Value | Tag | Source |
|---|---|---|---|
| Orbit at first cutoff (SECO) | perigee 330.5 km (cutoff altitude 330.5 km), apogee about 650 km (SpaceX: 330 x 685 km in the live report; Musk: "330 km target, 9.0 deg") | P | [F7]; SFN: 205 x 425 mi = 330 x 684 km |
| Inclination at first cutoff | 8.99 deg (target 9.0 deg) | P | [F7] |
| Final orbit, after the restart | **621 x 643 km**, inclination **9.3 deg (9.35)**, confirmed by US Space Command | P | [F7], [F10] |
| Orbit of RatSat at epoch 24 Jan 2015 | 617 x 635 km, 9.35 deg, period 97.09 min | P | [F11] (N2YO) |
| NORAD / COSPAR | 33393 / 2008-048A | P | [F11] |
| First-cutoff orbit consistency check | A burnout at 330.5 km with a 330 x 684 km orbit means the cutoff was at perigee with the flight path angle near zero | D | the stage burned to a velocity cutoff on a near horizontal path |

### 8.4 PUG nominal profile (direct insertion; the guide's example, not Flight 4)

[F1] Fig 5-4: stage 1 burnout and separation 169 s at 297,000 ft (90.5 km); stage 2 ignition 174 s at 324,000 ft (98.8 km); fairing separation 194 s at 429,000 ft (130.8 km); stage 2 burnout 552 s at 1,333,200 ft (406.4 km); payload deployment 570 s; stage 1 splashdown 1,114 s. Flight 4's MECO (157 s) is 12 s earlier than this example because the example profile is for a heavier payload and a different trajectory; the PUG says each flight profile is unique.

### 8.5 Flight 3 and what it means for the separation model

**Flight 3 (3 Aug 2008 03:34 UTC, in the window that opened 23:00 UTC on 2 Aug): what happened (P unless marked).**

- Merlin 1C (first flight of the regeneratively cooled engine) ran normally and cut off at T+158 s; the stage separated at T+159 s (1 s after, by the SFN timeline; the sequence used a 1.5 s gap [F12], [F13]); Kestrel ignition was at T+163 s (4 s after separation).
- All separation bolts fired and the pneumatic pushers "delivered the correct impulse" (Musk [F13]).
- "Residual thrust" from the Merlin pushed the first stage into the second stage "just as the second stage began to fire" [F13: Space.com]. The recontact damaged the Kestrel and the flight ended short of orbit; the first stage reached 217 km (Musk) [F13].
- Cause per Musk: the **regeneratively cooled** chamber has a longer thrust-decay transient than the ablative Merlin 1A of Flight 2. Unburned fuel remained in the cooling channels and manifold, and met a small amount of residual oxygen, producing a small thrust. "The chamber pressure was about 10 psi, which barely showed on the ground test stand (ambient 14.5 psi); in vacuum it was enough to recontact" [F13]. SpaceX had allowed for a transient and "did not expect it to last that long".
- The pneumatic pusher is "weak" and needs the rocket coasting (Phil Plait's relay of SpaceX [F15]); the still-thrusting first stage overtook the second stage.

**What changed for Flight 4 (P):**

1. The gap between the engine shutdown command and separation went from 1 to 1.5 s to **5 s** [F2], [F13]. That was the only deliberate change: "no technology upgrades were made between Flights 3 and 4", although slosh baffles and control-logic improvements for the Flight 2 slosh problem were already in place [F13].
2. Kestrel ignition after separation was 3 s (4 s on Flight 3), to the nearest second [F2], [F12].
3. Ground repair of the stage 1 baffle after an air-transport incident, a LOX line replaced on stage 2 on 23 Sept; both are not flight-design changes [F10].

**What the model must contain so the pair of flights comes out right (D / E, flagged):**

- **A shutdown tail on the engine that depends on the regen jacket.** Per the spec's engine boundary (craft-data-model 7.7) the jacket is on the fluid and thermal networks and the chamber table supplies "start and shutdown transients". The tail on Flight 3 is the RP-1 left in the jacket and manifold burning with trapped LOX. Size: chamber pressure about 10 psi (69 kPa) in the tail, which at the Falcon 1 rating (pc about 5.9 MPa) is 1.2 % of full chamber pressure, or **4.8 kN in vacuum (D)**; the first stage at 6,252 kg then accelerates at 0.77 m/s2 (D). Duration: **U**; it must fall near zero within 5 s and still be real at 1.5 to 4 s.
- **Impulse bounds (E).** If the jacket and manifold hold 4 to 8 kg of RP-1 (U: a guess from the chamber and nozzle's regenerative channel volume, 5 to 10 L), burning at an effective Isp of about 200 s gives 8 to 16 kN s, which acts on 6.25 t as 1.3 to 2.6 m/s of stage 1 velocity. That is the scale of a pneumatic pusher's relative velocity (a weak one is 0.5 to 1.5 m/s, E). The failure is exactly the case where the tail's Delta-v exceeds the pusher's.
- **A pusher with a real stroke and impulse** (the spec's 5.4: stored gas energy sets the separation velocity). The relative velocity v_p and the tail a(t) must satisfy: recontact within about 4 s of separation for a gap of 1 to 1.5 s, and no recontact for 5 s. With a constant tail of 0.77 m/s2 a recontact at 4 s implies v_p of about 1.5 m/s; a decaying tail needs a smaller v_p. These two are the test pair for the model's free parameters (tail duration, v_p); their values are **not published**.
- **The 5 s gap is an input** (a scripted sequence: shutdown command, +5 s separation, +3 s Kestrel ignition), not an output. The Flight 3 sequence is a second scenario for the same vehicle with the gap changed to 1.0 to 1.5 s and the Kestrel ignition at +4 s: the sim should recontact.
- **Plume/geometry:** the Kestrel nozzle exit is about 2.4 m inside the interstage at separation (7.1), so the stage must translate before the engine lights, or the model must handle ignition in a partly enclosed bay.

### 8.6 First burn and the restart: what the numbers say

- Mass at ignition 4,891 kg; flow 9.87 kg/s at 317 s; fairing off at T+195; burn of 406 s (to T+571) uses 4,007 kg at 317 s (3,885 kg at 327 s). Delta-v of the burn (D): 5.78 km/s at 317 s, 5.96 km/s at 327 s. Stage 1's rocket-equation delta-v: 280 s average Isp x ln(27,743 / 6,252) = 4.09 km/s (D). Total 9.9 to 10.0 km/s against 7.35 km/s (earth-relative) for the orbit speed at perigee 330 km plus losses of 1.7 to 2.5 km/s (gravity at T/W 1.27, the low T/W of stage 2 at 0.64 g, drag): plausible, to be closed by the trajectory sim (E).
- **The restart does not close with full thrust for 6.8 s.** Musk: restart after a 43.5 min coast, burn 6.8 s, "4 s longer than needed to circularise" [F7]. At 30.69 kN on about 740 kg, 6.8 s gives 290 m/s (D). The change from a 330 x about 650 km orbit to 621 x 643 km with 0.3 deg of plane change needs about 80 m/s in-plane plus about 40 m/s of plane change (D: circular-orbit speed at 650 km 7.53 km/s; apogee speed 7.44 km/s; Delta-i of 0.31 deg x 7.5 km/s), i.e. about 2.8 s of full thrust (the "needed" time Musk implies). So either the extra 4 s were at much lower thrust (start and shutdown ramps of a restart from low tank pressure or ignition transients), or the 6.8 s includes a ramp. **This is a calibration target (section 10): the model's restart transient must deliver 90 to 120 m/s, not 290 m/s, in a burn commanded for 6.8 s.** The apogee after the restart (643 km) is lower than before it (650 to 685), so the manoeuvre was not a pure prograde burn at apogee. Treat the restart's thrust history as U.
- The first-burn orbit is quoted three ways: 330 x 650 km (Wikipedia, Musk-era), 330 x 684 km (SFN: 205 x 425 mi), and 500 x 700 km at 9.2 deg (SpaceX's first release, "preliminary"). Use **330.5 km at cutoff** (Musk) and apogee 650 to 685 km.

---

## 9. Mapping onto the new model

Types are from [type-catalog.md](../design/foundation/research/type-catalog.md); the rules are from [craft-data-model.md](../technical/craft-data-model.md) 2 to 6 (a part has one exterior and mount surface; one pressure-vessel structure is one part and may hold several fluid volumes; a COPV is a component; decoupling is a component; a gimbal is a mount-surface kind with an actuator component).

### 9.1 Parts (the tree, bottom to top)

| # | Part (catalog type) | Count | Notes and size parameters | Components inside it (catalog id, or MISSING) |
|---|---|---|---|---|
| 1 | `engine.liquid_bipropellant`, Merlin 1C | 1 | cycle: gas generator; pc 5.9 MPa (E); O/F 2.15 loaded; eps 14.5; thrust 347 kN SL / 405 kN vac; gimbal-kind mount at station 100 in | `pump.turbopump_assembly` (MISSING parameter: one shaft, two pumps of different flow, one turbine); `injector.element_pattern` (pintle: pattern param); `valve.poppet` or `valve.ball` x2 (main valves); `igniter.hypergolic_slug` (TEA-TEB, E, dual); regen jacket (simulated on the networks per 7.7, not a component); **gas generator MISSING**; **turbine exhaust duct with roll gimbal MISSING**; **propellant-fed hydraulic tap MISSING**; `hydraulic_actuator` x2 (pitch, yaw; fluid is RP-1 from the pump); `valve.solenoid` x? (helium spin start valve); **helium spin-start supply MISSING** |
| 2 | `structure.thrust_structure`, stage 1 | 1 | four-leg truss, aft ring, launch mount ring at the tank aft end | `hydraulic_actuator` (could live here per the catalog: "hosting parts"), `strut`, the gimbal mount surface |
| 3 | `tank.cylindrical`, stage 1 (LOX + RP-1, common bulkhead) | 1 | diameter 1.680 m, 10.3 m long incl. domes; wall 2 to 3 mm 2219 (E); two fluid volumes 12.86 + 8.37 m3 (D); LOX over RP-1 | `conduit.feed_tunnel` (LOX, through the RP-1 volume); `vessel.copv` x N (He, Inconel liner, Arde; count U; hosted inside the tank per 18); `baffle.antislosh` (P: slosh baffles exist); `valve.solenoid` (pressurisation); `diffuser.pressurant`; `pressure_transducer`; `valve.relief_pressure`; `line.tube_rigid` (trivial, no node) |
| 4 | `structure.interstage` | 1 | 1.68 m diameter, 3.2 m, aluminium; stays with stage 1 | `separation_bolt.pyrotechnic` (dual-initiated, count U); **pneumatic pusher MISSING** with its gas bottle (`vessel.copv` + `valve.solenoid`) |
| 5 | `tank.cylindrical`, stage 2 (LOX + RP-1, common bulkhead) | 1 | 1.68 m, 2.3 m long; walls 3 to 5 mm Al-Li (E); volumes 2.47 + 1.50 m3 (D from the pick) | `conduit.feed_tunnel`; `vessel.copv` x 2 (spheres by the engine; helium 9.8 kg total); `heat_exchanger.plate` or `.shell_tube` (titanium helium heater at the nozzle: lives on the engine part); `pressure_transducer`; `valve.solenoid`; `valve.relief_pressure` |
| 6 | `engine.liquid_bipropellant`, Kestrel 2 | 1 | cycle: pressure-fed; pc 0.93 MPa (E); O/F 2.32; eps about 53 (E); vac thrust 30.69 kN; Isp 317 to 327 s; restart count > 1; mounted on the tank aft dome, nozzle hanging into the interstage | `valve.poppet` x2; `igniter.hypergolic_slug` (TEA-TEB, count limits restarts); `injector.element_pattern` (pintle); `electromechanical_actuator` x2 (TVC); **ablative chamber liner MISSING**; **radiatively cooled niobium nozzle extension MISSING**, with a **jettisonable stiffener ring MISSING** (jettison at T+173 s); helium heat exchanger (`heat_exchanger.shell_tube` or plate) |
| 7 | `thruster.rcs_cold_gas` (stage 2 attitude and roll) | 8 to 12 (U) | helium; 5 to 20 N (E); tilted 20 deg forward for the avoidance manoeuvre | `valve.solenoid` |
| 8 | `structure.equipment_bay` (avionics bay on stage 2's forward skirt) | 1 | at stations about 745 to 756 | `avionics.flight_computer_unit` (PC/104 Geode, one or two), `avionics.power_distribution_unit`, `avionics.sensor_interface_unit`, `avionics.subsystem_controller` (the bang-bang pressure controller and the stage sequencer), `data_bus_node` (**Ethernet protocol MISSING from the list 1553 / SpaceWire / CAN**), `battery.cell_pack` + `battery.management_unit` (chemistry U), **flight termination unit MISSING**, plus the engine computer (stage 1 side, same type in the thrust structure area) |
| 9 | `gnc.imu_inertial` (part, per the catalog) and `gnc.gnss_receiver` (part) | 1 + 1 | in the avionics bay | `gyroscope_element`, `accelerometer_element`; `rf_frontend_card` |
| 10 | `comms.transponder_unit` x3 (S-band telemetry, S-band video downlink, C-band tracking) and `comms.antenna_omni_patch` | 3 + antennas | | `software_defined_radio_card` is not applicable (fixed analogue radios): U |
| 11 | `instrument.imaging_camera` (stage video) | U | | |
| 12 | `structure.payload_adapter` | 1 | 38 in Marmon band as standard; 0.3 m high cone with lattice | `clamp_band.marman`, `spring.preload_or_release` (separation springs); on Flight 4 the band was not fired, the payload stayed attached |
| 13 | RatSat payload | 1 | 165 kg, hexagonal prism 1.5 m long, aluminium | **mass-simulator / ballast payload type MISSING** (catalog payload family has instruments only) |
| 14 | `structure.fairing_half` | 2 | 72.6 kg each, 1.524 m diameter, 3.441 m long, biconic, aluminium skin and stringer | `separation_bolt.pyrotechnic` or **pneumatic latch MISSING** (U which); **pneumatic pusher MISSING**; `acoustic_blanket` (5 cm); the 0.2 m access door (trivial) |
| 15 | `recovery.parachute_canister` (stage 1 recovery kit) | 0 or 1 (U whether it flew) | drogue plus main (P, designed; Airborne Systems / Irvin) | `recovery.drogue_mortar`; `pyro_cutter.cable` |
| 16 | `gse.transporter_erector_interface`, `gse.umbilical_connector_plate`, `gse.fill_drain_panel`, `gse.ground_power_interface` | 1 each | hold-down: the vehicle is held after ignition, released when the engine is verified | `hold_down_release`, `load_cell` |

Groups (ruling 34): "Stage 1" (parts 1 to 4, 16, 15), "Stage 2" (5 to 13), "Fairing" (14), "Payload" (13), "Upper composite" (stage 2 + fairing + payload). Mass calibration targets on the groups (ruling 38): stage 1 dry 1,361 kg, stage 2 dry 544 kg, fairing 145 kg, payload 165 kg; propellant loads on the tanks.

### 9.2 Types the catalog is missing (complete list for this vehicle)

1. **Gas generator** as an engine component (fuel-rich gas generator, its injector and exhaust duct), for the open-cycle turbopump.
2. **A turbopump assembly with two pumps on one shaft** (the catalog's `pump.turbopump_assembly` has one flow / head pair). Parameters: LOX flow and head, RP-1 flow and head, one shaft speed and turbine power.
3. **A vectored turbine exhaust duct** with its own gimbal (roll control) and the redundant actuator.
4. **A propellant-powered hydraulic supply**: an RP-1 tap from the pump discharge into an open (non-recirculating) actuator circuit, with the propellant consumed by the actuators. The catalog has `accumulator.hydraulic` and `hydraulic_actuator` but no tap or open circuit, and the fluid network must let the actuators draw from the engine's fuel line.
5. **A pneumatic pusher** (separation push component), and the **pneumatic latch** for the fairing: the spec (5.4) names them, the catalog has springs and pyro only.
6. **A helium spin-start supply** for the turbopump (ground and vehicle gas into the turbine for the start), with its valve and a purge path.
7. **Ablative chamber liner** and **radiative niobium nozzle extension**, with a **jettisonable nozzle stiffener ring**, as engine components (the catalog has `thermal.heatshield_ablative` and `nozzle_throat_insert` for solid motors only).
8. **A pyrophoric starter cartridge** (TEA-TEB), with a count that limits restarts. `igniter.hypergolic_slug` is close; its "slug volume" parameter covers it but the restart count and the dual redundancy need parameters.
9. **A flight termination unit** (safe-and-arm, command receiver, destruct charge, dual redundant). Absent from avionics, comms and pyro.
10. **A mass-simulator payload** (ballast with an envelope and a mass; no instruments).
11. **Ethernet** as a data-bus protocol (the catalog lists 1553, SpaceWire, CAN).
12. **A helium heat exchanger on the engine** feeding the tank pressurisation (the catalog's heat exchangers are for power conversion and reactor loops; an engine-wall pressurant heater is a different thermal path). Fits `heat_exchanger.shell_tube` if the engine boundary lets its hot side be the wall.
13. **A tank pressure regulation loop of the bang-bang kind** (a controller closing solenoids on a pressure transducer). `avionics.subsystem_controller` and `valve.solenoid` cover the parts; the logic is a behaviour model that is not listed.
14. **A stage-separation sequencer** (timed commands: MECO, separation, ignition) is software; the catalog lists computers but not the flight software or sequencer as a node.
15. **Hold-down release with a verify-then-release logic** (`hold_down_release` exists as a component; the abort logic is behaviour).

---

## 10. Calibration targets for D134

D134's order is derived over published, with one stated free parameter per mismatch (craft-data-model 9). The table says which published number calibrates which derived one, and what the free parameter is.

| # | Published target (tag) | Derived by the model from | Free parameter and what it gives up |
|---|---|---|---|
| C1 | Stage 1 dry 1,361 kg (P) | engine + walls + frames + COPV + recovery kit + avionics share (3.3: 1,278 kg) | unmodelled mass 83 kg. Gives up nothing; reported. |
| C2 | Stage 2 dry 544 kg (P) | 3.4: 467 kg | unmodelled mass 77 kg |
| C3 | Fairing 145 kg (P) | skin and stringer area x areal density (13.9 kg/m2) | stringer/frame density |
| C4 | Liftoff mass 27,743 kg (D from P); 27,670 / 28,000 / 27,200 (E) | sum of parts | none, check only: within 2 % |
| C5 | Liftoff thrust 347 kN SL (P) | Merlin 1C table at pc about 5.9 MPa, eps 14.5, ambient 101.3 kPa | pc (E) |
| C6 | Vacuum Isp 300 s (P) | the chamber table (CEA with real efficiencies) | c* efficiency (about 0.94) |
| C7 | Vacuum thrust 405 kN, mass flow 137.6 kg/s (D from P: 3.1, 4.1) | the same table | none, check |
| C8 | **MECO at T+157 s** (P) | usable propellant 21,491 kg / flow 137.6 kg/s = 156.2 s, plus start ramp and shutdown | residual propellant at cutoff (U) and the start ramp: 0.8 s of margin |
| C9 | Stage 1 burnout acceleration 6.4 +/- 1.25 g (P) and 6.5 g (D) | final mass 6,252 kg | none |
| C10 | Stage separation at MECO + 5 s, Kestrel ignition at separation + 3 s (P) | scripted sequence | inputs, not outputs |
| C11 | Fairing jettison T+195 s (P) | scripted at stage 2 ignition + 30 s | input |
| C12 | Kestrel 30.69 kN vacuum, Isp 317 s (P) vs 324 s (D from the PUG's 418 s) vs 327 s (E) | engine table | **Isp (3 values)**: the burn time target C13 picks it |
| C13 | Kestrel first burn 406 to 414 s, SECO at T+571 to T+579 s (P) | usable 4,037 kg / 9.87 kg/s = 409 s at 317 s | Isp 317 to 327 s; stage 2 propellant load 3,594 (EA) to 4,037 (PUG) kg: PUG chosen because the burn is 406+ s |
| C14 | First-burn orbit: perigee altitude 330.5 km, apogee 650 to 685 km, inclination 8.99 deg (P) | the whole ascent | pitch program (U), launch azimuth (U), Cd(M) |
| C15 | 100 km passed at T+168 s (P), Mach 1 at T+54 s, max Q at T+68 s, 7.5 km/s at T+574 s (P) | the same | same |
| C16 | Second burn after 43.5 min, 6.8 s, ending in 621 x 643 km at 9.3 deg (P) | restart model: ignition, ramp, thrust history | **restart thrust history** (U): the full-thrust 6.8 s gives 290 m/s, 3x too much (8.6) |
| C17 | PUG nominal timeline: altitude 90.5 km at 169 s, 98.8 km at 174 s, 130.8 km at fairing separation 194 s (P, an example, not Flight 4) | | loose check only |
| C18 | Separation pair: Flight 3 recontact with gap 1 to 1.5 s; Flight 4 clean at 5 s (P) | engine shutdown tail on the jacket, pusher impulse | tail duration and pusher v_p (U): a calibration pair, not a free fit |
| C19 | Helium: 16.5 kg stage 1, 9.8 kg stage 2 (P) | tank volumes, pressures and temperatures (5.2) | tank pressures (stage 2 at 13 to 15 bar) |
| C20 | Stage 2 burnout acceleration, example: 3.4 g (D, by eye from the PUG figure) | 30.69 kN / final mass | payload mass in the example (about 350 kg), so a check of the figure's own payload, not Flight 4 |

### 10.1 Proposed pass criteria for the mission test

The reasons are in the right column. Times are T+ seconds after the hold-down release.

| Check | Pass band | Reason |
|---|---|---|
| Liftoff mass | 27,743 kg +/- 1 % | sums of P masses; independent totals differ by 0.3 to 2.4 % |
| Liftoff thrust-to-weight | 1.275 +/- 0.03 | the thrust is P, the mass is D |
| Mach 1 | 54 s +/- 4 | reported to the nearest second; trajectory shape U |
| Max Q | 68 s +/- 5 | same |
| MECO | 157 s +/- 3 | the PUG's 169 s is a different example; SpaceX reports whole seconds; 1 % propellant is 1.6 s |
| Separation | MECO + 5 s (scripted) exactly | input |
| 100 km altitude | 168 s +/- 6 | rounded time; one of the few altitude anchors |
| Kestrel ignition | separation + 3 s (scripted) | input |
| Fairing jettison | 195 s +/- 3 | input from the flight; the altitude at that time should be 125 to 140 km (PUG example 130.8 km) |
| First-burn SECO | 571 s +/- 10 | two sources 571 and 579 s |
| Perigee altitude at SECO | 330.5 km +/- 15 km | SpaceX's own accuracy figure for an unverified vehicle is +/- 5 km perigee and +/- 15 km apogee ([F1] 2.1.1.7); Flight 4 reached within 0.5 km; allow the model 3 times that |
| Apogee altitude at SECO | 650 to 685 km, +/- 30 km | the sources disagree (650, 684) |
| Inclination at SECO | 8.99 deg +/- 0.15 deg | PUG +/- 0.1 deg |
| Restart | ignition after a 43.5 min coast (+/- 1 min), second burn commanded 6.8 s | P |
| Final orbit | 621 x 643 km +/- 20 km each, 9.3 deg +/- 0.15 deg | the model's restart thrust history is U; the final orbit is the end of a flight whose perigee is raised by 290 km |
| Payload | RatSat remains attached; no separation event | P |
| Flight 3 variant (negative test) | gap 1.5 s: recontact | the flight failed; gap 5 s: clear |
| Helium, total | 16.5 kg stage 1, 9.8 kg stage 2, +/- 10 % | P (via NASA EA); the model's tank pressures decide it |
| Energy and mass closure | stage dry plus propellant plus payload sums to the P total | D134's order |

---

### 10.2 The build from the catalogue: derived against published (PARTS-3, 2026-12-07)

**Status: skeleton (it builds; it does not fly yet).** `data/craft_model/craft/falcon1-flight4.ron` builds Flight 4 from the generic catalogue like a player (D137): eleven parts, each a design (`data/craft_model/designs/f1-*.ron`, `ratsat-165kg`, `fc-pc104`, `battery-ves16-8s4p`) that sets the designers' choices from this sheet on a generic type; every mass is the types' law (`cargo run -p sim --example parts_report -- falcon1-flight4`). The groups carry the guide's masses as calibration targets whose free parameter is "unmodelled mass": the residual stands in the log and the build keeps its own masses (not forced, D137). Test: `craft_model::catalogue::tests::falcon1_flight4_from_the_catalogue`. Numbers measured 2026-12-07 (PARTS-3) and re-derived 2026-12-08 (PARTS-4) from that build.

| Group | Derived (kg), PARTS-3 | Derived (kg), PARTS-4 | Published (kg, P) | Residual now |
|---|---|---|---|---|
| Stage 1 dry (with interstage) | 901.7 | 888.8 | 1,360.8 | 472.0 (35 %) |
| Stage 2 dry (with adapter) | 304.1 | 279.8 | 544.3 | 264.5 (49 %) |
| Fairing | 45.9 | 66.8 | 145.1 | 78.3 (54 %) |
| RatSat | 165.0 | 165.0 | 165.0 | 0 |
| Propellant held at the fills | 21,534 + 4,062 | the same | 21,491 + 4,037 (usable) | the tanks hold the loads at 97.5 / 94 % and 97 % |
| Lift-off | 27,013 | 26,996 | 27,743 (D) | 747 (2.7 %) |

**What PARTS-4 changed (each a law or a data set, D138):** the COPVs are filament-wound by netting on the fibre's strength (part-laws 3.1: stage 1's two bottles 95.2 → 55.7 kg, stage 2's 68.2 → 40.5 kg); the regenerative channels are sized from the coolant's velocity and aspect so the Merlin's throat holds 996 K (part-laws 4.11: its channels 6.3 mm deep, the jacket's structure 19 kg heavier); the Merlin has its jacket's inlet and outlet rings and its pump discharge ducts (4.12: 7.4 kg); the Kestrel's two electromechanical actuators come from the flown-actuator fit (4.7: 0.23 → 3.2 kg); the fairing is skin and stringer with its 5 cm blanket (2.3: 45.9 → 66.8 kg). Net: stage 1 −13 kg (bottles −40, Merlin +27), stage 2 −24 kg (bottles −28, actuators +3, a C-band transponder +0.4), fairing +21 kg. The bottles moved the other way from the residual: the laminate was the wrong law, not a hidden gap.
| Nozzle exit to fairing tip | 21.60 m | 22.0 m (D, drawing) | 0.4 m: the fairing stands on the adapter's base, 0.3 m below the real separation plane |

**Why, item by item** (derived; this sheet's budget of 3.3-3.4, E; the reason):

| Item | Derived | Budget (E) | Why they differ |
|---|---|---|---|
| Merlin 1C | 326.0 (PARTS-3: 299.3) | 468 (D) | Turbopump 134.7 by the 1955-1973 fit at 1.6 MW (twice Wikipedia's 68 kg, E: the fit's machines are older; the field level should move it). Thrust chamber 157.5, of it the regenerative nozzle 117.1 (jacket hoop at 1.5 Pc over channels 6.3 mm deep: 4.11). Jacket rings 4.6 and discharge ducts 2.8 (4.12, gauge-bound). Missing, not hidden: the rings' and ducts' flanges and castings, the hydraulic supply, brackets. The TVC actuators (0.2 kg each) and the gimbal block (1.5 kg) are static-strength floors (part-laws 4.7-4.8): no hydraulic actuator data set was found (part-laws 5). |
| Tank walls, domes, bulkhead, frames | 374.8 | 430 | The barrel sits at the designer's 2 mm handling gauge everywhere; the real "graduated" skin thickens aft where the bending is (2.1). One design load for the whole barrel. |
| Helium bottles, stage 1 | 55.7 (PARTS-3: 95.2) | 40 | 0.4 m³ at 31 MPa, filament-wound T700 by netting over a 0.8 mm Inconel liner (part-laws 3.1); the liner is 22 kg of it (the designer's thickness, E). |
| Lines, stage 1 | 16.2 | 40 | Line walls only: no fill, drain, vent, bleed or pressurisation lines. |
| Interstage | 72.6 | 85 | Close: Z stringers at the gauge, seven frames. |
| Thrust structure | 37.3 | 65 | A shell (and its two frames) for the real four-leg truss; no launch-mount ring or engine fittings. The part's 45.3 kg also holds the bay's battery, distribution unit and feed lines (counted in their rows). |
| Avionics and power, stage 1 | 6.2 | 50 | The data sets are 2024 small-spacecraft units (GNSS, radios, power units), not 2008 launcher boxes; only the power harness to the engine; no signal, sensor or pyro harness; no flight termination. |
| Recovery kit | 0 | 80 (U whether flown) | No parachute type in the catalogue yet. |
| Separation, stage joint | 6.7 | 20 | The bolts' stated 2.4 kg and four springs standing in for the pneumatic pushers (no pusher gas or bottle). |
| Kestrel 2 | 40.8 (PARTS-3: 37.8) | 50 | Niobium extension 17.2, ablative chamber and case 12.2, injector 1.7; its two electromechanical actuators 1.6 kg each by the flown-actuator fit (4.7; 2 kN, extrapolated below the data's 3.3 kN); missing the helium heat exchanger and manifolds; the gimbal a floor. |
| Tank, stage 2 | 144.8 | 185 | Pressure governs at 2.81 mm (1.4 MPa, 1.4); the machined integral flanges and ports (2.2) are not modelled. |
| Helium bottles, stage 2 | 40.5 (PARTS-3: 68.2) | 30 | As stage 1. |
| Cold-gas RCS | 12.1 | 12 | Close (its own 50 L helium bottle: the real stage shares its pressurant, which the catalogue cannot route across the tank yet). |
| Avionics bay contents | 12.0 | 70 | As stage 1 (one more battery in the engine bay for the Kestrel's actuators and controller); no cameras or signal harness; its C-band tracking transponder is now a `radio.c_band` by the three-unit set (0.39 kg, PARTS-4). |
| Adapter and bay structure | 11.7 | 55 | A 1.2 mm cone at the gauge; the drawing's avionics bay, isogrid cone, equipment plates and brackets are not modelled. |
| Stage 2 aft skirt | 12.8 | (in the 55) | A buckling-sized cylinder. |
| Fairing | 66.8 (PARTS-3: 45.9) | 145 (P) | Now skin and stringer as the real one (2.3): a 1.2 mm 7075 skin at its gauge (the 50 kN max-q load needs 0.3 mm of stringers smeared), eight half frames, the 5 cm blanket (6.3 kg the pair): 4.4 kg/m² over 14.0 m² (the ogive's area; the real biconic's 10.4 m²) against the real 13.9 kg/m². Missing: the separation rails and their pneumatic system, the frames' real section (sized here by Shanley's floor), the access door, the nose cap, the base ring. |

**What would close it, in order of mass** (each a law, a type or a data set, never an allowance, D138): launcher-era avionics data (both stages, about 100 kg: the public sets are 2024 small-spacecraft boxes; a launcher's flight termination, telemetry encoders and C-band transponder are not tabulated) and the signal harness by routing (session 3); the equipment bays (decks: the `plate.flat` type exists, sized by its thickness only) and the thrust truss (about 70 kg); the fairing's separation system and real frames (about 70 kg); a hydraulic TVC actuator data set (the Merlin's two actuators are 0.2 kg floors; flown units weigh tens of kg at 15 kN); the recovery kit if it flew (80 kg, U; the `parachute.canopy` type now exists). Done by PARTS-4: the overwrap's fibre strength, the skin-and-stringer fairing and blanket, the jacket's rings and ducts, the electromechanical actuators' data set.

## 11. Gaps, ranked by how much they would move the flight

1. **Usable vs residual propellant at each cutoff** (U). It sets MECO and SECO times and the orbit directly: 1 % of stage 2 propellant is 40 kg and 3 s of burn, or 40 to 50 m/s. The PUG says "usable", the NASA EA gives different stage 2 loads (3,594 vs 4,037 kg: 12 %, about 0.7 km/s on stage 2's mass ratio), and the flight's 406 to 414 s burn favours the PUG's figure. A pre-flight propellant load figure for Flight 4 itself is not public.
2. **Kestrel Isp** (317 s in the PUG, 324 s implied by the PUG's own burn time, 327 to 330 s in the papers cited on Wikipedia). 3 % is about 170 m/s of delta-v. The 2007 SSC07-III-6 paper and the 2008 IAC paper would settle it; both were blocked from download (403).
3. **Ascent trajectory shape** (pitch program, launch azimuth, drag). Only a handful of anchors are published for Flight 4 (Mach 1 at 54 s, max Q at 68 s, 100 km at 168 s, 7.5 km/s at 574 s, cutoff altitude 330.5 km). The pad azimuth is U (about 88 or 92 deg from the inclination, D). The drag coefficient of the Falcon 1 as a function of Mach is not published (E from geometry: a 1.68 m cylinder, a biconic fairing step from 1.52 to 1.68 m diameter). A recorded flight telemetry plot (the webcast's tickers) would be the next source; not transcribed anywhere found.
4. **The restart's thrust history** (6.8 s burn that delivered about a third of the delta-v of a full-thrust burn). Unresolved inconsistency (8.6); U what the stage did: start ramp, tank pressure after 43.5 min, settling. Moves the final orbit by hundreds of km.
5. **Merlin 1C start, hold-down time and shutdown profile**: the ramp to 78,000 lbf, hold-down duration, shutdown tail shape (10 psi in the tail is known for Flight 3, but not its duration). Moves MECO by about 1 s and the separation test outcome entirely.
6. **Pusher impulse and the exact separation hardware** (bolt count, pusher stroke and gas supply). Decides the Flight 3 recontact reproduction.
7. **Chamber pressure and thermal data of both engines** (published 6.77 MPa is for the higher F9 rating and Kestrel's 0.93 MPa is Wikipedia only). Affects engine-table build, not the flight if thrust and Isp are right.
8. **Tank pressures, COPV sizes and storage pressure**, the stage 1 helium heater. Affects dry mass and tank wall sizing (3.3, 3.4) and the pressurant budget, not the trajectory.
9. **RCS thruster count, thrust and gas flow**; roll gimbal authority on stage 1; gimbal limits and rates for both engines. Affects control margins and attitude behaviour; at the level of the flight's events it is second order, but the roll programme of stage 1 is U.
10. **Batteries, avionics power, telemetry rates, FTS**. No effect on the trajectory; the battery lifetime is bounded at least 2.5 h by the tracking.
11. **Fairing separation mechanism and stage 1 recovery kit fit**. Dry mass 60 to 100 kg for the kit (U whether it flew).
12. **Materials and thicknesses** (alloys not named for stage 1; the stage 2 alloy conflicts between the PUG and Wikipedia). Affects the structure's strength margins and the dry-mass split.
13. **Engine mass and CG**: Merlin 1C mass (468 kg D from T/W; 630 kg uncited), the CG of each stage (U). Affects rotational dynamics and the load path; the PUG limits its payload CG offset by charts (figures 3-1, 3-2).

### Open questions for the design session (for the lead)

- Pick the stage 2 usable load: the PUG's 4,037 kg (flight-consistent) over the NASA EA's 3,594 kg?
- Treat the restart as a calibration target with a free "restart thrust factor", or investigate why 6.8 s gives so little delta-v?
- Is the Flight 3 recontact a mission test case (the gap input changed) or an engine test (the table must include the shutdown tail)?
- D134 amendment: Falcon 1 Flight 4 with first-class P sources from the PUG; Electron remains a cross-check.

---

## Sources

- **[F1]** SpaceX, *Falcon 1 Launch Vehicle Payload User's Guide*, Rev 7, D000973, May 2008 (georing.biz copy, pulled and parsed with pdftotext; Fig 2-5 read as an image). Primary.
- **[F2]** Spaceflight Now, Falcon 1 Flight 4 timeline, spaceflightnow.com/falcon/004/080927timeline.html (data from SpaceX).
- **[F3]** Spaceflight Now, Flight 4 mission status, spaceflightnow.com/falcon/004/index.html.
- **[F4]** SatNews, "SpaceX Falcon 1 Flight 4 still flying", 30 Sep 2008 (SpaceX release).
- **[F5]** SpaceX announcement 15 Nov 2007 of Merlin 1C completion, as republished by AZoM (azom.com/news.aspx?newsID=10499) and DefenceTalk.
- **[F6]** same as [F4] for "hold before liftoff", Merlin 1C regenerative cooling.
- **[F7]** SatNews, "SpaceX Falcon 1 Flight 4 fabulous still", 9 Oct 2008 (Musk's update).
- **[F8]** Astronautix, Falcon 1 (secondary).
- **[F9]** Wikipedia, Falcon 1, SpaceX Merlin, SpaceX Kestrel (secondary; they cite Bjelde, Vozoff, Shotwell SSC07-III-6 and SpaceX press kits).
- **[F10]** Wikipedia, Falcon 1 Flight 4.
- **[F11]** Wikipedia, Omelek Island; RatSat.
- **[F12]** Spaceflight Now, Flight 3 timeline, spaceflightnow.com/falcon/003/timeline.html.
- **[F13]** Space.com, "SpaceX Traces Third Rocket Failure to Timing Error", 6 Aug 2008; and SatNews, "SpaceX: Elon Musk on the record, timing is everything", 8 Aug 2008 (Musk's Flight 3 statement: 10 psi tail, 217 km, bolts and pushers worked, baffles). Both cited as [F13].
- **[F14]** NASA, *Final Environmental Assessment for Launch of NASA Routine Payloads on Expendable Launch Vehicles*, 2011 (nasa.gov/wp-content/uploads/2024/01/routine-payloads-ea.pdf), Falcon 1/1e section 2.2.1.2 and Table 2-2, "Source: SpaceX 2011". Propellant loads and helium masses. Secondary (SpaceX data, quoted by NASA); the second stage loads disagree with the PUG.
- **[F15]** Discover Magazine / Bad Astronomy (Phil Plait), "Falcon doom found: a whisper of thrust" (the Flight 3 cause as relayed from SpaceX).
