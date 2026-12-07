//! The system networks as netlists (D133; craft-data-model.md section 7):
//! one per domain, for any topology. Structure only: the solvers are
//! PHYSICS's (`docs/plans/brief-physics.md`).
//!
//! An **element** is anything with terminals: a node (a tank compartment's
//! volume, a bus, a computer) or a link (a line, a valve, a pump, a wire, a
//! joined port pair). A **net** is a set of terminals joined together: by a
//! route inside a part, or through a joined port pair's link. A fluid net
//! that holds a volume's terminal is that volume; one that holds none is a
//! manifold. Everything is numbered in build order, so the same craft file
//! gives the same network on every machine.

use super::types::{Domain, Role};

/// Who brings an element (indices into the build's parts, a part's
/// components, the build's joints).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    Part(u32),
    Component { part: u32, index: u32 },
    Joint(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// Unique in its network: `<part>/<element>`, `<part>:<component>/<element>`,
    /// or a joined port pair's `<part>.<surface>/<port>`.
    pub name: String,
    pub owner: Owner,
    /// The behaviour model that will run it.
    pub model: String,
    pub role: Role,
    /// Each terminal's name and the net it is on.
    pub terminals: Vec<(String, u32)>,
}

/// A net: (element, terminal index) pairs, in build order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub terminals: Vec<(u32, u32)>,
}

/// One domain's network.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub domain: Domain,
    pub elements: Vec<Element>,
    pub nets: Vec<Net>,
}

impl Network {
    /// The element named `name`.
    pub fn element(&self, name: &str) -> Option<u32> {
        self.elements.iter().position(|e| e.name == name).map(|i| i as u32)
    }

    /// The net of `element`'s `terminal`.
    pub fn net_of(&self, element: &str, terminal: &str) -> Option<u32> {
        let e = &self.elements[self.element(element)? as usize];
        e.terminals.iter().find(|t| t.0 == terminal).map(|t| t.1)
    }

    /// The elements with a terminal on `net`.
    pub fn elements_at(&self, net: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self.nets[net as usize].terminals.iter().map(|t| t.0).collect();
        out.dedup();
        out
    }

    /// Each net's island: nets joined through any element share one
    /// (numbered from 0 in net order).
    pub fn islands(&self) -> Vec<u32> {
        let mut uf = UnionFind::new(self.nets.len());
        for e in &self.elements {
            for w in e.terminals.windows(2) {
                uf.join(w[0].1 as usize, w[1].1 as usize);
            }
        }
        number(&mut uf, self.nets.len())
    }

    /// Whether two terminals are in one island.
    pub fn connected(&self, a: (&str, &str), b: (&str, &str)) -> bool {
        match (self.net_of(a.0, a.1), self.net_of(b.0, b.1)) {
            (Some(x), Some(y)) => {
                let islands = self.islands();
                islands[x as usize] == islands[y as usize]
            }
            _ => false,
        }
    }

    pub fn count(&self, role: Role) -> usize {
        self.elements.iter().filter(|e| e.role == role).count()
    }
}

/// Union-find over indices; the smaller root wins, so classes are the same
/// whatever the join order.
pub(crate) struct UnionFind(Vec<usize>);

impl UnionFind {
    pub fn new(n: usize) -> Self {
        UnionFind((0..n).collect())
    }

    pub fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        let (lo, hi) = (ra.min(rb), ra.max(rb));
        self.0[hi] = lo;
    }
}

/// Each index's class, numbered from 0 in order of first appearance.
fn number(uf: &mut UnionFind, n: usize) -> Vec<u32> {
    let mut id = vec![u32::MAX; n];
    let mut out = Vec::with_capacity(n);
    let mut next = 0;
    for i in 0..n {
        let r = uf.find(i);
        if id[r] == u32::MAX {
            id[r] = next;
            next += 1;
        }
        out.push(id[r]);
    }
    out
}

/// A terminal in a part's data: `<element>.<terminal>` of the part's own
/// elements, `<component>:<element>.<terminal>` of a component's (the
/// component by its name, or by the name of a slot that holds only it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TermRef {
    pub component: Option<String>,
    pub element: String,
    pub terminal: String,
}

impl TermRef {
    pub fn parse(s: &str) -> Result<TermRef, String> {
        let (component, rest) = match s.split_once(':') {
            Some((c, r)) => (Some(c.to_string()), r),
            None => (None, s),
        };
        let bad = || format!("terminal {s:?} is not `element.terminal` or `component:element.terminal`");
        let (element, terminal) = rest.split_once('.').ok_or_else(bad)?;
        if element.is_empty() || terminal.is_empty() || component.as_deref() == Some("") {
            return Err(bad());
        }
        Ok(TermRef { component, element: element.into(), terminal: terminal.into() })
    }
}

/// A network being built: elements are added, then terminals joined (the
/// build drafts every network; a solver's tests can draft one by hand).
pub struct Draft {
    domain: Domain,
    elements: Vec<(String, Owner, String, Role, Vec<String>)>,
    /// Each element's first terminal's flat index.
    first: Vec<usize>,
    joins: Vec<(usize, usize)>,
    terminals: usize,
}

impl Draft {
    pub fn new(domain: Domain) -> Self {
        Draft { domain, elements: Vec::new(), first: Vec::new(), joins: Vec::new(), terminals: 0 }
    }

    /// Adds an element; returns its index.
    pub fn add(&mut self, name: String, owner: Owner, model: &str, role: Role, terminals: &[String]) -> u32 {
        self.first.push(self.terminals);
        self.terminals += terminals.len();
        self.elements.push((name, owner, model.to_string(), role, terminals.to_vec()));
        (self.elements.len() - 1) as u32
    }

    /// The flat index of `element`'s terminal `name`.
    pub fn terminal(&self, element: u32, name: &str) -> Option<usize> {
        let e = &self.elements[element as usize];
        e.4.iter().position(|t| t == name).map(|i| self.first[element as usize] + i)
    }

    pub fn join(&mut self, a: usize, b: usize) {
        self.joins.push((a, b));
    }

    pub fn finish(self) -> Network {
        let mut uf = UnionFind::new(self.terminals);
        for &(a, b) in &self.joins {
            uf.join(a, b);
        }
        let net = number(&mut uf, self.terminals);
        let count = net.iter().map(|&n| n as usize + 1).max().unwrap_or(0);
        let mut nets = vec![Net::default(); count];
        let mut elements = Vec::with_capacity(self.elements.len());
        for (k, (name, owner, model, role, terms)) in self.elements.into_iter().enumerate() {
            let first = self.first[k];
            let terminals = (terms.into_iter().enumerate())
                .map(|(i, t)| {
                    let n = net[first + i];
                    nets[n as usize].terminals.push((k as u32, i as u32));
                    (t, n)
                })
                .collect();
            elements.push(Element { name, owner, model, role, terminals });
        }
        Network { domain: self.domain, elements, nets }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// A tank, a valve and a chamber in series, and a loose vent: nets and
    /// islands as drawn.
    #[test]
    fn nets_and_islands() {
        let mut d = Draft::new(Domain::Fluids);
        let tank = d.add("tank/lower".into(), Owner::Part(0), "volume", Role::Node, &s(&["outlet", "vent"]));
        let valve = d.add(
            "engine:v/valve".into(),
            Owner::Component { part: 1, index: 0 },
            "valve",
            Role::Link,
            &s(&["in", "out"]),
        );
        let chamber = d.add("engine/chamber".into(), Owner::Part(1), "chamber", Role::Node, &s(&["ox_in"]));
        let other = d.add("x/y".into(), Owner::Part(2), "volume", Role::Node, &s(&["outlet"]));
        let t = |e, n| d.terminal(e, n).unwrap();
        let (a, b, c, e) = (t(tank, "outlet"), t(valve, "in"), t(valve, "out"), t(chamber, "ox_in"));
        d.join(c, e);
        d.join(a, b);
        assert_eq!(d.terminal(tank, "nope"), None);
        let n = d.finish();
        assert_eq!(n.nets.len(), 4, "outlet+in, vent, out+ox_in, the other outlet");
        assert_eq!(n.net_of("tank/lower", "outlet"), Some(0));
        assert_eq!(n.net_of("tank/lower", "vent"), Some(1));
        assert_eq!(n.net_of("engine:v/valve", "in"), Some(0));
        assert_eq!(n.net_of("engine/chamber", "ox_in"), n.net_of("engine:v/valve", "out"));
        assert_eq!(n.elements_at(0), vec![tank, valve]);
        assert_eq!(n.islands(), vec![0, 0, 0, 1]);
        assert!(n.connected(("tank/lower", "vent"), ("engine/chamber", "ox_in")));
        assert!(!n.connected(("tank/lower", "vent"), ("x/y", "outlet")));
        assert_eq!((n.count(Role::Node), n.count(Role::Link)), (3, 1));
        let _ = other;
    }

    #[test]
    fn terminal_references() {
        let r = TermRef::parse("lower.outlet").unwrap();
        assert_eq!((r.component, r.element.as_str(), r.terminal.as_str()), (None, "lower", "outlet"));
        let r = TermRef::parse("ox_valve:valve.in").unwrap();
        assert_eq!(r.component.as_deref(), Some("ox_valve"));
        for bad in ["lower", ".outlet", "lower.", ":valve.in", "v:valve"] {
            assert!(TermRef::parse(bad).is_err(), "{bad}");
        }
    }
}
