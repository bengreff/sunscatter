# Interview 2026-12-07: the whole simulation, procedural parts, and the week

*For the owner's design session on the evening of 2026-12-07. Read [overview.md](../overview.md) first (the whole game on one page), then [week-2026-12-07.md](week-2026-12-07.md) (the plan these answers settle).*

**How to answer:** by number, in shorthand ("1 yes, 5 b, 9 no: thickness is chosen"). Every question has a default; silence means the default stands. **★ marks the 26 questions whose answers change this week's work**; the rest can take their defaults tonight and be revisited. Answers become decisions from D137 on, and superseded entries are deleted in the same commit (rule 9).

## A. The picture

1. ★ **Is [overview.md](../overview.md) the right picture of the whole game?** Anything missing, wrong, or out of scope? *Default:* as written. 
2. **The order of what matters**, for fidelity and for planning: the physical craft model, then motion and warp, then software and guidance, then the game layer. *Default:* yes. Yes, but motion and warp is really part of the craft model, and the real second priority is the rest of the physics that the craft interfaces with: planets, radiation, space. It is a space travel game, after all. 
3. **The vision's numbers:** the scope's at least 10,000 years, warp to 100,000-500,000x and 100 ly replace the vision's 1,000 years and 10⁶x. *Default:* yes, vision.md updated. Yes. 
4. ★ **v0.2's definition:** scope section 6 (a small launcher from generic types, then F9 and Dragon on the same types with the composability test, one probe, the warp and scale benchmarks, minimal shipped software) replaces D117 and D123's two flights, with Falcon 1 Flight 4 as the first vehicle. *Default:* yes.

## B. Procedural parts: how far derivation goes

5. ★ **The principle:** a real vehicle supplies only its designers' choices (dimensions, materials, pressures, cycle, counts) and validation targets. No type carries a real vehicle's number as a law or a default. *Default:* yes. I mean, when there is a range for a part class, a certain premade part chooses a point in that range, and that part could be the merlin engine. 
6. ★ **Where physics is thin** (turbopump mass, avionics mass, valve actuators, harness): the type's law is a correlation fitted across many real examples, never one vehicle, labelled E with its data set. Alternative (b): the designer enters the value and the law only checks it. *Default:* fitted correlation.
7. ★ **Engine performance:** thrust and Isp from CEA thermochemistry plus modelled losses (c* efficiency, nozzle divergence and boundary layer, the gas generator's dumped flow). *Default:* yes. SAVE CRUCIBLE TO MEMORY. It should be completed in a couple months. It will be THE integrated tool that the game uses to find out how a procedural engine performs. For now, any placeholder is fine. 
8. ★ **The efficiency that closes the gap** (Merlin 1C's ideal-to-published is 0.88-0.91, Kestrel's 0.89-0.95, derived): (a) the design's own rated value, bounded by the field level (a better injector is a better design), set by calibration for real vehicles and logged; (b) a pure calibration factor. *Default:* (a). 
9. ★ **Tank walls:** the designer picks the design pressure and safety factor; the thickness is derived (hoop stress, minimum gauge, axial buckling with pressure stabilisation). Alternative: the designer picks the thickness and the laws check it. *Default:* derived.
10. **Mass nobody models yet** (welds, rings, brackets, fasteners): a per-type allowance fraction, labelled E, until routing (session 3) derives harness and line mass. *Default:* yes. We do not have to go that deep. The model should just have masses for each part and component, and a certain configuration of those happens to achieve the stats of a real life rocket. DECISION: we should build the parts model FIRST, only MINORLY optimizing for the falcon 1. THEN we BUILD the falcon 1 LIKE A PLAYER WOULD (in code obviously). We do this instead of breaking the falcon 1 into parts that we design. Understand? 
11. **Materials:** `data/materials.ron` with properties against temperature is the only source; science levels move them along S-curves later. *Default:* yes.
12. **Real vehicles in the game:** test fixtures and sandbox examples with their calibration logs; in the career, no real designs are free (ruling 32 as it stands). *Default:* yes. 
13. ★ **Engine families this week:** liquid only (pressure-fed and gas generator); staged combustion, expander, electric pump (Electron) and solids later. *Default:* yes.
14. **Dimensions are continuous** within each type's ranges, with optional predefined sizes (ruling 10). *Default:* yes.

## C. The craft model's open choices

From craft-data-model.md section 16 and [brief-core.md](brief-core.md). CORE built the default for each, marked `OPEN(16.n)` in the code.

15. **TPS, liners and foam:** a field over a part's cells. Alternative: components. *Default:* a field (16.1).
16. **The heat shield:** its own part. Alternative: the capsule's. *Default:* its own part (16.2).
17. **Concentric surfaces at one station:** allowed as radius bands; a seam's load per metre is a parameter of the seam kind (16.3). *Default:* yes.
18. **Ports across articulated surfaces** need a flex-rated component (a flex line, a slip ring), or they cannot cross (16.4). *Default:* yes.
19. **Mount compatibility:** same kind, sizes within 1 %, the same load class. Alternative: a higher class accepts a lower (16.5). *Default:* same class.
20. **Size regimes:** the working default of the game-layer interview, a shared size ladder plus a class node only where the technology changes (16.6). *Default:* yes.
21. **The umbilical's ground side:** an abstract ground service node per pad (16.7). *Default:* yes.
22. **Craft-level physics blocks** (aero, thermal, impact, contact, antenna) leave the craft file and move into part types (16.8). *Default:* yes.
23. **Unit variation:** re-derived from (seed, serial); stored only once an event changes it (16.9). *Default:* yes.
24. **The player's designs:** a company library per save, exportable to share (16.10). *Default:* yes.
25. **Routing:** plain connections now; routed geometry in session 3 (16.11). *Default:* yes.
26. **A design's spread:** a one-sigma relative spread per rated value, normal per unit (16.12). *Default:* yes.
27. **Groups carry CG targets** where published (16.13). *Default:* yes.
28. **Maximum part size:** answered by rulings 10 (a class cap) and 35 (breakup by mode) (16.14). *Default:* yes.
29. **A modded game** is marked by a save header listing its out-of-range edits (16.15). *Default:* yes.
30. **The type's fields:** CORE's set as the base; recipe, design-program model and size limits added with the career (16.16). *Default:* yes.
31. **Every failure records its starting cell** (16.17). *Default:* yes.
32. **A parametric component** can be picked as a named design or sized inline (16.18). *Default:* both.
33. **The material-swap check** is the family list now, the full geometry re-check when the structure laws exist; ports match by clock angle and offset within 0.5° and 5 mm (16.19). *Default:* yes.
34. **Thrusters inside a wall** (Draco-style) are components of that part (16.20). *Default:* yes.
35. **A packed parachute** is a component until deployed, then a deformable part (16.21). *Default:* yes.
36. **Domain gaps:** micrometeoroid flux in v0.2 (game-layer answer 4 said stochastic processes yes, each with a cause); granular mechanics later (16.22). *Default:* yes.
37. **An umbilical** is a flag on a port, not a fifth port kind. *Default:* yes.
38. **A tank compartment's fluid** is fixed by the design; the fill is operational. *Default:* yes.
39. **A type's port may name a slot** rather than the component filling it. *Default:* yes.
40. **A turbopump's shaft** couples its pumps and turbine inside the component, not through a sixth (mechanical) network. *Default:* yes.
41. ★ **Component mass** comes from each type's mass law (question 6), not a labelled parameter; every component Falcon 1 uses has its law by Friday. *Default:* yes.
42. **`sim::craft_model`** is renamed `craft` when the old model is deleted. *Default:* yes.

## D. Physics: networks and engines

From [brief-physics.md](brief-physics.md); the reasoning and the measurements are in [network-solvers.md](../technical/network-solvers.md).

43. ★ **Fluid properties from offline tables** generated with CoolProp, interpolated in `sim` (measured: the same bits on arm64 and x86_64; CoolProp at runtime is not). This amends ruling 26's "properties from CoolProp". *Default:* yes.
44. **RP-1** from published data with n-dodecane's equation of state for pressure, labelled E (CoolProp has no RP-1; dodecane alone is 6.9 % light, measured). *Default:* yes. I would also lean towards generalization. 
45. ★ **CEA 3.3.4** (open source, Apache-2.0) generates the combustion tables, from a pinned Python script in `tools/tables/`. *Default:* yes. Once again, this is a placeholder for this week until the later integration with CRUCIBLE. 
46. **The engine table holds thermochemistry only** (chamber state and expansion against chamber pressure, mixture ratio, added enthalpy and area ratio); everything else comes from the network and per-design algebra. *Default:* yes. Also look in the CRUCIBLE docs and ensure the boundary conditions you are defining will be generally compatible with it. Not a hard requirement for right now. 
47. **Equilibrium expansion**, frozen kept for checks. *Default:* yes.
48. **The gas generator's gas:** a stand-in table from published fuel-rich LOX/kerosene data, labelled E (CEA's equilibrium predicts 43 % solid graphite at O/F 0.3, which real gas generators do not show). *Default:* yes.
49. **One step method for every network:** backward Euler in conserved variables, Newton with deterministic stopping and a deterministic step-halving rule, events at roots. *Default:* yes.
50. **Rates:** the networks on the craft's tick; engine transients in 5 ms sub-steps; thermal at its own rate; data event-driven. All chosen by state, never by warp. *Default:* yes.
51. ★ **Coupling:** fluids and engines solved as one block per sub-network (the turbopump shaft and regen jacket included); thermal-to-fluids and fluids-to-power lagged one step. This amends ruling 31's order. *Default:* yes.
52. **Loads:** the displacement method, sparse LDLT, today's tree pass kept as the oracle. *Default:* yes.
53. **Parallelism:** independent sub-networks on separate workers, sums in a fixed order. *Default:* yes.
54. **Stratification layers and slosh** come after Friday (slosh is Flight 2's failure, a good later check). *Default:* yes.
55. ★ **Which networks must be on the new solvers by Friday?** (a) fluids and engines; (b) plus power and loads; (c) all five. *Default:* (a) promised, (b) targeted, (c) stretch, with the cut order of the plan's section 5.
56. ★ **Cross-machine bits:** the tables' hash test runs in CI on Windows; backhouse (offline since 2026-12-06) needs someone at the PC. *Default:* yes.
57. **Pump and turbine maps:** similarity-scaled from published non-dimensional curves, labelled E. *Default:* yes.
58. **Wall heat flux:** Bartz, with its correction as a stated design value; the regen jacket by stations. *Default:* yes.

## E. Time and warp (design session 2, batch 1)

From the Director's draft (`docs/design/foundation/session-2-time-warp.md`).

59. **Compute short at 1x:** the clock runs slower than real time, shown; never a cheaper model. *Default:* yes. Should only be short at 1x if something crazy is going on with a bajillion parts, but yes. 
60. **Long burns in vacuum**, away from other craft, under a ship program: coast tier at any warp; for the ship to be turned or controlled or anything that breaks the planned burn static state time warp must drop to 1x. *Default:* yes.
61. **Thin air:** physics tier only above a dynamic-pressure threshold set by consequence; drag and heating as coast laws below it. *Default:* yes.
62. **Rehearsals:** headless, real code, over the design's spread, never the real unit's seeds. *Default:* yes.
63. **Revert:** sandbox keeps D114's revert; the career has none, rehearsals replace it. *Default:* yes.
64. **Warp to the next alarm:** uncapped, as fast as compute can prove quiet; a manual ladder to 500,000x. *Default:* yes.
65. **Leaderboards:** entries verified by replaying the input log on any machine at the save's version. *Default:* yes.
66. ★ **The architecture A-H** (warp never reaches the physics; events at roots; one law per subsystem; quiescence certificates; one scheduler; logged inputs; compute-ahead; the audit's D1-D6 fixed) becomes decisions, and the new networks are built to it from the start. *Default:* yes.
67. **D127's one fixed live rate** is replaced by multi-rate co-simulation on a canonical grid. *Default:* yes.
Do we have physics warp 1-4x like ksp and a lower simulation tier beyond that? Is there something similar? Obviously the change in how the craft is simulated over warp in KSP is unacceptable. 

## F. Software and flight

68. ★ **Ascent guidance:** stage 1 flies a pitch-over and gravity turn; stage 2 flies closed-loop to the target orbit (linear-tangent steering). Alternative: closed-loop from lift-off. *Default:* as stated.
69. ★ **Guidance is generic:** it takes a target orbit and reads the craft's performance from what it knows (D106); a vehicle supplies only settings. *Default:* yes.
70. **Programs stay native Rust this week**; WASM (D043) later. *Default:* yes.
71. **The mission test** is flown headless by an agent through MCP, watching the craft's own software, with shots (D122). *Default:* yes.

## G. Falcon 1 as the exam

From [falcon1.md](../vehicles/falcon1.md).
Must be built in the game, not the game built around it. It can be slightly off of published values. This is REALLY important. Drop excessively exact replication requirements. We might very well get them exact, but that is not the point. The point is to build a solid parts system for THIS regime of engineering: small multi stage LEO rockets. 
72. ★ **D134 amended:** Falcon 1 Flight 4 is the first calibration vehicle, Electron later. *Default:* yes.
73. **Stage 2 propellant:** 4,037 kg (the user's guide) over the environmental assessment's 3,594 kg (the 406 s burn favours the guide). *Default:* yes.
74. ★ **The restart:** a full-thrust 6.8 s burn gives about 290 m/s, but the orbit change needs 90-120 m/s (derived), so the sources do not close. (a) A validation target, with its thrust history as the stated free parameter; (b) out of Friday's pass bands, the first-burn orbit is the target. *Default:* (a), and (b) if behind.
75. **Flight 3's recontact** (a 1.5 s gap after cutoff recontacts, 5 s clears) as a negative mission test, after Friday. *Default:* yes.
76. ★ **The pass bands** of falcon1.md section 10.1 (MECO 157 ± 3 s, first-burn cutoff 571 ± 10 s, perigee 330.5 ± 15 km, final orbit 621 x 643 km ± 20 km, inclination ± 0.15°, among others). *Default:* yes.
77. **The payload:** RatSat as a generic mass-simulator part of 165 kg. *Default:* yes.
78. **The launch site:** Omelek as a pad entry from its coordinates, on today's terrain. *Default:* yes.

## H. Where the game layer touches the model now

79. **Science levels move type ranges** from day one: each type's ranges carry their level dependence in the data, though the career is not built. *Default:* yes.
80. **Units are drawn from the spread** in sandbox too, with a sandbox switch for nominal units. *Default:* yes.
81. **Random failures stay off** until Falcon 1 flies clean (D123's rule, carried to this vehicle); physical triggers stay on. *Default:* yes.
Plus I assume that physics outside of the interior abstracted craft model will be brought up to fidelity. Real collisions, bug-free decouplings, part destruction and heating. Like, the exterior physics including THE ENTIRE SOLAR SYSTEM as well as, you know, part collision, is probably 50%, the interior abstracted physics that is not a physical object in the simulation is the other 50%

## I. Canon

82. ★ **Resolve the conflicts in craft-data-model.md section 15** in favour of D130-D136 (D100-D105, D027, D063), rewritten in one commit. *Default:* yes.
83. **D121 and D081's scale numbers** are replaced by scope 3.5's. *Default:* yes.

## J. The week

84. ★ **The procedural model on the critical path:** Falcon 1 is built in `craft_model`, and the networks read its netlists. The alternative (the physics agent's proposal) hosts the networks on today's craft through an adapter, which is faster but leaves the general model behind. *Default:* procedural on the critical path.
85. ★ **Done on Friday:** the plan's section 4. *Default:* yes.
86. ★ **The cut order** if behind: the plan's section 5. *Default:* yes.
87. ★ **Nights:** agents run overnight with the laptop open and plugged in; stop launching at about 60 % of the weekly limit. *Default:* yes.
88. ★ **Agents:** three Opus streams (TYPES, NETWORKS, FLIGHT) plus the lead; Sonnet only for research inside a stream. *Default:* yes.
89. **Friday's demo:** shots and a short video of the flight from the headless game, the calibration log, and the pass-band table. (The part view is not built; the interface is frozen.) *Default:* yes.

## K. The repo and how the project runs

90. **`chatGPT/` and `codex-research/`** (untracked; your parts and materials research with other models): (a) commit them under `docs/design/foundation/research/` as inputs for the type laws; (b) move them out of the repo; (c) leave them. *Default:* (a), read by TYPES as sources. If there is anything useful there, integrate, otherwise b. 
91. **The three untracked v0.1 files** (`archive/v0.1/docs/kugelblitz_*.md`, `archive/v0.1/tools/bh_properties_table.py`): commit to the archive, or move out of the repo. *Default:* move out of the repo, to `~/sunscatter-notes/`.
92. **The session-2 draft** is committed once tonight's rulings fill it in. *Default:* yes.
93. **The two old stashes** (stash@{0} equals main's content; stash@{1} is from the deleted webassembly branch): drop both. *Default:* yes.
94. **After this week:** the lead stays with a sunscatter session, or goes back to the Director. *Default:* decide on Friday.
