// SPDX-License-Identifier: GPL-2.0-or-later
//! Compares a layout's circuit with a netlist, in two parts. First, [`same`]
//! looks for a way to pair up everything exactly: that is the verdict. Only if
//! there is none, [`Search`] pairs up as much as it can, to say what differs.

use crate::{Circuit, Netlist};
use iclp_db::LabelId;
use iclp_tech::Technology;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

/// How far a size may be off, as a fraction.
const TOLERANCE: f64 = 0.01;
/// How much work to spend on guesses about things that look the same: guesses
/// times wires and transistors. This takes about two seconds.
const MOST_WORK: usize = 1_500_000;

/// The result of comparing a layout with a netlist.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// What differs. If there is nothing, the two are the same circuit.
    pub differences: Vec<Difference>,
    /// How many transistors of each kind there are: the name of the kind, and
    /// the numbers in the layout and in the netlist.
    pub counts: Vec<(String, usize, usize)>,
    /// Anything else worth knowing, in sentences.
    pub notes: Vec<String>,
    /// What belongs together, as far as that is known.
    pub pairs: Pairs,
}

/// Which wires and transistors of a layout are which of the netlist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pairs {
    /// Wires: the one in the layout, and the one in the netlist. If wires are
    /// joined that shouldn't be, or apart, then one can come up more than once.
    pub nets: Vec<(usize, usize)>,
    /// Transistors: those in the layout, and those in the netlist. There are
    /// several if they work as one.
    pub transistors: Vec<(Vec<usize>, Vec<usize>)>,
}

/// The wires and parts of a netlist that a [`Difference`] is about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    /// The wires.
    pub nets: Vec<usize>,
    /// The transistors.
    pub parts: Vec<usize>,
}

/// One thing that differs, with where to look in the layout.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// What kind of difference it is.
    pub kind: Kind,
    /// What is different, in a sentence.
    pub title: String,
    /// What to do about it.
    pub advice: String,
    /// The wires in the layout that it is about.
    pub nets: Vec<usize>,
    /// The transistors in the layout that it is about.
    pub transistors: Vec<usize>,
    /// Two names on a wire that shouldn't be joined.
    pub labels: Option<(LabelId, LabelId)>,
    /// What it is about in the netlist.
    pub wanted: Wanted,
}

/// A kind of [`Difference`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Wires that should be separate are joined.
    Joined,
    /// One wire is in several parts.
    Apart,
    /// No wire has the name of a pin.
    NoPin,
    /// There is a pin too many.
    ExtraPin,
    /// A transistor isn't there.
    Missing,
    /// There is a transistor too many.
    Extra,
    /// A transistor goes to the wrong wire.
    Wrong,
    /// A transistor has another width or length.
    Size,
    /// Something else is connected differently.
    Other,
}

/// A transistor in a chain, or several side by side that act as one.
#[derive(Debug, Clone)]
struct Link {
    gate: usize,
    parts: Vec<usize>,
    width: Option<f64>,
    length: Option<f64>,
}

/// Transistors in a chain with nothing else on the wires between them. In which
/// order they come makes no difference to what they do.
#[derive(Debug, Clone)]
struct Chain {
    device: usize,
    links: Vec<Link>,
    ends: [usize; 2],
}

/// One of the two circuits.
#[derive(Debug, Clone)]
struct Side {
    /// The name that each wire is known by on both sides.
    known: Vec<Option<usize>>,
    chains: Vec<Chain>,
}

impl Side {
    fn new(parts: impl Iterator<Item = Chain>, known: Vec<Option<usize>>) -> Side {
        Side {
            known,
            chains: parts.collect(),
        }
    }

    /// Puts transistors side by side together, and those in a chain.
    /// `keep` says which wires have to stay.
    fn reduce(&mut self, keep: &[bool]) {
        loop {
            let before = self.chains.len();
            self.reduce_parallel();
            self.reduce_series(keep);
            if self.chains.len() == before {
                return;
            }
        }
    }

    fn reduce_parallel(&mut self) {
        let mut seen: HashMap<_, usize> = HashMap::new();
        let mut out: Vec<Chain> = Vec::new();
        for mut c in std::mem::take(&mut self.chains) {
            c.ends.sort();
            let nm = |v: Option<f64>| v.map(|v| v.round() as i64);
            c.links.sort_by_key(|l| (l.gate, nm(l.length)));
            let links: Vec<_> = c.links.iter().map(|l| (l.gate, nm(l.length))).collect();
            match seen.entry((c.device, c.ends, links)) {
                std::collections::hash_map::Entry::Occupied(at) => {
                    for (a, b) in out[*at.get()].links.iter_mut().zip(c.links) {
                        a.parts.extend(b.parts);
                        a.width = a.width.zip(b.width).map(|(a, b)| a + b);
                    }
                }
                std::collections::hash_map::Entry::Vacant(free) => {
                    free.insert(out.len());
                    out.push(c);
                }
            }
        }
        self.chains = out;
    }

    fn reduce_series(&mut self, keep: &[bool]) {
        let mut on: Vec<Vec<usize>> = vec![Vec::new(); keep.len()];
        let mut has_gate = vec![false; keep.len()];
        for (i, c) in self.chains.iter().enumerate() {
            on[c.ends[0]].push(i);
            on[c.ends[1]].push(i);
            for l in &c.links {
                has_gate[l.gate] = true;
            }
        }
        // Where each chain has gone.
        let mut now: Vec<usize> = (0..self.chains.len()).collect();
        let find = |now: &[usize], mut i: usize| {
            while now[i] != i {
                i = now[i];
            }
            i
        };
        let mut gone = vec![false; self.chains.len()];
        for net in 0..keep.len() {
            let &[a, b] = &on[net][..] else { continue };
            let (a, b) = (find(&now, a), find(&now, b));
            if keep[net] || has_gate[net] || a == b {
                continue;
            }
            if self.chains[a].device != self.chains[b].device {
                continue;
            }
            let other = |c: &Chain| c.ends[usize::from(c.ends[0] == net)];
            let ends = [other(&self.chains[a]), other(&self.chains[b])];
            let links = std::mem::take(&mut self.chains[b].links);
            self.chains[a].links.extend(links);
            self.chains[a].ends = ends;
            now[b] = a;
            gone[b] = true;
        }
        let mut gone = gone.into_iter();
        self.chains.retain(|_| !gone.next().unwrap_or(false));
    }
}

fn hash(value: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// The colours of the wires and the chains of one side. Things with different
/// colours can't be a pair.
#[derive(Clone)]
struct Colors {
    nets: Vec<u64>,
    chains: Vec<u64>,
}

impl Colors {
    fn new(side: &Side, sizes: bool) -> Colors {
        let nm = |v: Option<f64>| v.map(|v| v.round() as i64);
        Colors {
            nets: side.known.iter().map(hash).collect(),
            chains: side
                .chains
                .iter()
                .map(|c| {
                    let mut links: Vec<_> = c
                        .links
                        .iter()
                        .filter(|_| sizes)
                        .map(|l| (nm(l.width), nm(l.length)))
                        .collect();
                    links.sort();
                    hash((c.device, c.links.len(), links))
                })
                .collect(),
        }
    }

    /// Makes the colours finer, by what everything is joined to.
    fn refine(&mut self, side: &Side) {
        for (c, color) in side.chains.iter().zip(&mut self.chains) {
            let mut gates: Vec<u64> = c.links.iter().map(|l| self.nets[l.gate]).collect();
            let mut ends = c.ends.map(|e| self.nets[e]);
            gates.sort();
            ends.sort();
            *color = hash((*color, gates, ends));
        }
        let mut on: Vec<Vec<(bool, u64)>> = vec![Vec::new(); self.nets.len()];
        for (c, color) in side.chains.iter().zip(&self.chains) {
            for l in &c.links {
                on[l.gate].push((true, *color));
            }
            for e in c.ends {
                on[e].push((false, *color));
            }
        }
        for (color, mut on) in self.nets.iter_mut().zip(on) {
            on.sort();
            *color = hash((*color, on));
        }
    }

    fn sorted(&self) -> (Vec<u64>, Vec<u64>) {
        let (mut nets, mut chains) = (self.nets.clone(), self.chains.clone());
        nets.sort();
        chains.sort();
        (nets, chains)
    }
}

/// A way to pair up two circuits: for each wire and each chain of the first, the
/// one of the second.
struct Pairing {
    nets: Vec<usize>,
    chains: Vec<usize>,
}

/// Pairs up two circuits exactly. `Err` if it took too many guesses to say.
fn same(a: &Side, b: &Side, sizes: bool) -> Result<Option<Pairing>, ()> {
    let mut guesses = 0;
    pair(
        a,
        b,
        Colors::new(a, sizes),
        Colors::new(b, sizes),
        &mut guesses,
    )
}

fn pair(
    a: &Side,
    b: &Side,
    mut ca: Colors,
    mut cb: Colors,
    guesses: &mut usize,
) -> Result<Option<Pairing>, ()> {
    let count = |(nets, chains): &(Vec<u64>, Vec<u64>)| {
        let kinds = |v: &[u64]| v.chunk_by(|a, b| a == b).count();
        kinds(nets) + kinds(chains)
    };
    let mut now = ca.sorted();
    if now != cb.sorted() {
        return Ok(None);
    }
    loop {
        let before = count(&now);
        ca.refine(a);
        cb.refine(b);
        now = ca.sorted();
        if now != cb.sorted() {
            return Ok(None);
        }
        if count(&now) == before {
            break;
        }
    }
    // Things that still look the same: try to pair up two of them.
    let twins = |v: &[u64]| {
        let groups = v.chunk_by(|a, b| a == b).filter(|g| g.len() > 1);
        groups.min_by_key(|g| g.len()).map(|g| g[0])
    };
    let mark =
        |v: &[u64], color| -> Vec<usize> { (0..v.len()).filter(|i| v[*i] == color).collect() };
    let unique = hash(("chosen", *guesses));
    if let Some(color) = twins(&now.0) {
        let first = mark(&ca.nets, color)[0];
        for second in mark(&cb.nets, color) {
            *guesses += 1;
            if *guesses * (a.known.len() + a.chains.len()) > MOST_WORK {
                return Err(());
            }
            let (mut ca, mut cb) = (ca.clone(), cb.clone());
            ca.nets[first] = unique;
            cb.nets[second] = unique;
            if let Some(found) = pair(a, b, ca, cb, guesses)? {
                return Ok(Some(found));
            }
        }
        return Ok(None);
    }
    // Every wire has a partner. Chains that still look the same join the same
    // wires, so any of them will do.
    let net_of: HashMap<u64, usize> = cb.nets.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let mut chain_of: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, c) in cb.chains.iter().enumerate() {
        chain_of.entry(*c).or_default().push(i);
    }
    let mut out = Vec::new();
    for (c, color) in a.chains.iter().zip(&ca.chains) {
        let Some(i) = chain_of.get_mut(color).and_then(Vec::pop) else {
            return Ok(None);
        };
        // Colours are only hashes, so make sure.
        let d = &b.chains[i];
        let to = |n: usize| net_of[&ca.nets[n]];
        let mut gates: Vec<usize> = c.links.iter().map(|l| to(l.gate)).collect();
        let mut theirs: Vec<usize> = d.links.iter().map(|l| l.gate).collect();
        let (mut ends, mut their_ends) = (c.ends.map(to), d.ends);
        gates.sort();
        theirs.sort();
        ends.sort();
        their_ends.sort();
        if c.device != d.device || gates != theirs || ends != their_ends {
            return Ok(None);
        }
        out.push(i);
    }
    Ok(Some(Pairing {
        nets: ca.nets.iter().map(|c| net_of[c]).collect(),
        chains: out,
    }))
}

/// Wires that belong together: one of each side, if nothing is wrong.
#[derive(Debug, Clone, Default)]
struct Group {
    mine: Vec<usize>,
    theirs: Vec<usize>,
}

/// What a chain is joined to, as far as that is known.
type Look = (usize, Vec<Option<usize>>, [Option<usize>; 2]);

/// Pairs up as much of two circuits as it can.
struct Search {
    sides: [Side; 2],
    groups: Vec<Group>,
    done: [Vec<bool>; 2],
    pairs: Vec<(Chain, Chain)>,
    /// A transistor of the layout, the wire it goes to, and the group that it
    /// should go to.
    wrong: Vec<(Chain, bool, usize, usize)>,
}

impl Search {
    fn look(&self, side: usize, chain: &Chain) -> Look {
        let known = &self.sides[side].known;
        let mut gates: Vec<_> = chain.links.iter().map(|l| known[l.gate]).collect();
        let mut ends = chain.ends.map(|e| known[e]);
        gates.sort();
        ends.sort();
        (chain.device, gates, ends)
    }

    fn join(&mut self, mine: usize, theirs: usize) {
        let g = match (self.sides[0].known[mine], self.sides[1].known[theirs]) {
            (None, None) => {
                self.groups.push(Group::default());
                self.groups.len() - 1
            }
            (Some(g), None) | (None, Some(g)) => g,
            (Some(_), Some(_)) => return,
        };
        if self.sides[0].known[mine].replace(g).is_none() {
            self.groups[g].mine.push(mine);
        }
        if self.sides[1].known[theirs].replace(g).is_none() {
            self.groups[g].theirs.push(theirs);
        }
    }

    fn pair(&mut self, i: usize, j: usize) {
        self.done[0][i] = true;
        self.done[1][j] = true;
        let (a, b) = (
            self.sides[0].chains[i].clone(),
            self.sides[1].chains[j].clone(),
        );
        // If there is only one unknown wire in the same role, that is a pair too.
        let unknown = |s: &Side, nets: Vec<usize>| -> Vec<usize> {
            let mut out: Vec<usize> = nets.into_iter().filter(|n| s.known[*n].is_none()).collect();
            out.sort();
            out.dedup();
            out
        };
        let gates = |c: &Chain| c.links.iter().map(|l| l.gate).collect::<Vec<_>>();
        for (x, y) in [(gates(&a), gates(&b)), (a.ends.to_vec(), b.ends.to_vec())] {
            let (x, y) = (unknown(&self.sides[0], x), unknown(&self.sides[1], y));
            if let (&[x], &[y]) = (&x[..], &y[..]) {
                self.join(x, y);
            }
        }
        self.pairs.push((a, b));
    }

    fn looks(&self) -> BTreeMap<Look, [Vec<usize>; 2]> {
        let mut out: BTreeMap<Look, [Vec<usize>; 2]> = BTreeMap::new();
        for s in 0..2 {
            for (i, c) in self.sides[s].chains.iter().enumerate() {
                if !self.done[s][i] {
                    out.entry(self.look(s, c)).or_default()[s].push(i);
                }
            }
        }
        out
    }

    /// Pairs up chains that look the same. `sure` leaves out those where it is a
    /// guess which belongs to which. Returns false if there are none.
    fn pair_by_look(&mut self, sure: bool) -> bool {
        let known = |l: &Look| l.1.iter().chain(&l.2).flatten().count();
        let mut best: Option<(usize, usize, usize)> = None;
        let mut all = Vec::new();
        let mut only = Vec::new();
        for (look, [a, b]) in self.looks() {
            let many = a.len().min(b.len());
            let known = known(&look);
            if many == 0 || known == 0 {
                continue;
            }
            if known == look.1.len() + 2 {
                all.extend(a.into_iter().zip(b));
            } else if a.len() == 1 && b.len() == 1 {
                only.push((a[0], b[0]));
            } else if !sure {
                let even = usize::from(a.len() == b.len());
                best = best.max(Some((2 * known + even, a[0], b[0])));
            }
        }
        if all.is_empty() && !only.is_empty() {
            only.sort_unstable();
            for (a, b) in only.into_iter().rev() {
                // What is learnt from one can change what others look like.
                let looks = |s: usize, i: usize| self.look(s, &self.sides[s].chains[i]);
                if looks(0, a) == looks(1, b) {
                    self.pair(a, b);
                }
            }
            return true;
        }
        if all.is_empty() {
            all.extend(best.map(|(_, a, b)| (a, b)));
        }
        for (a, b) in &all {
            self.pair(*a, *b);
        }
        !all.is_empty()
    }

    /// Pairs up wires that have the same things on them, and no others do.
    fn pair_nets(&mut self) -> bool {
        let mut found: BTreeMap<Vec<(bool, Look)>, [Vec<usize>; 2]> = BTreeMap::new();
        for s in 0..2 {
            let side = &self.sides[s];
            let mut on: Vec<Vec<(bool, Look)>> = vec![Vec::new(); side.known.len()];
            for c in &side.chains {
                let look = self.look(s, c);
                for l in &c.links {
                    on[l.gate].push((true, look.clone()));
                }
                for e in c.ends {
                    on[e].push((false, look.clone()));
                }
            }
            for (net, mut on) in on.into_iter().enumerate() {
                let tells = |l: &(bool, Look)| l.1.1.iter().chain(&l.1.2).any(Option::is_some);
                if side.known[net].is_none() && on.iter().any(tells) {
                    on.sort();
                    found.entry(on).or_default()[s].push(net);
                }
            }
        }
        let mut any = false;
        for [a, b] in found.into_values() {
            if let (&[a], &[b]) = (&a[..], &b[..]) {
                self.join(a, b);
                any = true;
            }
        }
        any
    }

    /// Pairs up two transistors that are the same but for one wire.
    fn pair_almost(&mut self) -> bool {
        let mut best: Option<(u8, usize, usize, bool, usize, usize)> = None;
        // Two of the three wires have to fit, so look transistors up by those.
        let twos = |s: usize, c: &Chain| {
            let known = |n: usize| self.sides[s].known[n];
            let mut out = Vec::new();
            if let [x] = &c.links[..] {
                let (g, [p, q]) = (known(x.gate), c.ends.map(known));
                let with_gate = [p, q].into_iter().map(|e| g.zip(e).map(|t| (true, t)));
                out.extend(with_gate.flatten());
                out.extend(p.zip(q).map(|(p, q)| (false, (p.min(q), p.max(q)))));
            }
            out
        };
        let mut fitting: HashMap<_, Vec<usize>> = HashMap::new();
        for (j, b) in self.sides[1].chains.iter().enumerate() {
            if !self.done[1][j] {
                for two in twos(1, b) {
                    fitting.entry((b.device, two)).or_default().push(j);
                }
            }
        }
        for (i, a) in self.sides[0].chains.iter().enumerate() {
            if self.done[0][i] {
                continue;
            }
            let two = twos(0, a).into_iter();
            let found = two.filter_map(|t| fitting.get(&(a.device, t)));
            let mut found: Vec<usize> = found.flatten().copied().collect();
            found.sort_unstable();
            found.dedup();
            for j in found {
                let b = &self.sides[1].chains[j];
                let ([x], [y]) = (&a.links[..], &b.links[..]) else {
                    continue;
                };
                let mine = |n: usize| self.sides[0].known[n];
                let theirs = |n: usize| self.sides[1].known[n];
                let fits = |m: usize, t: usize| mine(m).is_some() && mine(m) == theirs(t);
                let gate = fits(x.gate, y.gate);
                let mut ends = Vec::new();
                for (p, q) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    if fits(a.ends[p], b.ends[q]) {
                        ends.push((a.ends[1 - p], b.ends[1 - q]));
                    }
                }
                let both = ends.iter().any(|(m, t)| fits(*m, *t));
                let (is_gate, m, t) = match (gate, ends.first()) {
                    (false, _) if both => (true, x.gate, y.gate),
                    (true, Some((m, t))) => (false, *m, *t),
                    _ => continue,
                };
                // A wire that is known on one side only says the most.
                let score = match (mine(m), theirs(t)) {
                    (None, Some(_)) => 2,
                    (Some(_), None) => 1,
                    _ => 0,
                };
                if best.is_none_or(|(s, ..)| score > s) {
                    best = Some((score, i, j, is_gate, m, t));
                }
            }
        }
        let Some((_, i, j, is_gate, m, t)) = best else {
            return false;
        };
        if let (Some(_), Some(g)) = (self.sides[0].known[m], self.sides[1].known[t]) {
            let a = self.sides[0].chains[i].clone();
            self.wrong.push((a, is_gate, m, g));
        } else {
            self.join(m, t);
        }
        self.pair(i, j);
        true
    }

    /// Transistors side by side count as one, however many there are. If one side
    /// has more of them, while the other has transistors left over, then those
    /// were probably meant to be somewhere else. Takes them out of their pairs.
    fn surplus(&mut self, whole: [&Side; 2]) -> [Vec<usize>; 2] {
        let mut spare: [HashMap<usize, usize>; 2] = Default::default();
        for (s, spare) in spare.iter_mut().enumerate() {
            for (c, done) in self.sides[s].chains.iter().zip(&self.done[s]) {
                if !done {
                    *spare.entry(c.device).or_default() += c.links.len();
                }
            }
        }
        let mut out: [Vec<usize>; 2] = Default::default();
        for (a, b) in &mut self.pairs {
            let device = a.device;
            let ([x], [y]) = (&mut a.links[..], &mut b.links[..]) else {
                continue;
            };
            let near = |(a, b): (f64, f64)| (a - b).abs() <= TOLERANCE * b;
            if x.width.zip(y.width).is_some_and(near) {
                continue;
            }
            let (s, more, fewer) = match x.parts.len() > y.parts.len() {
                true => (0, x, y.parts.len()),
                false => (1, y, x.parts.len()),
            };
            let room = spare[1 - s].entry(device).or_default();
            while more.parts.len() > fewer && *room > 0 {
                *room -= 1;
                out[s].extend(more.parts.pop());
            }
            let widths = more
                .parts
                .iter()
                .map(|p| whole[s].chains[*p].links[0].width);
            more.width = widths.sum();
        }
        out
    }

    /// Takes the chains that are left apart into single transistors.
    fn take_apart(&mut self, whole: [&Side; 2]) {
        let surplus = self.surplus(whole);
        for ((s, whole), surplus) in whole.into_iter().enumerate().zip(surplus) {
            let mut left: Vec<usize> = surplus;
            for (c, done) in self.sides[s].chains.iter().zip(&self.done[s]) {
                if !done {
                    left.extend(c.links.iter().flat_map(|l| &l.parts));
                }
            }
            left.sort();
            // Those side by side stay together.
            let known = self.sides[s].known.clone();
            let mut side = Side::new(left.iter().map(|p| whole.chains[*p].clone()), known);
            side.reduce_parallel();
            self.done[s] = vec![false; side.chains.len()];
            self.sides[s] = side;
        }
    }

    /// What belongs together, as far as it was found.
    fn found(&self) -> Pairs {
        let mut out = Pairs::default();
        for g in &self.groups {
            for m in &g.mine {
                out.nets.extend(g.theirs.iter().map(|t| (*m, *t)));
            }
        }
        let known = |s: usize, n: usize| self.sides[s].known[n];
        for (a, b) in &self.pairs {
            out.links(a, b, &|m, t| {
                known(0, m).is_some() && known(0, m) == known(1, t)
            });
        }
        out
    }

    fn run(&mut self, whole: [&Side; 2]) {
        while self.pair_by_look(true) || self.pair_nets() || self.pair_by_look(false) {}
        self.take_apart(whole);
        while self.pair_by_look(true)
            || self.pair_nets()
            || self.pair_almost()
            || self.pair_by_look(false)
        {}
    }
}

/// Compares the circuit in a layout with a netlist.
///
/// Wires are paired up by the netlist's pin names, and the rest by what they are
/// joined to. These make no difference: which end of a transistor is the source,
/// the order of transistors in a chain, and one wide transistor drawn as several
/// side by side.
pub fn compare(circuit: &Circuit, netlist: &Netlist, tech: &Technology) -> Comparison {
    let nets = &circuit.nets;
    let mut out = Vec::new();

    // Pins that only join the silicon under the transistors.
    let mut silicon = Vec::new();

    // Pair up the wires with the same names.
    let mut groups: Vec<Group> = Vec::new();
    let mut mine: Vec<Option<usize>> = vec![None; nets.len()];
    let mut theirs: Vec<Option<usize>> = vec![None; netlist.nets.len()];
    let has = |net: usize, name: &str| {
        let names = nets.net(net).map_or(&[][..], |n| &n.names);
        names.iter().any(|n| n.eq_ignore_ascii_case(name))
    };
    let pins: Vec<usize> = match netlist.pins.is_empty() {
        false => netlist.pins.clone(),
        // Without a list of pins, every name that both have will do.
        true => (0..netlist.nets.len())
            .filter(|t| (0..nets.len()).any(|m| has(m, &netlist.nets[*t])))
            .collect(),
    };
    for t in pins {
        let name = &netlist.nets[t];
        let found: Vec<usize> = (0..nets.len()).filter(|m| has(*m, name)).collect();
        let joins = |p: &crate::netlist::Part| p.gate == t || p.ends.contains(&t);
        if found.is_empty() && netlist.bodies.contains(&t) && !netlist.parts.iter().any(joins) {
            silicon.push(name.as_str());
            continue;
        }
        if found.is_empty() {
            out.push(Difference {
                kind: Kind::NoPin,
                title: format!("No wire is called {name}"),
                advice: format!(
                    "The netlist has a pin called {name}. Use the Label tool to give that wire \
                     its name."
                ),
                nets: Vec::new(),
                transistors: Vec::new(),
                labels: None,
                wanted: Wanted {
                    nets: vec![t],
                    parts: Vec::new(),
                },
            });
            continue;
        }
        let g = match found.iter().find_map(|m| mine[*m]) {
            Some(g) => g,
            None => {
                groups.push(Group::default());
                groups.len() - 1
            }
        };
        theirs[t] = Some(g);
        groups[g].theirs.push(t);
        for m in found {
            if mine[m].is_none() {
                mine[m] = Some(g);
                groups[g].mine.push(m);
            }
        }
    }
    let is_pin = |net: usize| {
        let labels = nets.net(net).map_or(&[][..], |n| &n.labels);
        labels.iter().any(|l| nets.label(*l).is_some_and(|l| l.pin))
    };
    if !netlist.pins.is_empty() {
        for (m, known) in mine.iter().enumerate() {
            if known.is_none() && is_pin(m) {
                let name = nets.name(m);
                out.push(Difference {
                    kind: Kind::ExtraPin,
                    title: format!("The netlist has no pin called {name}"),
                    advice: "Check the spelling. If it is only a name for a wire inside the \
                             cell, untick that it is a pin."
                        .into(),
                    nets: vec![m],
                    transistors: Vec::new(),
                    labels: None,
                    wanted: Wanted::default(),
                });
            }
        }
    }

    let one = |device, gate, ends, part, width, length| Chain {
        device,
        links: vec![Link {
            gate,
            parts: vec![part],
            width,
            length,
        }],
        ends,
    };
    let my_parts = circuit.transistors.iter().enumerate().map(|(i, t)| {
        let ends = [t.source, t.drain];
        one(t.device, t.gate, ends, i, Some(t.width), Some(t.length))
    });
    let their_parts = netlist.parts.iter().enumerate();
    let their_parts = their_parts.map(|(i, p)| one(p.device, p.gate, p.ends, i, p.width, p.length));
    let whole = [Side::new(my_parts, mine), Side::new(their_parts, theirs)];
    let mut reduced = whole.clone();
    let keep_mine: Vec<bool> = (0..nets.len())
        .map(|m| whole[0].known[m].is_some() || is_pin(m))
        .collect();
    let keep_theirs: Vec<bool> = whole[1].known.iter().map(Option::is_some).collect();
    reduced[0].reduce(&keep_mine);
    reduced[1].reduce(&keep_theirs);

    let texts = Texts {
        circuit,
        netlist,
        tech,
    };
    let split = groups
        .iter()
        .any(|g| g.mine.len() != 1 || g.theirs.len() != 1);
    let mut unsure = false;
    let mut found = None;
    let mut pairs = Pairs::default();
    if !split {
        let ([a, b], used) = &without_loose_wires(&reduced);
        for sizes in [true, false] {
            match same(a, b, sizes) {
                Ok(Some(pairing)) => {
                    let chains = pairing.chains.iter().enumerate();
                    let chains = chains.map(|(i, j)| (a.chains[i].clone(), b.chains[*j].clone()));
                    pairs = pairs_of(&pairing, [a, b], used);
                    // Say which wires seem to be the pins without a name.
                    for (m, t) in pairing.nets.iter().enumerate() {
                        let (m, t) = (used[0][m], used[1][*t]);
                        let no_pin = out.iter_mut().filter(|d| d.kind == Kind::NoPin);
                        for d in
                            no_pin.filter(|d| d.title.ends_with(&format!(" {}", netlist.nets[t])))
                        {
                            d.nets = vec![m];
                            d.advice += &format!(" It seems to be {}.", texts.wire(m));
                        }
                    }
                    found = Some((chains.collect::<Vec<_>>(), sizes));
                    break;
                }
                Ok(None) => {}
                Err(()) => unsure = true,
            }
        }
    }
    match found {
        Some((_, true)) => {}
        Some((pairs, false)) => {
            for (a, b) in &pairs {
                texts.sizes(a, b, &mut out);
            }
        }
        None => {
            let done = [0, 1].map(|s| vec![false; reduced[s].chains.len()]);
            let mut search = Search {
                sides: reduced,
                groups,
                done,
                pairs: Vec::new(),
                wrong: Vec::new(),
            };
            search.run([&whole[0], &whole[1]]);
            pairs = search.found();
            texts.differences(&search, &mut out);
            if out.is_empty() {
                let title = match unsure {
                    true => "This circuit has too many parts that look the same to be sure",
                    false => "The wires join the transistors in another way",
                };
                out.push(Difference {
                    kind: Kind::Other,
                    title: title.into(),
                    advice: "Give more of the wires a name, in the layout and as pins of the \
                             netlist, to narrow it down."
                        .into(),
                    nets: Vec::new(),
                    transistors: Vec::new(),
                    labels: None,
                    wanted: Wanted::default(),
                });
            }
        }
    }

    let mut notes = netlist.notes.clone();
    if !silicon.is_empty() {
        notes.push(format!(
            "The wafer and the wells aren't compared, so these pins were left out: {}.",
            silicon.join(", ")
        ));
    }
    let named = out.iter().filter(|d| d.kind != Kind::NoPin).count();
    if named > 3 && 2 * named > circuit.transistors.len() {
        notes.push("Much of the circuit is different. Is this the right netlist?".into());
    }
    if !circuit.bad_gates.is_empty() {
        let n = circuit.bad_gates.len();
        let gates = if n == 1 {
            "gate doesn't"
        } else {
            "gates don't"
        };
        notes.push(format!(
            "{n} {gates} make a transistor. Turn on Transistors to see why."
        ));
    }
    if !nets.unchecked.is_empty() {
        let layers: Vec<&str> = nets.unchecked.iter().map(|l| tech.layer_name(*l)).collect();
        notes.push(format!(
            "Layers with diagonal edges were left out: {}.",
            layers.join(", ")
        ));
    }
    let count = |i: usize| {
        let mine = circuit.transistors.iter().filter(|t| t.device == i);
        let theirs = netlist.parts.iter().filter(|p| p.device == i);
        (mine.count(), theirs.count())
    };
    let shown = crate::devices::worth_showing(tech, &|i| count(i) != (0, 0));
    let counts = shown.into_iter().map(|i| {
        let (mine, theirs) = count(i);
        (tech.devices[i].name.to_uppercase(), mine, theirs)
    });
    pairs.look_between(circuit, netlist);
    let mut out = Comparison {
        pairs,
        differences: out,
        counts: counts.collect(),
        notes,
    };
    if netlist.drawn {
        // Names have no spaces in them, so this can't change one.
        let say = |s: &mut String| {
            *s = s
                .replace("the netlist", "the schematic")
                .replace("The netlist", "The schematic")
                .replace("this the right netlist", "this the right schematic");
        };
        for d in &mut out.differences {
            say(&mut d.title);
            say(&mut d.advice);
        }
        out.notes.iter_mut().for_each(say);
    }
    out
}

/// What belongs together if every wire has a partner.
fn pairs_of(pairing: &Pairing, [a, b]: [&Side; 2], used: &[Vec<usize>; 2]) -> Pairs {
    let nets = pairing.nets.iter().enumerate();
    let mut out = Pairs {
        nets: nets.map(|(m, t)| (used[0][m], used[1][*t])).collect(),
        transistors: Vec::new(),
    };
    for (i, j) in pairing.chains.iter().enumerate() {
        out.links(&a.chains[i], &b.chains[*j], &|m, t| pairing.nets[m] == t);
    }
    out
}

impl Pairs {
    /// Adds the transistors of two chains. `same` says whether two gates are on
    /// the same wire.
    fn links(&mut self, a: &Chain, b: &Chain, same: &dyn Fn(usize, usize) -> bool) {
        let mut left: Vec<&Link> = b.links.iter().collect();
        for x in &a.links {
            if left.is_empty() {
                return;
            }
            let fits = left.iter().position(|y| same(x.gate, y.gate));
            let y = left.swap_remove(fits.unwrap_or(0));
            self.transistors.push((x.parts.clone(), y.parts.clone()));
        }
    }

    /// Finds the wires inside chains, which were left out of the comparison:
    /// the ones between the same transistors.
    fn look_between(&mut self, circuit: &Circuit, netlist: &Netlist) {
        let mine: BTreeSet<usize> = self.nets.iter().map(|n| n.0).collect();
        let theirs: BTreeSet<usize> = self.nets.iter().map(|n| n.1).collect();
        let mut between: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (a, b) in &self.transistors {
            let on = a.iter().map(|t| &circuit.transistors[*t]);
            let ends: BTreeSet<usize> = on
                .flat_map(|t| [t.source, t.drain])
                .filter(|n| !mine.contains(n))
                .collect();
            let their_ends = b.iter().flat_map(|p| netlist.parts[*p].ends);
            for t in their_ends.collect::<BTreeSet<_>>() {
                if !theirs.contains(&t) {
                    let known = between.entry(t).or_insert_with(|| ends.clone());
                    known.retain(|n| ends.contains(n));
                }
            }
        }
        for (t, on) in between {
            self.nets.extend(on.into_iter().map(|m| (m, t)));
        }
    }
}

/// Leaves out wires that no transistor is on, which can't make a difference.
/// Also says which wires are left.
fn without_loose_wires(sides: &[Side; 2]) -> ([Side; 2], [Vec<usize>; 2]) {
    let mut left = [Vec::new(), Vec::new()];
    let mut number = 0;
    let sides = sides.clone().map(|mut s| {
        let mut used = vec![false; s.known.len()];
        for c in &s.chains {
            for net in c.links.iter().map(|l| l.gate).chain(c.ends) {
                used[net] = true;
            }
        }
        let mut place = vec![0; used.len()];
        let mut known = Vec::new();
        for (i, used) in used.iter().enumerate() {
            place[i] = known.len();
            if *used {
                known.push(s.known[i]);
                left[number].push(i);
            }
        }
        for c in &mut s.chains {
            c.ends = c.ends.map(|e| place[e]);
            for l in &mut c.links {
                l.gate = place[l.gate];
            }
        }
        s.known = known;
        number += 1;
        s
    });
    (sides, left)
}

/// Puts differences into words.
struct Texts<'a> {
    circuit: &'a Circuit,
    netlist: &'a Netlist,
    tech: &'a Technology,
}

fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}

impl Texts<'_> {
    fn kind(&self, device: usize) -> String {
        let name = self.tech.devices[device].name.to_uppercase();
        let vowel = name.starts_with(|c| "AEFHILMNORSX".contains(c));
        format!("{} {name}", if vowel { "an" } else { "a" })
    }

    fn numbers(&self, parts: &[usize]) -> String {
        let numbers = parts.iter().map(|p| self.circuit.transistors[*p].number);
        let mut numbers: Vec<usize> = numbers.collect();
        numbers.sort_unstable();
        let names: Vec<String> = numbers.iter().map(|n| format!("M{n}")).collect();
        list(&names)
    }

    /// The transistors on a wire of the layout, for one without a name.
    fn wire(&self, net: usize) -> String {
        let nets = &self.circuit.nets;
        if nets.net(net).is_some_and(|n| !n.names.is_empty()) {
            return nets.name(net);
        }
        let on = |t: &crate::Transistor| [t.gate, t.source, t.drain].contains(&net);
        let all = self.circuit.transistors.iter().enumerate();
        let on: Vec<usize> = all.filter(|(_, t)| on(t)).map(|(i, _)| i).collect();
        match on.len() {
            0 => "a wire with no name".into(),
            1..=3 => format!("the wire with no name at {}", self.numbers(&on)),
            _ => format!(
                "the wire with no name at {} and others",
                self.numbers(&on[..2])
            ),
        }
    }

    /// A group of wires, by the name in the layout if there is one.
    fn group(&self, g: &Group) -> String {
        match (g.mine.first(), g.theirs.first()) {
            (Some(m), _) => self.wire(*m),
            (_, Some(t)) => self.netlist.nets[*t].clone(),
            _ => "nothing".into(),
        }
    }

    fn sizes(&self, a: &Chain, b: &Chain, out: &mut Vec<Difference>) {
        // Within a chain, compare the ones on the same gate. Which those are
        // is only known by name here, so take the best fit.
        let mut left: Vec<&Link> = b.links.iter().collect();
        for x in &a.links {
            let name = self.circuit.nets.net(x.gate).and_then(|n| n.names.first());
            let differs = |y: &Link| -> (bool, u64) {
                let same = name.is_some_and(|n| n.eq_ignore_ascii_case(&self.netlist.nets[y.gate]));
                let off = |a: Option<f64>, b: Option<f64>| match (a, b) {
                    (Some(a), Some(b)) => (a - b).abs(),
                    _ => 0.0,
                };
                let off = off(x.width, y.width) + off(x.length, y.length);
                (!same, off as u64)
            };
            let Some(best) = (0..left.len()).min_by_key(|i| differs(left[*i])) else {
                return;
            };
            let y = left.swap_remove(best);
            let um = |v: f64| {
                let um = v / f64::from(self.tech.dbu_per_micron);
                format!("{} \u{b5}m", (um * 1e3).round() / 1e3)
            };
            let mut wrong = Vec::new();
            for (what, a, b) in [("wide", x.width, y.width), ("long", x.length, y.length)] {
                if let (Some(a), Some(b)) = (a, b)
                    && (a - b).abs() > TOLERANCE * b
                {
                    wrong.push(format!("{} {what}, but should be {}", um(a), um(b)));
                }
            }
            if wrong.is_empty() {
                continue;
            }
            let (is, together) = match x.parts.len() {
                1 => ("is", ""),
                _ => ("are", " together"),
            };
            out.push(Difference {
                kind: Kind::Size,
                title: format!("{} {is}{together} {}", self.numbers(&x.parts), list(&wrong)),
                advice: "The width is how far the gate runs across the diffusion, and the \
                         length is how wide the gate itself is."
                    .into(),
                nets: Vec::new(),
                transistors: x.parts.clone(),
                labels: None,
                wanted: Wanted {
                    nets: Vec::new(),
                    parts: y.parts.clone(),
                },
            });
        }
    }

    fn differences(&self, search: &Search, out: &mut Vec<Difference>) {
        let nets = &self.circuit.nets;
        let known = |s: usize, n: usize| search.sides[s].known[n];
        let left = |s: usize| {
            let chains = search.sides[s].chains.iter().zip(&search.done[s]);
            chains.filter(|(_, done)| !**done).map(|(c, _)| c)
        };
        // A transistor that is missing between two wires looks as if they were
        // joined, and one too many as if they were apart.
        let bridges =
            |s: usize, g: usize| left(s).any(|c| c.ends.iter().all(|e| known(s, *e) == Some(g)));

        for (i, g) in search.groups.iter().enumerate() {
            if g.theirs.len() > 1 && !bridges(1, i) {
                let names: Vec<String> = g
                    .theirs
                    .iter()
                    .map(|t| self.netlist.nets[*t].clone())
                    .collect();
                let mut labels = None;
                let net = g.mine[0];
                if let Some(n) = nets.net(net) {
                    let find = |name: &str| {
                        let is = |l: &&LabelId| {
                            nets.label(**l)
                                .is_some_and(|l| l.text.eq_ignore_ascii_case(name))
                        };
                        n.labels.iter().find(is).copied()
                    };
                    labels = find(&names[0]).zip(find(&names[1]));
                }
                out.push(Difference {
                    kind: Kind::Joined,
                    title: format!("{} are joined together", list(&names)),
                    advice: "In the netlist they are separate wires. Look for shapes on the \
                             same layer that touch, or a contact too many."
                        .into(),
                    nets: g.mine.clone(),
                    transistors: Vec::new(),
                    labels,
                    wanted: Wanted {
                        nets: g.theirs.clone(),
                        parts: Vec::new(),
                    },
                });
            }
            if g.mine.len() > 1 && !bridges(0, i) {
                let parts: Vec<String> = g.mine.iter().map(|m| self.wire(*m)).collect();
                let name = &self.netlist.nets[g.theirs[0]];
                let same = parts.iter().all(|p| *p == parts[0]);
                let title = match same {
                    true => format!("{} is in {} separate parts", parts[0], parts.len()),
                    false => format!("{} should be joined", capital(&list(&parts))),
                };
                let advice = format!(
                    "In the netlist this is one wire, {name}. Look for a gap, or a missing \
                     contact or via."
                );
                out.push(Difference {
                    kind: Kind::Apart,
                    title,
                    advice,
                    nets: g.mine.clone(),
                    transistors: Vec::new(),
                    labels: None,
                    wanted: Wanted {
                        nets: g.theirs.clone(),
                        parts: Vec::new(),
                    },
                });
            }
        }
        for (chain, is_gate, net, g) in &search.wrong {
            let parts = &chain.links[0].parts;
            let should = self.group(&search.groups[*g]);
            let what = if *is_gate { "The gate" } else { "One end" };
            let mut lit = vec![*net];
            lit.extend(&search.groups[*g].mine);
            out.push(Difference {
                kind: Kind::Wrong,
                title: format!(
                    "{what} of {} goes to {}, but should go to {should}",
                    self.numbers(parts),
                    self.wire(*net),
                ),
                advice: "Follow the wire from the transistor with the Net tool.".into(),
                nets: lit,
                transistors: parts.clone(),
                labels: None,
                wanted: Wanted {
                    nets: search.groups[*g].theirs.clone(),
                    parts: Vec::new(),
                },
            });
        }
        // Without a single known wire on it, there is nothing useful to say
        // about a transistor.
        let vague = |s: usize, c: &Chain| {
            let nets = [c.links[0].gate, c.ends[0], c.ends[1]];
            nets.iter().all(|n| known(s, *n).is_none())
        };
        let lost = [0, 1].map(|s| {
            left(s)
                .filter(|c| vague(s, c))
                .map(|c| c.links[0].parts.len())
                .sum()
        });
        if lost != [0, 0] {
            let [mine, theirs]: [usize; 2] = lost;
            out.push(Difference {
                kind: Kind::Other,
                title: format!(
                    "Too few wires have names to compare everything: {mine} transistors in the \
                     layout and {theirs} in the netlist are left"
                ),
                advice: "Name the supplies, inputs and outputs with the Label tool first.".into(),
                nets: Vec::new(),
                transistors: Vec::new(),
                labels: None,
                wanted: Wanted::default(),
            });
        }
        for c in left(0).filter(|c| !vague(0, c)) {
            let parts = &c.links[0].parts;
            let is = if parts.len() == 1 { "isn't" } else { "aren't" };
            out.push(Difference {
                kind: Kind::Extra,
                title: format!("{} {is} in the netlist", self.numbers(parts)),
                advice: format!(
                    "It is {} with its gate on {}, between {} and {}. There is a transistor \
                     wherever poly crosses diffusion, even by accident.",
                    self.kind(c.device),
                    self.wire(c.links[0].gate),
                    self.wire(c.ends[0]),
                    self.wire(c.ends[1]),
                ),
                nets: Vec::new(),
                transistors: parts.clone(),
                labels: None,
                wanted: Wanted::default(),
            });
        }
        for c in left(1).filter(|c| !vague(1, c)) {
            let wire = |n: usize| match known(1, n) {
                Some(g) => self.group(&search.groups[g]),
                None => self.netlist.nets[n].clone(),
            };
            let mut ends = c.ends.map(wire);
            if ends[0] == ends[1] {
                // In a chain where one is missing, the two are now the same.
                ends = c.ends.map(|e| self.netlist.nets[e].clone());
            }
            let part = &self.netlist.parts[c.links[0].parts[0]];
            let mut lit: Vec<usize> = Vec::new();
            for g in c.ends.iter().filter_map(|e| known(1, *e)) {
                lit.extend(&search.groups[g].mine);
            }
            lit.dedup();
            out.push(Difference {
                kind: Kind::Missing,
                title: format!(
                    "{} is missing, with its gate on {}",
                    capital(&self.kind(c.device)),
                    wire(c.links[0].gate)
                ),
                advice: format!(
                    "It belongs between {} and {}. In the netlist it is {}{}.",
                    ends[0],
                    ends[1],
                    part.name,
                    match part.line {
                        0 => String::new(),
                        line => format!(", on line {line}"),
                    }
                ),
                nets: lit,
                transistors: Vec::new(),
                labels: None,
                wanted: Wanted {
                    nets: Vec::new(),
                    parts: c.links[0].parts.clone(),
                },
            });
        }
        for (a, b) in &search.pairs {
            self.sizes(a, b, out);
        }
    }
}
