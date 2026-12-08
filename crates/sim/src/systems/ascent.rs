//! Ascent guidance (D145, D128 layer 2; `docs/technical/ascent-guidance.md`):
//! a craft flown from liftoff to a target orbit by the inputs a player
//! makes (the maneuver hold along a direction, the throttle, the next
//! stage), generically. Nothing in it names a vehicle: a vehicle supplies
//! only its [`Settings`] (the target orbit, the pitch-over's time and
//! angle), and the craft's performance is what the craft knows (D106).
//!
//! * **Stage 1** (the engines lit at liftoff): a vertical rise; at
//!   [`Settings::pitch_time`] a pitch-over to [`Settings::pitch_angle`] from
//!   the vertical along the launch heading ([`heading`]: the target's
//!   inclination from the latitude, the body's rotation taken out); once the
//!   velocity over the ground has turned as far, a gravity turn: the thrust
//!   along that velocity (no angle of attack) until the engines stop.
//! * **Staging**: once every engine is quiet, the next stage of the craft's
//!   sequence (Space) every [`Settings::stage_wait`] until one burns.
//! * **The upper stages**: closed-loop linear-tangent steering ([`solve`],
//!   [`direction`]): the sine of the thrust's angle above the local
//!   horizontal is linear in time (`A + B·t`, plus the share that holds
//!   gravity less the centrifugal term), so the radius and the radial speed
//!   reach the insertion's at the time to go `T`, and `T` is the burn whose
//!   horizontal thrust gives the angular momentum of the target orbit at
//!   the insertion: its perigee, or the point of the orbit where its
//!   flight-path angle is [`Settings::fpa`] ([`Target::insertion_at`]: a
//!   lofted insertion, climbing above the perigee and diving back to it)
//!   (the Space Shuttle's powered explicit guidance in its
//!   plane form, with the rocket's acceleration `a(t) = vₑ/(τ − t)`
//!   integrated exactly for `A` and `B` and the moment by Simpson's rule
//!   for `T`, [`horizontal_moment`]). Solved every [`Settings::cycle`] and held over
//!   the last [`Settings::freeze`] seconds. The plane is the one through the
//!   craft of the target's inclination nearest its own ([`plane`]); the
//!   velocity out of it is taken out over the rest of the burn.
//! * **Cutoff** on the target's energy: the speed vis-viva gives at the
//!   current radius, the last ticks throttled as the planned burns' are
//!   (`maneuver::last_ticks`: the committed tick and the tail-off).
//! * **Inputs** ([`Inputs`]): the navigation solution, the engines'
//!   readouts and the stage estimate (thrust, mass and exhaust speed from
//!   `Knowledge`), the body's model (μ, its equatorial radius, pole and
//!   rotation: the software's constants). **Outputs**: [`Commands`].
//!
//! Numbers marked (E) are estimates awaiting the owner.

use super::maneuver::last_ticks;
use super::ship_os::program::{Commands, Setting};
use super::ship_os::View;
use crate::craft::state::EngineStatus;
use crate::frame::NodeId;
use crate::math;
use crate::time::Epoch;
use crate::vessel::Controls;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// The pitch-over's start after liftoff (s, E).
pub const PITCH_TIME: f64 = 10.0;
/// The pitch-over's angle from the vertical (rad, E: 2°).
pub const PITCH_ANGLE: f64 = 0.035;
/// The pitch-over gives way to the gravity turn after this at most (s, E).
pub const PITCH_LIMIT: f64 = 30.0;
/// Between presses of the next stage while nothing burns (s, E).
pub const STAGE_WAIT: f64 = 2.0;
/// Between solutions of the closed-loop steering (s, E: the Shuttle's
/// guidance ran every 2 s).
pub const CYCLE: f64 = 1.0;
/// The steering's solution is held over the burn's last seconds (s, E):
/// as `T` goes to zero the solution swings.
pub const FREEZE: f64 = 5.0;
/// Iterations of the time to go per solution (fixed: deterministic).
pub const ITERATIONS: usize = 8;
/// A jettison (a fairing) waits until the free-molecular heating ½ρv³
/// falls under this (W/m², E: 0.1 BTU/ft²/s, the criterion launchers fly
/// their fairing separation to).
pub const JETTISON_HEATING: f64 = 1_135.0;

/// The orbit to reach.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// Perigee and apogee heights above the body's equatorial radius (m).
    pub perigee: f64,
    pub apogee: f64,
    /// Inclination to the body's equator (rad).
    pub inclination: f64,
}

impl Target {
    /// Its perigee and apogee radii about a body of equatorial radius
    /// `radius` (m; the apogee at least the perigee).
    pub fn radii(&self, radius: f64) -> (f64, f64) {
        (radius + self.perigee, radius + self.apogee.max(self.perigee))
    }

    /// The insertion at its perigee about a body of `mu` and `radius`: the
    /// radius and the speed there (horizontal), (m, m/s).
    pub fn insertion(&self, mu: f64, radius: f64) -> (f64, f64) {
        let (rp, ra) = self.radii(radius);
        (rp, math::sqrt_pos(mu * (2.0 / rp - 2.0 / (rp + ra))))
    }

    /// The insertion at the point of its orbit near perigee where the
    /// flight-path angle is `fpa` (rad; negative: diving toward the
    /// perigee, positive: climbing past it; 0: the perigee itself, exactly
    /// [`Self::insertion`]): the radius, the radial and the horizontal
    /// speed there (m, m/s, m/s). The true anomaly ν = γ + asin(sin γ / e)
    /// (from e·sin ν = tan γ·(1 + e·cos ν)); |sin γ| is held under the
    /// orbit's largest, e (a circular orbit is entered level).
    pub fn insertion_at(&self, mu: f64, radius: f64, fpa: f64) -> (f64, f64, f64) {
        if fpa == 0.0 {
            let (r, v) = self.insertion(mu, radius);
            return (r, 0.0, v);
        }
        let (rp, ra) = self.radii(radius);
        let e = (ra - rp) / (ra + rp);
        let h = math::sqrt_pos(mu * 2.0 * rp * ra / (rp + ra));
        let s = math::sin(fpa).clamp(-0.999 * e, 0.999 * e);
        let gamma = math::asin(s);
        let nu = gamma + if e > 0.0 { math::asin(s / e) } else { 0.0 };
        let r = h * h / (mu * (1.0 + e * math::cos(nu)));
        (r, mu / h * e * math::sin(nu), h / r)
    }

    /// The speed its orbit has at radius `r` (vis-viva, m/s).
    pub fn speed_at(&self, mu: f64, radius: f64, r: f64) -> f64 {
        let (rp, ra) = self.radii(radius);
        math::sqrt_pos(mu * (2.0 / r - 2.0 / (rp + ra)))
    }
}

/// The program's settings (D145: a vehicle supplies only settings; D126's
/// config menu): the target and the constants above until set.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub target: Target,
    /// The pitch-over's start after liftoff (s; [`PITCH_TIME`]) ...
    pub pitch_time: f64,
    /// ... and its angle from the vertical (rad; [`PITCH_ANGLE`]).
    pub pitch_angle: f64,
    /// Launch south of east (the orbit's descending pass), else north.
    #[serde(default)]
    pub south: bool,
    /// Between presses of the next stage (s; [`STAGE_WAIT`]).
    pub stage_wait: f64,
    /// Between steering solutions (s; [`CYCLE`]) ...
    pub cycle: f64,
    /// ... held over the burn's last seconds (s; [`FREEZE`]).
    pub freeze: f64,
    /// The flight-path angle at insertion (rad; 0: at the perigee, level;
    /// negative: a lofted insertion diving toward the perigee): the
    /// terminal constraint of the steering ([`Target::insertion_at`]).
    #[serde(default)]
    pub fpa: f64,
    /// A jettison stage (a fairing's) is pressed while an engine burns once
    /// the free-molecular heating ½ρv³ the craft estimates falls under this
    /// (W/m²; [`JETTISON_HEATING`]).
    #[serde(default = "jettison_heating")]
    pub jettison: f64,
}

fn jettison_heating() -> f64 {
    JETTISON_HEATING
}

impl Settings {
    /// The settings for `target`, the rest at their defaults.
    pub fn new(target: Target) -> Self {
        Settings {
            target,
            pitch_time: PITCH_TIME,
            pitch_angle: PITCH_ANGLE,
            south: false,
            stage_wait: STAGE_WAIT,
            cycle: CYCLE,
            freeze: FREEZE,
            fpa: 0.0,
            jettison: JETTISON_HEATING,
        }
    }

    /// Sets `settings` in order, all or none (D126's config menu), the
    /// whole then checked ([`Self::check`]).
    pub fn configure(&mut self, settings: &[Setting]) -> Result<(), String> {
        let mut next = *self;
        for s in settings {
            match *s {
                Setting::Perigee(h) => next.target.perigee = h,
                Setting::Apogee(h) => next.target.apogee = h,
                Setting::Inclination(i) => next.target.inclination = i,
                Setting::PitchTime(t) => next.pitch_time = t,
                Setting::PitchAngle(a) => next.pitch_angle = a,
                Setting::StageWait(t) => next.stage_wait = t,
                Setting::InsertionAngle(a) => next.fpa = a,
                Setting::JettisonHeating(q) => next.jettison = q,
                ref other => return Err(format!("the ascent guidance has no {} setting", other.name())),
            }
        }
        next.check()?;
        *self = next;
        Ok(())
    }

    /// Why they cannot fly, if so: heights of 0 m or more with the apogee
    /// at least the perigee, an inclination of 0 to 180°, a pitch angle
    /// under a right angle, times of 0 s or more and a cycle over 0.
    pub fn check(&self) -> Result<(), String> {
        let t = &self.target;
        let finite = [t.perigee, t.apogee, t.inclination, self.pitch_time, self.pitch_angle, self.stage_wait]
            .into_iter()
            .chain([self.cycle, self.freeze, self.fpa, self.jettison])
            .all(f64::is_finite);
        if !finite {
            return Err("a setting is not a number".into());
        }
        if t.perigee < 0.0 || t.apogee < t.perigee {
            return Err(format!("a perigee of 0 m or more under the apogee, not {} × {} m", t.perigee, t.apogee));
        }
        if !(0.0..=math::PI).contains(&t.inclination) {
            return Err(format!("an inclination of 0 to 180°, not {} rad", t.inclination));
        }
        if !(0.0..math::PI / 2.0).contains(&self.pitch_angle) {
            return Err(format!("a pitch angle under 90°, not {} rad", self.pitch_angle));
        }
        if self.pitch_time < 0.0 || self.stage_wait < 0.0 || self.freeze < 0.0 || self.cycle <= 0.0 {
            return Err("times of 0 s or more, and a cycle over 0 s".into());
        }
        if self.fpa.abs() >= math::PI / 2.0 {
            return Err(format!("an insertion's flight-path angle under 90°, not {} rad", self.fpa));
        }
        if self.jettison < 0.0 {
            return Err(format!("a jettison's heating of 0 W/m² or more, not {}", self.jettison));
        }
        Ok(())
    }
}

/// Until set (E): a 200 km circular orbit at 0° (flown due east where
/// the latitude exceeds it).
impl Default for Settings {
    fn default() -> Self {
        Settings::new(Target { perigee: 200e3, apogee: 200e3, inclination: 0.0 })
    }
}

/// Where the program is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// On the pad's clamps: the launch (ignition, release) is the
    /// sequence's, by the player's presses.
    #[default]
    Pad,
    /// Up the local vertical.
    Rise,
    /// Leaning to the pitch angle along the launch heading.
    PitchOver,
    /// Along the velocity over the ground.
    Turn,
    /// Nothing burns: pressing the next stage until something does.
    Staging,
    /// Closed-loop steering to the target.
    Guided,
    /// Cut off on the target: the engines' tail-off.
    TailOff,
    /// In the target orbit.
    Done,
    /// Taken over by the pilot (D126).
    Manual,
    /// Ended early: no navigation, or nothing left to burn.
    Short,
}

impl Phase {
    /// Whether it flies the craft (from liftoff to the end).
    pub fn flying(self) -> bool {
        matches!(self, Phase::Rise | Phase::PitchOver | Phase::Turn | Phase::Staging | Phase::Guided | Phase::TailOff)
    }

    /// Whether it has ended.
    pub fn ended(self) -> bool {
        matches!(self, Phase::Done | Phase::Manual | Phase::Short)
    }
}

/// One solution of the closed-loop steering (see the module).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solution {
    /// The steering's constants: the radial share `A + B·t` (t from the
    /// solution, s).
    pub a: f64,
    pub b: f64,
    /// The share that holds gravity less the centrifugal term, now and at
    /// insertion (taken as linear between).
    pub c0: f64,
    pub ct: f64,
    /// The time to go (s) and the burn's time constant τ = vₑ/a (s).
    pub t_go: f64,
    pub tau: f64,
    /// The exhaust speed (m/s).
    pub ve: f64,
}

/// The program's saved state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub settings: Settings,
    /// The body it flies from and to.
    pub body: NodeId,
    pub phase: Phase,
    /// When the clamps let go, the pitch-over began, the last stage press
    /// was made, and the engines last went quiet.
    pub liftoff: Option<Epoch>,
    pub pitched: Option<Epoch>,
    pub pressed: Option<Epoch>,
    pub quiet_since: Option<Epoch>,
    /// The launch heading over the ground (rad from north towards east).
    pub heading: Option<f64>,
    /// The steering's last solution and when it was made.
    pub solution: Option<(Solution, Epoch)>,
    /// The hold now (inertial, unit) and the throttle commanded.
    pub dir: Option<DVec3>,
    pub throttle: Option<f64>,
    /// The pilot's controls when it started: what input is measured
    /// against (D126).
    pub pilot: Option<Controls>,
    /// The speed still wanting at the cutoff (m/s), for the log.
    pub left: Option<f64>,
}

impl Program {
    /// The program for `settings` about `body`: on the pad while `held`,
    /// else flying from now (`t`) as if just lifted off.
    pub fn new(settings: Settings, body: NodeId, held: bool, t: Epoch, pilot: Controls) -> Self {
        Program {
            settings,
            body,
            phase: if held { Phase::Pad } else { Phase::Rise },
            liftoff: (!held).then_some(t),
            pitched: None,
            pressed: None,
            quiet_since: None,
            heading: None,
            solution: None,
            dir: None,
            throttle: None,
            pilot: Some(pilot),
            left: None,
        }
    }

    /// The controls flown with the pilot's `pilot` while it flies: its hold
    /// and throttle laid over them; else the pilot's.
    pub fn flown(&self, pilot: &Controls) -> Controls {
        if !self.phase.flying() {
            return *pilot;
        }
        Commands { hold: self.dir, throttle: self.throttle, ..Commands::default() }.over(pilot)
    }
}

/// What the program reads at a tick.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    pub t: Epoch,
    pub view: &'a View,
    /// The navigation solution relative to the body (inertial axes).
    pub rel: Option<(DVec3, DVec3)>,
    /// The body's μ, equatorial radius (m), pole (inertial, unit) and
    /// angular velocity (inertial, rad/s).
    pub mu: f64,
    pub radius: f64,
    pub pole: DVec3,
    pub spin: DVec3,
    /// Whether the pad's clamps hold it.
    pub held: bool,
    /// Whether a stage is left in the sequence.
    pub stages_left: bool,
    /// Whether the next stage is a jettison: it only lets ties go (a
    /// fairing's seam and its hinges), so the burning stage stays whole.
    pub jettison: bool,
    /// The free-molecular heating ½ρv³ the craft estimates (W/m²; 0 out of
    /// the air).
    pub heating: f64,
    /// Whether an engine commanded on waits for its propellant to settle
    /// (the computer's own ullage function, `ship_os::ullage`): a press
    /// now would start it unsettled.
    pub settling: bool,
    /// The stage estimate of the engines the throttle runs: acceleration
    /// at full thrust (m/s²; 0: unknown) and exhaust speed (m/s).
    pub accel: f64,
    pub ve: f64,
    /// Their tail-off from full level (m/s), their mean level now and
    /// their lowest level (fractions of full flow).
    pub tail: f64,
    pub level: f64,
    pub level_min: f64,
    /// The tick (s).
    pub dt: f64,
}

/// Whether an engine's readout says it burns (starting or running).
pub fn burning(view: &View) -> bool {
    view.engines.iter().flatten().any(|r| matches!(r.status, EngineStatus::Starting | EngineStatus::Running))
}

/// Whether every engine's readout says it is off or failed (one nothing
/// reads counts as quiet).
pub fn quiet(view: &View) -> bool {
    view.engines.iter().flatten().all(|r| matches!(r.status, EngineStatus::Off | EngineStatus::Failed))
}

/// The local up, north and east at `r` about a body of pole `pole`
/// (inertial, unit; north along the pole's projection, east north × up),
/// and the cosine of the latitude.
pub fn local(r: DVec3, pole: DVec3) -> (DVec3, DVec3, DVec3, f64) {
    let up = r.normalize();
    let along = pole - up * pole.dot(up);
    let cos_lat = along.length();
    let north = if cos_lat > 1e-12 { along / cos_lat } else { up.any_orthonormal_vector() };
    (up, north, north.cross(up), cos_lat)
}

/// The launch heading over the ground (rad from north towards east) at
/// `r` for an orbit of `inclination` and circular speed `speed` (m/s)
/// about a body of pole `pole` spinning at `spin` (rad/s): the inertial
/// heading of the plane through `r` (sin β = cos i / cos φ, north of east
/// or, `south`, south of east; due east where the latitude exceeds the
/// inclination), less the ground's own speed.
pub fn heading(r: DVec3, pole: DVec3, spin: f64, inclination: f64, speed: f64, south: bool) -> f64 {
    let (_, _, _, cos_lat) = local(r, pole);
    let s = if cos_lat > 1e-12 { (math::cos(inclination) / cos_lat).clamp(-1.0, 1.0) } else { 0.0 };
    let c = math::sqrt_pos(1.0 - s * s) * if south { -1.0 } else { 1.0 };
    math::atan2(speed * s - spin * r.length() * cos_lat, speed * c)
}

/// The horizontal direction at `r` of heading `beta` (rad from north
/// towards east).
pub fn towards(r: DVec3, pole: DVec3, beta: f64) -> DVec3 {
    let (_, north, east, _) = local(r, pole);
    north * math::cos(beta) + east * math::sin(beta)
}

/// The normal (unit, inertial) of the orbit plane through `r` of
/// `inclination` to the equator of pole `pole`: of the two (north and
/// south of east), the one nearest the craft's own `r × v`.
pub fn plane(r: DVec3, v: DVec3, pole: DVec3, inclination: f64) -> DVec3 {
    let (_, north, east, cos_lat) = local(r, pole);
    let s = if cos_lat > 1e-12 { (math::cos(inclination) / cos_lat).clamp(-1.0, 1.0) } else { 0.0 };
    let c = math::sqrt_pos(1.0 - s * s);
    // A heading β (from north towards east) has the normal sin β·N − cos β·E.
    let (ne, se) = (north * s - east * c, north * s + east * c);
    let h = r.cross(v);
    if h.dot(ne) >= h.dot(se) {
        ne
    } else {
        se
    }
}

/// One solution of the closed-loop steering (see the module) for the
/// state `(r, v)` about a body of `mu`, in the plane of normal `n`, to the
/// insertion `(r_t, vr_t, v_t)` (radius, radial and horizontal speed), at
/// acceleration `accel` (m/s²) and exhaust speed `ve` (m/s), from the last
/// time to go `t_go` (s; 0: none, taken from the speed wanting). `None`:
/// no thrust to steer with, or nothing it can solve.
pub fn solve(
    (r, v): (DVec3, DVec3),
    n: DVec3,
    mu: f64,
    (r_t, vr_t, v_t): (f64, f64, f64),
    (accel, ve): (f64, f64),
    t_go: f64,
) -> Option<Solution> {
    if !(accel > 0.0 && ve > 0.0 && accel.is_finite() && ve.is_finite()) {
        return None;
    }
    let tau = ve / accel;
    let rr = r.length();
    let up = r / rr;
    let along = n.cross(up).normalize();
    let (rdot, vh) = (v.dot(up), v.dot(along));
    let c0 = (mu / (rr * rr) - vh * vh / rr) / accel;
    let mut t = if t_go > 0.0 {
        t_go
    } else {
        let dv = math::sqrt_pos((v_t - vh) * (v_t - vh) + (vr_t - rdot) * (vr_t - rdot));
        tau * -math::expm1(-dv / ve)
    };
    let mut out = None;
    for _ in 0..ITERATIONS {
        t = t.clamp(1e-3, 0.999 * tau);
        let b0 = -ve * math::ln(1.0 - t / tau);
        let b1 = b0 * tau - ve * t;
        let k0 = b0 * t - b1;
        let k1 = k0 * tau - 0.5 * ve * t * t;
        let det = b0 * k1 - b1 * k0;
        if det == 0.0 || !det.is_finite() {
            break;
        }
        let (y0, y1) = (vr_t - rdot, r_t - rr - rdot * t);
        let a = (y0 * k1 - b1 * y1) / det;
        let b = (b0 * y1 - k0 * y0) / det;
        let ct = (mu / (r_t * r_t) - v_t * v_t / r_t) * (1.0 - t / tau) / accel;
        let sol = Solution { a, b, c0, ct, t_go: t, tau, ve };
        out = Some(sol);
        // The time to go from the angular momentum still wanting: the
        // horizontal thrust's moment `∫ r·a·√(1 − f_r²) dt` over the burn
        // (Simpson's rule, the radius taken as linear to the insertion's),
        // a Newton step on its rate at the end, held within half and twice.
        let gained = horizontal_moment(&sol, rr, r_t);
        let dh = r_t * v_t - rr * vh;
        let rate = r_t * accel / (1.0 - t / tau) * sol.horizontal(t);
        if !(gained.is_finite() && rate > 0.0) {
            break;
        }
        let next = (t + (dh - gained) / rate).clamp(0.5 * t, 2.0 * t);
        if !next.is_finite() {
            break;
        }
        t = next;
    }
    out
}

/// Intervals of Simpson's rule over the burn (even; fixed: deterministic).
pub const SIMPSON: usize = 64;

impl Solution {
    /// The radial share of the thrust `t` seconds after it (gravity's
    /// share less the centrifugal term taken as linear to insertion),
    /// within ±1.
    pub fn radial(&self, t: f64) -> f64 {
        (self.a + self.b * t + self.c0 + (self.ct - self.c0) * t / self.t_go).clamp(-1.0, 1.0)
    }

    /// The horizontal share in the plane, `√(1 − f_r²)`.
    pub fn horizontal(&self, t: f64) -> f64 {
        let fr = self.radial(t);
        math::sqrt_pos(1.0 - fr * fr)
    }
}

/// The angular momentum (m²/s) solution `s`'s burn gives from radius `r`
/// to `r_t`: `∫ r(t)·a(t)·√(1 − f_r(t)²) dt` over the time to go, `r(t)`
/// linear, `a(t) = vₑ/(τ − t)` (Simpson's rule, [`SIMPSON`] intervals).
pub fn horizontal_moment(s: &Solution, r: f64, r_t: f64) -> f64 {
    let h = s.t_go / SIMPSON as f64;
    let f = |k: usize| {
        let t = h * k as f64;
        (r + (r_t - r) * t / s.t_go) * s.ve / (s.tau - t) * s.horizontal(t)
    };
    let inner: f64 = (1..SIMPSON).map(|k| f(k) * if k % 2 == 1 { 4.0 } else { 2.0 }).sum();
    h / 3.0 * (f(0) + inner + f(SIMPSON))
}

/// The thrust direction (unit, inertial) `since` seconds after solution
/// `s`, at `(r, v)` in the plane of normal `n`: the radial share
/// `A + B·t` plus the share holding gravity less the centrifugal term, the
/// velocity out of the plane taken out over the rest of the burn, the rest
/// along the horizontal in the plane.
pub fn direction(s: &Solution, since: f64, r: DVec3, v: DVec3, n: DVec3) -> DVec3 {
    let t = since.clamp(0.0, s.t_go);
    let fr = s.radial(t);
    let up = r.normalize();
    let along = n.cross(up).normalize();
    let left = s.ve * -math::ln(1.0 - (s.t_go - t).max(0.0) / s.tau);
    let out = if left > 1e-3 { (-v.dot(n) / left).clamp(-0.5, 0.5) } else { 0.0 };
    let fh = math::sqrt_pos(1.0 - fr * fr - out * out);
    (up * fr + n * out + along * fh).normalize()
}

/// One tick of the program (see the module): it moves `p` on and returns
/// what it commands.
pub fn step(x: &Inputs, p: &mut Program) -> Commands {
    let c = commands(x, p);
    p.throttle = c.throttle;
    if c.hold.is_some() {
        p.dir = c.hold;
    }
    c
}

/// The hold along `dir` at full throttle.
fn fly(dir: DVec3) -> Commands {
    Commands { hold: Some(dir), throttle: Some(1.0), ..Commands::default() }
}

/// [`step`]'s commands.
fn commands(x: &Inputs, p: &mut Program) -> Commands {
    if p.phase == Phase::Pad {
        if x.held {
            return Commands::default();
        }
        p.phase = Phase::Rise;
        p.liftoff = Some(x.t);
    }
    if !p.phase.flying() {
        return Commands::default();
    }
    let Some((r, v)) = x.rel else {
        // No navigation: nothing to steer on.
        p.phase = Phase::Short;
        return Commands::default();
    };
    let s = p.settings;
    let since = |e: Option<Epoch>| e.map_or(0.0, |e| x.t.seconds_since(e));
    let up = r.normalize();
    let ground = v - x.spin.cross(r);
    let along_ground = ground.try_normalize().unwrap_or(up);
    match p.phase {
        Phase::Rise => {
            if since(p.liftoff) < s.pitch_time {
                return fly(up);
            }
            let (rt, _) = s.target.insertion(x.mu, x.radius);
            let circular = math::sqrt_pos(x.mu / rt);
            p.heading = Some(heading(r, x.pole, x.spin.length(), s.target.inclination, circular, s.south));
            p.phase = Phase::PitchOver;
            p.pitched = Some(x.t);
            commands(x, p)
        }
        Phase::PitchOver => {
            let to = towards(r, x.pole, p.heading.unwrap_or(math::PI / 2.0));
            let dir = up * math::cos(s.pitch_angle) + to * math::sin(s.pitch_angle);
            let tilt = math::acos(along_ground.dot(up).clamp(-1.0, 1.0));
            if (tilt >= s.pitch_angle && ground.dot(to) > 0.0) || since(p.pitched) >= PITCH_LIMIT {
                p.phase = Phase::Turn;
            }
            fly(dir)
        }
        Phase::Turn => {
            if burning(x.view) {
                return jettison(x, p, fly(along_ground));
            }
            p.phase = Phase::Staging;
            (p.quiet_since, p.pressed) = (None, None);
            commands(x, p)
        }
        Phase::Staging => {
            if burning(x.view) {
                p.phase = Phase::Guided;
                p.solution = None;
                return commands(x, p);
            }
            let mut c = fly(along_ground);
            if !quiet(x.view) || x.settling {
                // A tail-off, or an ignition waiting to settle: wait for it.
                p.quiet_since = None;
                return c;
            }
            let quiet_since = *p.quiet_since.get_or_insert(x.t);
            let last = p.pressed.filter(|&e| e > quiet_since).unwrap_or(quiet_since);
            if x.t.seconds_since(last) >= s.stage_wait {
                if !x.stages_left {
                    p.phase = Phase::Short;
                    return Commands::default();
                }
                c.stage = true;
                p.pressed = Some(x.t);
            }
            c
        }
        Phase::Guided => guided(x, p, r, v),
        Phase::TailOff => {
            if quiet(x.view) {
                p.phase = Phase::Done;
                return Commands::default();
            }
            Commands { hold: p.dir, throttle: Some(0.0), ..Commands::default() }
        }
        Phase::Pad | Phase::Done | Phase::Manual | Phase::Short => Commands::default(),
    }
}

/// The guided phase's tick (see the module).
fn guided(x: &Inputs, p: &mut Program, r: DVec3, v: DVec3) -> Commands {
    let s = p.settings;
    if !burning(x.view) {
        // Its engines stopped on their own before the target: the next
        // stage, if any.
        p.phase = Phase::Staging;
        (p.quiet_since, p.pressed) = (None, None);
        return Commands { hold: p.dir, throttle: Some(1.0), ..Commands::default() };
    }
    let n = plane(r, v, x.pole, s.target.inclination);
    let insertion = s.target.insertion_at(x.mu, x.radius, s.fpa);
    let elapsed = p.solution.map(|(_, at)| x.t.seconds_since(at));
    let held = p.solution.zip(elapsed).is_some_and(|((sol, _), e)| sol.t_go - e <= s.freeze);
    if !held && elapsed.is_none_or(|e| e >= s.cycle) {
        let guess = p.solution.zip(elapsed).map_or(0.0, |((sol, _), e)| sol.t_go - e);
        if let Some(sol) = solve((r, v), n, x.mu, insertion, (x.accel, x.ve), guess) {
            p.solution = Some((sol, x.t));
        }
    }
    let dir = match p.solution {
        Some((sol, at)) => direction(&sol, x.t.seconds_since(at), r, v, n),
        None => v.normalize(),
    };
    // Cutoff on the target's energy: the speed its orbit has here, less
    // this tick's committed thrust.
    let left = s.target.speed_at(x.mu, x.radius, r.length()) - v.length();
    let tick = x.accel * x.dt;
    match last_ticks(left - x.level * tick, tick, x.tail, x.level, x.level_min) {
        None => {
            p.phase = Phase::TailOff;
            p.left = Some(left - x.level * (tick + x.tail));
            Commands { hold: p.dir.or(Some(dir)), throttle: Some(0.0), ..Commands::default() }
        }
        Some(u) => jettison(x, p, Commands { hold: Some(dir), throttle: Some(u), ..Commands::default() }),
    }
}

/// `c` with the next stage pressed when it is a jettison and the air no
/// longer heats what it covers ([`Settings::jettison`]), at most once a
/// [`Settings::stage_wait`].
fn jettison(x: &Inputs, p: &mut Program, mut c: Commands) -> Commands {
    let waited = p.pressed.is_none_or(|e| x.t.seconds_since(e) >= p.settings.stage_wait);
    if x.jettison && x.heating < p.settings.jettison && waited {
        c.stage = true;
        p.pressed = Some(x.t);
    }
    c
}

#[cfg(test)]
#[path = "ascent_tests.rs"]
mod tests;
