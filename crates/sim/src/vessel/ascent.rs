//! A craft of parts' ascent guidance (D145; `systems::ascent`, layer 2) on
//! the vessel: started on the pad or in flight, it runs each live tick in
//! [`Vessel::tick_controls`] while no planned burn flies, on the view its
//! computers have; its commands lie over the pilot's controls, its stage
//! presses are orders from aboard at the tick's epoch (applied at the next
//! tick's start, as the player's Space), and input that conflicts with it
//! hands the craft to the pilot (D126, `maneuver::conflicts`). Its state is
//! the vessel's software's, saved with it; a split leaves it with the
//! vessel's own piece.

use super::{Controls, Vessel};
use crate::craft::state::EngineStatus;
use crate::craft::state::OrderKind;
use crate::systems::ascent::{self, Phase, Program, Settings};
use crate::systems::{maneuver, ship_os};
use crate::world::World;
use glam::DVec3;

impl Vessel {
    /// The ascent guidance, once started (flying, or how it ended).
    pub fn ascent(&self) -> Option<&Program> {
        self.software.ascent.as_ref()
    }

    /// Starts the ascent guidance with `settings` from now, the pilot's
    /// `pilot` controls its baseline (D126): on the pad it waits for the
    /// clamps to let go (the launch is the sequence's); in flight it flies
    /// from now as from liftoff. The body is the one the craft's holds
    /// refer to here (`hold_reference`). Refused for a craft without parts
    /// or settings that cannot fly (`Settings::check`).
    pub fn start_ascent(&mut self, world: &World, settings: Settings, pilot: &Controls) -> Result<(), String> {
        if self.ship.is_none() {
            return Err("ascent guidance needs a craft of parts".into());
        }
        settings.check()?;
        let (anchor, r, _) = self.state(world);
        let body = super::hold::hold_reference(world, &world.snapshot(self.time), anchor, r);
        let held = self.clamped();
        let mut program = Program::new(settings, body, held, self.time, *pilot);
        // Started in flight (not on the ground): it guides the burning stage,
        // or presses the next one (an upper stage waiting to light).
        if !held && !matches!(self.phase, super::Phase::Landed { .. }) {
            program.phase = if self.engine_running() { Phase::Guided } else { Phase::Staging };
        }
        self.software.ascent = Some(program);
        if let Some(state) = self.ship.as_mut() {
            let t = settings.target;
            let text = format!(
                "Ascent guidance: to {:.0} × {:.0} km at {:.2}°",
                t.perigee / 1e3,
                t.apogee / 1e3,
                t.inclination.to_degrees()
            );
            state.event(self.time, text, false);
        }
        Ok(())
    }

    /// Whether the ascent guidance flies the craft (it needs live ticks).
    pub(super) fn ascent_flying(&self) -> bool {
        self.software.ascent.as_ref().is_some_and(|p| p.phase.flying())
    }

    /// The controls a live tick flies with the pilot's `controls` (already
    /// the helm's): the ascent guidance's step laid over them while it
    /// flies, its stage press queued as an order now.
    pub(super) fn ascent_controls(&mut self, world: &World, controls: &Controls) -> Controls {
        let waiting = self.software.ascent.as_ref().is_some_and(|p| p.phase == Phase::Pad);
        if !(waiting || self.ascent_flying()) {
            return *controls;
        }
        let Some(def) = self.ship_def() else { return *controls };
        let mut p = self.software.ascent.take().expect("started");
        let state = self.ship.as_ref().expect("a craft of parts");
        let k = self.knowledge();
        let mut view = ship_os::sense(k, (self.attitude, self.state(world)), Some((&def, state)));
        let source = world.source(p.body);
        let mu = source.map_or(0.0, |s| s.gm);
        let physical = source.and_then(|s| s.physical.as_ref());
        let radius = physical.map_or(0.0, |b| b.radius_eq);
        let (pole, spin) = physical
            .map_or((DVec3::Z, DVec3::ZERO), |b| (b.rotation.pole(self.time), b.rotation.omega(self.time).raw()));
        let rel = view.nav.map(|(anchor, r, v)| {
            let k = world.eph.relative(anchor, p.body, self.time);
            (r + k.r, v + k.v)
        });
        let stage = match self.interior() {
            // A build: its engines' readouts and estimate from its interior.
            Some(_) => self.build_stage_estimate(&mut view, state.ambient),
            None => self.stage_estimate(&def, &view, state.ambient),
        };
        let stages_left = match def.interior {
            Some(_) => (state.sequence as usize) < state.stages.len(),
            None => crate::craft::program::next(&def, &state.stages, state.sequence).is_some(),
        };
        let x = ascent::Inputs {
            t: self.time,
            view: &view,
            rel,
            mu,
            radius,
            pole,
            spin,
            held: self.clamped(),
            stages_left,
            settling: state.engines.iter().any(|e| e.settling.is_some()),
            accel: stage.accel,
            ve: stage.ve,
            tail: stage.tail,
            level: stage.level,
            level_min: stage.level_min,
            dt: super::TICK,
        };
        let before = p.phase;
        let cmds = ascent::step(&x, &mut p);
        if let Some(base) = p.pilot.filter(|base| p.phase.flying() && maneuver::conflicts(base, controls, &cmds)) {
            p.phase = Phase::Manual;
            self.software.ascent = Some(p);
            self.ascent_log(before);
            let handed = maneuver::handover(&base, controls, &cmds);
            self.helm.hand_over(controls, handed);
            return handed;
        }
        self.software.ascent = Some(p);
        if cmds.stage {
            let at = self.time;
            if let Some(state) = self.ship.as_mut() {
                state.order(at, OrderKind::Stage);
            }
        }
        self.ascent_log(before);
        cmds.over(controls)
    }

    /// The ship's log of the ascent guidance's phase, when it changed from
    /// `before`.
    /// The stage estimate of the engines the throttle runs (the old model's
    /// `estimate::lit` on what the vessel knows) and their readouts' level.
    fn stage_estimate(&self, def: &crate::craft::ship::ShipDef, view: &ship_os::View, p: f64) -> StageEstimate {
        let engines = self.burn_engines();
        let burn = self.burn_estimate_at(&engines, p);
        let mass = burn.as_ref().map_or_else(|| self.mass(), |b| b.mass.value);
        let thrust = burn.as_ref().and_then(|b| b.thrust.map(|t| t.value)).unwrap_or(0.0);
        let read: Vec<f64> =
            engines.iter().filter_map(|&i| view.engines.get(i as usize)?.as_ref().map(|r| r.level)).collect();
        let tail_impulse: f64 = engines.iter().map(|&i| def.engines[i as usize].data.shutdown_impulse).sum();
        StageEstimate {
            accel: if mass > 0.0 { thrust / mass } else { 0.0 },
            ve: burn.as_ref().map_or(0.0, |b| b.isp * super::G0),
            tail: if mass > 0.0 { tail_impulse / mass } else { 0.0 },
            level: if read.is_empty() { 0.0 } else { read.iter().sum::<f64>() / read.len() as f64 },
            level_min: engines.iter().map(|&i| def.engines[i as usize].data.throttle_min).fold(0.0, f64::max),
        }
    }

    /// A build's (`craft::interior`): each engine reads Running while it
    /// gives thrust, else Off (a lit chamber still filling reads Off, so the
    /// guidance does not steer on no thrust; E until the data network gives
    /// the controllers' readouts); the estimate is the engines' output now
    /// over the mass; no throttling (the lowest level is full) and no
    /// tail-off (a shutdown shuts the valves at the tick's end).
    fn build_stage_estimate(&self, view: &mut ship_os::View, p: f64) -> StageEstimate {
        let Some((i, s)) = self.interior() else { return StageEstimate::default() };
        let per = i.per_engine(s, p);
        view.engines = (per.iter())
            .map(|&(f, _)| {
                let status = if f > 0.0 { EngineStatus::Running } else { EngineStatus::Off };
                Some(ship_os::EngineReading { status, level: if f > 0.0 { 1.0 } else { 0.0 }, reason: None })
            })
            .collect();
        let t = i.output(s, p);
        let mass = self.mass();
        let burning = t.thrust > 0.0 && t.mdot > 0.0;
        StageEstimate {
            accel: if burning { t.thrust / mass } else { 0.0 },
            ve: if burning { t.thrust / t.mdot } else { 0.0 },
            tail: 0.0,
            level: if burning { 1.0 } else { 0.0 },
            level_min: 1.0,
        }
    }

    fn ascent_log(&mut self, before: Phase) {
        let Some(p) = self.software.ascent.as_ref().filter(|p| p.phase != before) else { return };
        let left = p.left.map_or(String::new(), |l| format!(" ({l:.2} m/s left)"));
        let (text, alarm) = match p.phase {
            Phase::Rise => ("Ascent: liftoff, rising".to_string(), false),
            Phase::PitchOver => ("Ascent: pitching over".to_string(), false),
            Phase::Turn => ("Ascent: gravity turn".to_string(), false),
            Phase::Staging => ("Ascent: staging".to_string(), false),
            Phase::Guided => ("Ascent: closed-loop steering to the target".to_string(), false),
            Phase::TailOff => (format!("Ascent: cutoff on the target{left}"), false),
            Phase::Done => ("Ascent: in the target orbit".to_string(), false),
            Phase::Manual => ("Ascent: taken over by the pilot".to_string(), false),
            Phase::Short => ("Ascent: ended short (no navigation, or nothing left to burn)".to_string(), true),
            Phase::Pad => return,
        };
        let at = self.time;
        if let Some(state) = self.ship.as_mut() {
            state.event(at, text, alarm);
        }
    }
}

/// What the guidance reads of the engines its throttle runs: acceleration
/// at full thrust (m/s²), exhaust speed (m/s), tail-off (m/s), mean level
/// and lowest level.
#[derive(Clone, Copy, Debug, Default)]
struct StageEstimate {
    accel: f64,
    ve: f64,
    tail: f64,
    level: f64,
    level_min: f64,
}
