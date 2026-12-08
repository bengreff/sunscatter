# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["CoolProp==8.1.0", "cea==3.3.4", "numpy==2.5.5"]
# ///
"""Generates data/tables/: fluid property tables (CoolProp 8.1.0) and combustion tables (NASA CEA 3.3.4).

Run:  uv run tools/tables/gen.py [fluids] [cea]      (both when no argument; from the repo root)

The committed files are the truth (network-solvers.md section 1.3, rule 7): `sim::props` reads them with
libm only, and its hash test pins the bits it computes from them on every machine. This script need not
be reproducible bit for bit (CoolProp's own outputs differ between machines, measured 2026-12-07).

Fluid tables (`sim::props`): cubic Hermite in one axis (value and derivative per node, f64) and bicubic
Hermite in two (value, x-slope, y-slope and cross slope per node, scaled to unit cells, f32). Derivatives
are central differences of CoolProp's equation of state with the phase imposed (no flash at a node).
  sat  1-D in T, saturation: ln p, rho_l, ln rho_v, u_l, u_v, mu_l
  vap  2-D (T, ln(rho / rho_v,sat(min(T, T_hi)))): low-density gas and vapour, single phase: p, u
  gas  2-D (ln T, ln rho) above 1.02 T_c (helium: everywhere): p, u
  liq  2-D (T, p - p_sat(T)): compressed liquid: rho, u
A liquid fuel without an equation of state (RP-1, network-solvers.md 13.4, answer 44) is data: published
curves at one pressure (density, vapour pressure) and a reference fluid's equation of state for the
pressure dependence and the curves nobody published, at the same reduced temperature (labelled E).

Combustion tables (`sim::net::engine`, the CEA placeholder for CRUCIBLE): per propellant pair, against
ln Pc, O/F and the enthalpy added to the reactants, for equilibrium and frozen-at-the-throat expansion, at
fixed stations (chamber, throat, subsonic and supersonic area ratios): T, p/Pc, molar mass, gamma_s,
Isp in vacuum (m/s), cp, mu, Pr; and c*. Stored f32.
"""
import json
import math
import os
import random
import struct
import sys

import CoolProp.CoolProp as CP

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "data", "tables")
VERSIONS = {"CoolProp": "8.1.0", "cea": "3.3.4"}
P_USE = 50e6  # Pa: the highest pressure in use (COPVs about 30 MPa, pump outlets about 15 MPa)


def fnv(data):
    h = 0xCBF29CE484222325
    for b in data:
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def write_bin(name, values, f32):
    data = struct.pack(f"<{len(values)}{'f' if f32 else 'd'}", *values)
    with open(os.path.join(OUT, name), "wb") as fh:
        fh.write(data)
    return {"file": name, "fnv": fnv(data), "bytes": len(data)}


# ---------------------------------------------------------------------------------------------------------
# Fluids
# ---------------------------------------------------------------------------------------------------------


class Eos:
    """CoolProp's HEOS for one fluid, with helpers that impose the phase."""

    def __init__(self, fluid):
        self.fluid = fluid
        self.st = CP.AbstractState("HEOS", fluid)
        self.tc = CP.PropsSI("Tcrit", fluid)
        self.pc = CP.PropsSI("pcrit", fluid)
        self.ttp = CP.PropsSI("Ttriple", fluid)
        self.m = CP.PropsSI("M", fluid)

    def sat(self, t):
        s = self.st
        s.unspecify_phase()
        s.update(CP.QT_INPUTS, 0.0, t)
        p, rl, ul, mul = s.p(), s.rhomass(), s.umass(), s.viscosity()
        s.update(CP.QT_INPUTS, 1.0, t)
        return {"lnp": math.log(p), "rhol": rl, "lnrhov": math.log(s.rhomass()), "ul": ul, "uv": s.umass(), "mul": mul}

    def dt(self, t, rho, phase):
        s = self.st
        s.specify_phase(phase)
        s.update(CP.DmassT_INPUTS, rho, t)
        out = {"p": s.p(), "u": s.umass()}
        s.unspecify_phase()
        return out

    def pt_liq(self, p, t):
        s = self.st
        s.specify_phase(CP.iphase_liquid)
        s.update(CP.PT_INPUTS, p, t)
        out = {"rho": s.rhomass(), "u": s.umass(), "h": s.hmass(), "cp": s.cpmass(), "mu": s.viscosity()}
        s.unspecify_phase()
        return out


def t1_table(f, props, x0, x1, n):
    """1-D cubic Hermite: node-major (value, d/dx) per prop; f64."""
    dx = (x1 - x0) / (n - 1)
    h = dx * 1e-3
    vals = []
    for i in range(n):
        x = x0 + i * dx
        c = f(x)
        if i == 0:
            a, b = f(x + h), f(x + 2 * h)
            d = {k: (-3 * c[k] + 4 * a[k] - b[k]) / (2 * h) for k in props}
        elif i == n - 1:
            a, b = f(x - h), f(x - 2 * h)
            d = {k: (3 * c[k] - 4 * a[k] + b[k]) / (2 * h) for k in props}
        else:
            a, b = f(x + h), f(x - h)
            d = {k: (a[k] - b[k]) / (2 * h) for k in props}
        for k in props:
            vals += [c[k], d[k]]
    return {"x0": x0, "dx": dx, "nx": n}, vals


def t2_table(g, props, x0, x1, nx, y0, y1, ny):
    """2-D bicubic Hermite: [j][i][prop] (f, f_x dx, f_y dy, f_xy dx dy); f32."""
    dx, dy = (x1 - x0) / (nx - 1), (y1 - y0) / (ny - 1)
    hx, hy = dx * 1e-3, dy * 1e-3
    vals = []
    for j in range(ny):
        for i in range(nx):
            x, y = x0 + i * dx, y0 + j * dy
            # One-sided only where the box would leave the table's x range (the y range is always open).
            sx = 0.0 if 0 < i < nx - 1 else (hx if i == 0 else -hx)
            xc = x + sx
            c = g(x, y)
            xp, xm = g(xc + hx, y), g(xc - hx, y)
            yp, ym = g(x, y + hy), g(x, y - hy)
            pp, pm = g(xc + hx, y + hy), g(xc + hx, y - hy)
            mp, mm = g(xc - hx, y + hy), g(xc - hx, y - hy)
            for k in props:
                fx = (xp[k] - xm[k]) / (2 * hx)
                fy = (yp[k] - ym[k]) / (2 * hy)
                fxy = (pp[k] - pm[k] - mp[k] + mm[k]) / (4 * hx * hy)
                vals += [c[k], fx * dx, fy * dy, fxy * dx * dy]
    return {"x0": x0, "dx": dx, "nx": nx, "y0": y0, "dy": dy, "ny": ny}, vals


def eos_fluid(name, fluid, t_hi, sat_n, vap, gas, liq, t_max, source):
    """A fluid with a reference equation of state: its tables and golden points."""
    e = Eos(fluid)
    tables, goldens = [], []
    rng = random.Random(f"{name}-goldens")
    ref = {}
    if sat_n:
        hdr, vals = t1_table(e.sat, ["lnp", "rhol", "lnrhov", "ul", "uv", "mul"], e.ttp + 0.04, t_hi, sat_n)
        tables.append({"kind": Ident("Sat"), "x": Ident("T"), "y": Ident("None"), "props": ["lnp", "rhol", "lnrhov", "ul", "uv", "mul"], **hdr,
                       **write_bin(f"{name}_sat.bin", vals, False)})
        for _ in range(40):
            t = rng.uniform(e.ttp + 0.1, t_hi - 0.1)
            s = e.sat(t)
            goldens.append({"fluid": name, "what": Ident("Sat"), "x": t, "y": 0.0,
                            "values": [math.exp(s["lnp"]), s["rhol"], math.exp(s["lnrhov"]), s["ul"], s["uv"]]})
        ref["rhov_hi"] = math.exp(e.sat(t_hi)["lnrhov"])

    # The vapour table's reference density: rho_v,sat(T) up to T_hi, then ln rho_v,sat continued with its
    # slope at T_hi (the sat table's last stored slope), so the table's coordinates have no kink there.
    s_hi = 0.0
    if sat_n:
        dx_sat = (t_hi - (e.ttp + 0.04)) / (sat_n - 1)
        hh = dx_sat * 1e-3
        a, b, c = e.sat(t_hi)["lnrhov"], e.sat(t_hi - hh)["lnrhov"], e.sat(t_hi - 2 * hh)["lnrhov"]
        s_hi = (3 * a - 4 * b + c) / (2 * hh)

    def rhov(t):
        if t <= t_hi:
            return math.exp(e.sat(t)["lnrhov"])
        return math.exp(e.sat(t_hi)["lnrhov"] + s_hi * (t - t_hi))

    if vap:
        nx, ny, t_end = vap
        y0 = math.log(1e-6)
        g = lambda t, y: e.dt(t, rhov(t) * math.exp(y), CP.iphase_gas)
        hdr, vals = t2_table(g, ["p", "u"], e.ttp + 0.04, t_end, nx, y0, 0.0, ny)
        tables.append({"kind": Ident("Vap"), "x": Ident("T"), "y": Ident("LnRhoOverVapSat"), "props": ["p", "u"], **hdr, **write_bin(f"{name}_vap.bin", vals, True)})
        for _ in range(100):
            t = rng.uniform(e.ttp + 0.1, t_end)
            rho = rhov(t) * math.exp(rng.uniform(y0, -0.02))
            v = e.dt(t, rho, CP.iphase_gas)
            goldens.append({"fluid": name, "what": Ident("Gas"), "x": t, "y": rho, "values": [v["p"], v["u"]]})
    if gas:
        t0, nx, rho0, rho1, ny = gas
        g = lambda lt, lr: e.dt(math.exp(lt), math.exp(lr), CP.iphase_supercritical_gas)
        hdr, vals = t2_table(g, ["p", "u"], math.log(t0), math.log(t_max), nx, math.log(rho0), math.log(rho1), ny)
        tables.append({"kind": Ident("Gas"), "x": Ident("LnT"), "y": Ident("LnRho"), "props": ["p", "u"], **hdr, **write_bin(f"{name}_gas.bin", vals, True)})
        for _ in range(300):
            t = math.exp(rng.uniform(math.log(t0), math.log(t_max)))
            rho = math.exp(rng.uniform(math.log(rho0), math.log(rho1)))
            v = e.dt(t, rho, CP.iphase_supercritical_gas)
            if v["p"] > P_USE:  # the error is quoted over the states in use
                continue
            goldens.append({"fluid": name, "what": Ident("Gas"), "x": t, "y": rho, "values": [v["p"], v["u"]]})
    if liq:
        t0, t1, nx, dp1, ny = liq
        g = lambda t, dp: e.pt_liq(math.exp(e.sat(t)["lnp"]) + dp, t)
        hdr, vals = t2_table(g, ["rho", "u"], t0, t1, nx, 0.0, dp1, ny)
        tables.append({"kind": Ident("Liq"), "x": Ident("T"), "y": Ident("DpOverSat"), "props": ["rho", "u"], **hdr, **write_bin(f"{name}_liq.bin", vals, True)})
        for _ in range(100):
            t = rng.uniform(t0, t1)
            p = math.exp(e.sat(t)["lnp"]) + rng.uniform(1e3, dp1)
            v = e.pt_liq(p, t)
            goldens.append({"fluid": name, "what": Ident("Liq"), "x": t, "y": p, "values": [v["rho"], v["u"]]})
    fluid_hdr = {"name": name, "source": source, "molar_mass": e.m, "t_crit": e.tc, "p_crit": e.pc,
                 "t_triple": e.ttp, "t_hi": float(t_hi), "rho_v_hi": ref.get("rhov_hi", 0.0), "tables": tables}
    return fluid_hdr, goldens


def interp_lnp(points, t):
    """Vapour pressure from (T, p) points: ln p linear in 1/T, held at the ends."""
    if t <= points[0][0]:
        return math.log(points[0][1])
    for (ta, pa), (tb, pb) in zip(points, points[1:]):
        if t <= tb:
            w = (1 / t - 1 / ta) / (1 / tb - 1 / ta)
            return math.log(pa) + w * (math.log(pb) - math.log(pa))
    return math.log(points[-1][1])


def interp_lin(points, t):
    if t <= points[0][0]:
        (ta, a), (tb, b) = points[0], points[1]
    elif t >= points[-1][0]:
        (ta, a), (tb, b) = points[-2], points[-1]
    else:
        for (ta, a), (tb, b) in zip(points, points[1:]):
            if t <= tb:
                break
    return a + (b - a) * (t - ta) / (tb - ta)


def curve_fluid(name, fuel, t0, t1, nx, dp1, ny, source):
    """A liquid fuel class instance (answer 44): published curves at p0 plus a reference EOS (E)."""
    ref = Eos(fuel["reference"])
    p0 = fuel["p0"]
    t_min_ref = ref.ttp + 8.0

    def tr(t):  # corresponding temperature in the reference fluid (same T/Tc), held above its triple point
        return max(t * ref.tc / fuel["t_crit"], t_min_ref)

    dens = fuel["density"]
    t_hi_pub = dens[-1][0]
    # Above the last published density, the reference fluid's shape scaled to meet it (E).
    k_hi = interp_lin(dens, t_hi_pub) / ref.pt_liq(p0, tr(t_hi_pub))["rho"]

    def rho0(t):
        return interp_lin(dens, t) if t <= t_hi_pub else k_hi * ref.pt_liq(p0, tr(t))["rho"]

    t_ref = 298.15
    # h0(T) = integral of the reference fluid's cp at the corresponding temperature (E), zero at 298.15 K:
    # cp on a 0.5 K grid, linear between nodes, integrated exactly (so h0 is smooth for the slopes).
    grid = [t0 - 2.0 + 0.5 * k for k in range(int((t1 - t0 + 4.0) / 0.5) + 1)]
    cps = [ref.pt_liq(p0, tr(x))["cp"] for x in grid]
    cum = [0.0]
    for k in range(len(grid) - 1):
        cum.append(cum[-1] + 0.25 * (cps[k] + cps[k + 1]))

    def cint(t):
        k = min(max(int((t - grid[0]) / 0.5), 0), len(grid) - 2)
        s = t - grid[k]
        slope = (cps[k + 1] - cps[k]) / 0.5
        return cum[k] + cps[k] * s + 0.5 * slope * s * s

    def h0(t):
        return cint(t) - cint(t_ref)

    def sat(t):
        lnp = interp_lnp(fuel["vapour_pressure"], t)
        r = rho0(t)
        return {"lnp": lnp, "rhol": r, "lnrhov": math.log(math.exp(lnp) * fuel["molar_mass"] / (8.314462618 * t)),
                "ul": h0(t) - p0 / r, "uv": h0(t) - p0 / r + fuel["latent_heat"], "mul": ref.pt_liq(p0, tr(t))["mu"]}

    def liq(t, dp):
        p = math.exp(interp_lnp(fuel["vapour_pressure"], t)) + dp
        a, b = ref.pt_liq(p, tr(t)), ref.pt_liq(p0, tr(t))
        rho = rho0(t) * a["rho"] / b["rho"]
        h = h0(t) + (a["h"] - b["h"])
        return {"rho": rho, "u": h - p / rho}

    props = ["lnp", "rhol", "lnrhov", "ul", "uv", "mul"]
    tables = []
    hdr, vals = t1_table(sat, props, t0, t1, nx)
    tables.append({"kind": Ident("Sat"), "x": Ident("T"), "y": Ident("None"), "props": props, **hdr, **write_bin(f"{name}_sat.bin", vals, False)})
    hdr, vals = t2_table(liq, ["rho", "u"], t0, t1, nx, 0.0, dp1, ny)
    tables.append({"kind": Ident("Liq"), "x": Ident("T"), "y": Ident("DpOverSat"), "props": ["rho", "u"], **hdr, **write_bin(f"{name}_liq.bin", vals, True)})
    rng = random.Random(f"{name}-goldens")
    goldens = []
    for _ in range(60):
        t = rng.uniform(t0, t1)
        p = math.exp(interp_lnp(fuel["vapour_pressure"], t)) + rng.uniform(1e3, dp1)
        v = liq(t, p - math.exp(interp_lnp(fuel["vapour_pressure"], t)))
        goldens.append({"fluid": name, "what": Ident("Liq"), "x": t, "y": p, "values": [v["rho"], v["u"]]})
    fluid_hdr = {"name": name, "source": source, "molar_mass": fuel["molar_mass"], "t_crit": fuel["t_crit"], "p_crit": fuel["p_crit"],
                 "t_triple": fuel["t_freeze"], "t_hi": t1, "rho_v_hi": 0.0, "tables": tables}
    return fluid_hdr, goldens


# RP-1, the first instance of the liquid-fuel class. Published: density at 1 atm and vapour pressure
# (data/fluids.ron's sourced tables: MIL-DTL-25576, Huber, Lemmon, Ott & Bruno 2009); critical point and
# molar mass (Huber 2009, the NIST surrogate). Everything else is n-dodecane's at the same reduced temperature (E).
RP1 = {
    "reference": "n-Dodecane",
    "p0": 101325.0,
    "molar_mass": 0.1635,
    "t_crit": 677.0,
    "p_crit": 2.21e6,
    "t_freeze": 225.0,
    "latent_heat": 246.0e3,
    "density": [(225.0, 854.0), (250.0, 836.0), (266.0, 825.0), (288.7, 808.1), (300.0, 800.0), (350.0, 764.0), (400.0, 727.0)],
    "vapour_pressure": [(250.0, 20.0), (300.0, 300.0), (350.0, 2500.0), (400.0, 12000.0), (489.0, 101325.0)],
}


def gen_fluids():
    fluids, goldens = [], []
    # Helium: gas everywhere in use (T_c 5.2 K).
    f, g = eos_fluid("helium", "Helium", 0, 0, None, (10.0, 120, 1e-4, 300.0, 110), None, 1000.0,
                     "CoolProp 8.1.0 HEOS (Ortiz-Vega, Hall, Holste, Lemmon 2013)")
    fluids.append(f); goldens += g
    # Nitrogen: a pressurant; no liquid table.
    f, g = eos_fluid("nitrogen", "Nitrogen", 122.0, 160, (90, 90, 1.05 * 126.192), (1.02 * 126.192, 100, 1e-3, 500.0, 110), None, 1000.0,
                     "CoolProp 8.1.0 HEOS (Span, Lemmon, Jacobsen, Wagner, Yokozeki 2000)")
    fluids.append(f); goldens += g
    # Oxygen: liquid (LOX), its vapour in an ullage, and gas.
    f, g = eos_fluid("oxygen", "Oxygen", 150.0, 200, (90, 90, 1.05 * 154.581), (1.02 * 154.581, 100, 1e-3, 600.0, 110),
                     (54.4, 140.0, 86, 30e6, 31), 1000.0, "CoolProp 8.1.0 HEOS (Schmidt and Wagner 1985)")
    fluids.append(f); goldens += g
    f, g = curve_fluid("rp-1", RP1, 230.0, 600.0, 75, 30e6, 31,
                       "liquid-fuel class (E): density and vapour pressure from data/fluids.ron (MIL-DTL-25576; Huber et al. 2009); "
                       "compressibility, heat capacity and viscosity from CoolProp 8.1.0 n-dodecane at the same reduced temperature")
    fluids.append(f); goldens += g
    return fluids, goldens


# ---------------------------------------------------------------------------------------------------------
# Combustion (CEA 3.3.4)
# ---------------------------------------------------------------------------------------------------------

def gen_cea():
    import numpy as np
    import cea

    pc_bar = [math.exp(math.log(2.0) + i * (math.log(200.0) - math.log(2.0)) / 10) for i in range(11)]
    of = [round(1.6 + 0.1 * i, 10) for i in range(19)]
    dh = [-100e3, 0.0, 250e3]
    subar = [4.0, 2.0, 1.3]
    supar = [1.5, 2.0, 3.0, 5.0, 8.0, 12.0, 16.0, 20.0, 30.0, 45.0, 60.0, 80.0, 100.0, 150.0]
    models = ["Equilibrium", "FrozenThroat"]
    fields = ["T", "p_over_pc", "molar_mass", "gamma_s", "isp_vac", "cp", "mu", "pr"]
    t_reac = np.array([298.15, 90.17])

    reac = cea.Mixture(["RP-1", "O2(L)"])
    prod = cea.Mixture(["RP-1", "O2(L)"], products_from_reactants=True)
    solver = cea.RocketSolver(prod, reactants=reac, transport=True)
    sol = cea.RocketSolution(solver)
    solver_fr = cea.RocketSolver(prod, reactants=reac)  # 3.3.4: frozen with transport does not converge
    sol_fr = cea.RocketSolution(solver_fr)

    def point(p, r, d, model, sub, sup):
        w = reac.of_ratio_to_weights(np.array([0.0, 1.0]), np.array([1.0, 0.0]), r)
        h = reac.calc_property(cea.ENTHALPY, w, t_reac)
        kw = dict(subar=sub, supar=sup, iac=True, hc=h / cea.R + d / cea.R)
        solver.solve(sol, w, p, **kw)
        if not sol.converged or sol.num_pts != 2 + len(sub) + len(sup):
            return None
        def row(s, i, frozen):
            cp = s.cp_fr[i] if frozen else s.cp_eq[i]
            k = min(i, sol.num_pts - 1)
            return [s.T[i], s.P[i] / p, s.MW[i] * 1e-3, s.gamma_s[i], s.Isp_vacuum[i], cp * 1e3, sol.viscosity[k] * 1e-4, sol.Pr_eq[k]]
        eq = [row(sol, i, False) for i in range(sol.num_pts)]
        cstar = sol.c_star[0]
        if model == "FrozenThroat":
            solver_fr.solve(sol_fr, w, p, n_frz=2, **kw)
            if not sol_fr.converged or sol_fr.num_pts != 2 + len(sup):
                return None
            fr = [row(sol_fr, i, i >= 1) for i in range(sol_fr.num_pts)]
            eq = fr[:2] + eq[2:2 + len(sub)] + fr[2:]
            cstar = sol_fr.c_star[0]
        return cstar, eq

    vals, fails = [], []
    for m in models:
        for d in dh:
            for r in of:
                for p in pc_bar:
                    res = point(p, r, d, m, subar, supar)
                    if res is None:
                        fails.append((m, d, r, p))
                        res = (float("nan"), [[float("nan")] * len(fields)] * (2 + len(subar) + len(supar)))
                    vals.append(res[0])
                    for st in res[1]:
                        vals += st
    if fails:
        print("CEA failures:", fails)
    hdr = {"name": "lox_rp1", "oxidizer": "oxygen", "fuel": "rp-1",
           "reactants": "CEA 3.3.4 'O2(L)' at 90.17 K and 'RP-1' (C1H1.9423) at 298.15 K; dh is enthalpy added per kg of mixture",
           "ox_ref_t": 90.17, "fuel_ref_t": 298.15,
           "pc": [x * 1e5 for x in pc_bar], "of": of, "dh": dh,
           "stations": [0.0, 1.0] + [-a for a in subar] + supar, "models": models, "fields": fields,
           **write_bin("lox_rp1.bin", vals, True)}
    # Golden points: off the nodes, straight from CEA (equilibrium; the throat and area ratio 60).
    rng = random.Random("lox_rp1-goldens")
    goldens = []
    for _ in range(30):
        p = math.exp(rng.uniform(math.log(3.0), math.log(150.0)))
        r = rng.uniform(1.8, 3.2)
        d = rng.choice([0.0, rng.uniform(-80e3, 200e3)])
        m = rng.choice(models)
        res = point(p, r, d, m, [2.0], [60.0])
        if res is None:
            continue
        cstar, rows = res
        goldens.append({"fluid": "lox_rp1", "what": Ident(m), "x": p * 1e5, "y": r, "values": [d, cstar, rows[0][0], rows[-1][4], rows[-1][1]]})
    return hdr, goldens, len(fails)


# ---------------------------------------------------------------------------------------------------------

class Ident(str):
    """An enum variant: written bare in RON."""


def ron(v, ind=0):
    """A small RON writer: dicts with identifier keys as structs, lists, strings, numbers, `Ident`s."""
    pad = "    " * (ind + 1)
    if hasattr(v, "item"):  # a numpy scalar
        v = v.item()
    if isinstance(v, dict):
        items = [f"{pad}{k}: {ron(x, ind + 1)}," for k, x in v.items()]
        return "(\n" + "\n".join(items) + "\n" + "    " * ind + ")"
    if isinstance(v, list):
        if all(isinstance(x, (int, float)) for x in v):
            return "[" + ", ".join(ron(x) for x in v) + "]"
        if all(isinstance(x, str) and not isinstance(x, Ident) for x in v):
            return "[" + ", ".join(ron(x) for x in v) + "]"
        return "[\n" + "\n".join(f"{pad}{ron(x, ind + 1)}," for x in v) + "\n" + "    " * ind + "]"
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, float):
        return repr(v) if math.isfinite(v) else "0.0"
    if isinstance(v, Ident):
        return str(v)
    return json.dumps(v)


def main():
    os.makedirs(OUT, exist_ok=True)
    fluids, gf = gen_fluids()
    hdr, gc, fails = gen_cea()
    print(f"CEA: {fails} failed points")
    body = {"generator": "tools/tables/gen.py", "versions": VERSIONS, "fluids": fluids, "combustion": [hdr]}
    with open(os.path.join(OUT, "manifest.ron"), "w") as fh:
        fh.write("// Generated by tools/tables/gen.py (uv run tools/tables/gen.py); do not edit. The tables beside it are\n"
                 "// the truth (network-solvers.md section 13); `fnv` is FNV-1a 64 of each file's bytes, checked on load.\n")
        fh.write(ron(body) + "\n")
    with open(os.path.join(OUT, "goldens.ron"), "w") as fh:
        fh.write("// Generated by tools/tables/gen.py: points off the nodes with the generator's own values (CoolProp, CEA)\n"
                 "// for sim::props's and sim::net::engine's golden tests.\n")
        fh.write(ron({"fluids": gf, "combustion": gc}) + "\n")
    total = sum(t["bytes"] for f in fluids for t in f["tables"]) + hdr["bytes"]
    print(f"tables: {total} bytes")


main()
