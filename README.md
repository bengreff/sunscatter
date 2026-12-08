# Sunscatter

Sunscatter is a real-scale spaceflight, mission-design and logistics game. It is being rebuilt from scratch in 3D.

| Version | Status | Where |
|---|---|---|
| **v0.1** | Archived 2D prototype in Rust/wgpu. It is still runnable. | [`archive/v0.1/`](archive/v0.1), whose README has screenshots, features and build instructions |
| **v0.2** | In development. The Falcon 9 Block 5 with Crew Dragon, built from parts with their systems (plumbing, engines, structure, power, sensors, failures), flies from the pad through stage separation to orbit, and flies planned burns. The whole Solar System is on its real orbits, with measured gravity fields, terrain and atmospheres; one look, no graphics settings. Saves, map view, a tracking station, a burn planner and an MCP server for your own AI agent. See [the systems](docs/systems/README.md) for what is built and how far. | [`crates/`](crates), [`docs/`](docs) |

## Running v0.2

```bash
./run                # the game (release build; run.cmd on Windows)
cargo test -p sim    # simulation tests (deterministic; CI runs them on macOS and Windows)
```

Keys: Z full throttle, X cut; W/S, A/D, Q/E pitch, yaw and roll; I/K, J/L, H/N translate; T SAS, R RCS; Space the next stage, P parachutes; `.` and `,` warp, `/` back to 1×; Tab the systems screen, M the tracking station; Cmd+S / Cmd+L quicksave and quickload (Ctrl+Alt off a Mac); `[` and `]` the previous and next vessel; Shift+/ help; Esc the menu (settings, the performance overlay). The full list is in Settings ▸ Controls. Developer commands are in [CLAUDE.md](CLAUDE.md).

![The Falcon 9 with Crew Dragon on the pad at Kennedy, in the flight view: the navball, the staging bar and the action groups](docs/images/v0.2/pad.jpg)
![The second stage in a 412 × 343 km orbit after two planned burns, in the map view with the Orbital menu](docs/images/v0.2/orbit-map.jpg)

*Shots from the headless game through MCP's `shoot` (2026-10-30): the pad at the start of a new flight, and PLANNER-4's mission-test save after its two planned burns and Dragon's separation.*

## Reading guide

### For a person, in order

1. [Vision](docs/vision.md): what the game is, its pillars and non-goals.
2. [The whole simulation](docs/overview.md): every system on one page, its status, and how the systems feed each other; the procedural part principle.
3. [The systems](docs/systems/README.md): one short doc per system (motion, the world, the ship, propulsion, structure, aero and thermal, avionics, crew, failures, the game), each saying what is built, with honest status words, and what is not.
4. [The decision log](docs/decisions.md): what has been decided, and why. The systems docs cite it by number.
5. [The hand-off](docs/plans/HANDOFF.md): what is being worked on now and what is next.
6. For depth: [technical/](docs/technical/) (one topic per file, starting with the [motion model](docs/technical/motion-model.md) and the [ship model](docs/technical/ship-model.md); the [craft data model](docs/technical/craft-data-model.md) is the spec the craft core is being rebuilt to, D130-D136, and the [tear-out ledger](docs/technical/tear-out.md) tracks what it supersedes and when each old piece goes) and [vehicles/](docs/vehicles/) (the [Falcon 9](docs/vehicles/falcon9.md) and [Falcon 1](docs/vehicles/falcon1.md) data sheets, every number sourced: validation targets, not part data).
7. History: [archive/](docs/archive/) holds the owner's interviews, finished plans and briefs, research notes and reviews, and [lessons from v0.1](docs/archive/research/lessons-from-v0.1.md).

### For an agent, in order

1. [CLAUDE.md](CLAUDE.md) (loaded automatically): the rules and the commands.
2. [The hand-off](docs/plans/HANDOFF.md) (loaded by the SessionStart hook): the state, the next steps and the gotchas. An agent of the lead's reads [agent-rules.md](docs/plans/agent-rules.md) and its brief next.
3. [The vision](docs/vision.md) and [the whole simulation](docs/overview.md), then the [decisions](docs/decisions.md) the work touches (check before proposing).
4. [owners.md](docs/owners.md): search it before writing a function; extend the owner instead.
5. The [systems doc](docs/systems/README.md) of the system being worked on, then its technical docs, read by section.
6. [process.md](docs/process.md): the documents, the research strategy, the engineering rules.

The archive is read only where a doc points into it.

### The layout

```
README.md            this guide
CLAUDE.md            rules and commands for agents
docs/vision.md       the game
docs/overview.md     the whole simulation: systems, status, connections
docs/decisions.md    what is decided
docs/owners.md       who owns what, by system
docs/process.md      how the work is done
docs/systems/        one general doc per system, open to new ones
docs/technical/      specific details, one topic per file
docs/vehicles/       research dossiers of real vehicles
docs/plans/          live work and HANDOFF.md
docs/archive/        finished plans, briefs, interviews, research
```
