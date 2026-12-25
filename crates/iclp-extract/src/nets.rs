// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_db::{CellId, Label, LabelId, Library};
use iclp_geom::{Point, Rect, Region};
use iclp_tech::{LayerIndex, Technology};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

/// Everything that is joined together electrically.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Net {
    /// The different names its labels give it, in alphabetical order. More than
    /// one means that wires which should be separate are joined.
    pub names: Vec<String>,
    /// Its labels.
    pub labels: Vec<LabelId>,
    /// The pieces it is made of, as places in [`Nets::pieces`].
    pieces: Vec<usize>,
}

/// Something odd about the names in a design.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Two names are on one net: a short circuit, unless they are two names for
    /// the same thing.
    Joined {
        /// The net.
        net: usize,
        /// A label with the first name.
        a: LabelId,
        /// The nearest label with another name.
        b: LabelId,
    },
    /// One name is on several nets, which are not joined inside this cell.
    Apart {
        /// The name.
        name: String,
        /// The nets.
        nets: Vec<usize>,
    },
    /// A label isn't on a wire.
    Stray(LabelId),
}

/// A rectangle of one layer. Every net is cut up into these.
#[derive(Debug, Clone, Copy)]
struct Piece {
    layer: LayerIndex,
    rect: Rect,
    net: usize,
    /// The connected shape on its own layer that it is part of.
    shape: usize,
}

/// One layer's pieces, arranged so that those near a point are quick to find.
#[derive(Debug, Clone, Default)]
struct Strips {
    /// Left edge, right edge and the pieces from bottom to top, from left to
    /// right.
    strips: Vec<(i64, i64, std::ops::Range<usize>)>,
}

impl Strips {
    /// The pieces that `area` covers any part of. Sharing an edge isn't enough.
    fn overlapping<'a>(
        &'a self,
        pieces: &'a [Piece],
        area: Rect,
    ) -> impl Iterator<Item = usize> + 'a {
        let first = self.strips.partition_point(|s| s.1 <= area.x0);
        self.strips[first..]
            .iter()
            .take_while(move |s| s.0 < area.x1)
            .flat_map(move |(_, _, range)| {
                let column = &pieces[range.clone()];
                let low = column.partition_point(|p| p.rect.y1 <= area.y0);
                let high = column.partition_point(|p| p.rect.y0 < area.y1);
                range.start + low..range.start + high.max(low)
            })
    }
}

/// The nets of one cell and everything placed in it.
#[derive(Debug, Clone, Default)]
pub struct Nets {
    nets: Vec<Net>,
    pieces: Vec<Piece>,
    layers: BTreeMap<LayerIndex, Strips>,
    /// Which pieces touch, on the same layer or through a contact.
    joins: Vec<(usize, usize)>,
    /// Labels with their place, and the piece they are on.
    labels: BTreeMap<LabelId, (Label, Option<usize>)>,
    /// Labels that aren't on a wire.
    stray: Vec<LabelId>,
    /// Layers left out because they contain diagonal edges. Nets that use them
    /// may be shown in several parts.
    pub unchecked: Vec<LayerIndex>,
}

/// Works out the nets of `cell`, with everything placed in it. Only the labels
/// written in `cell` itself name nets.
pub fn nets(lib: &Library, cell: CellId, tech: &Technology) -> Nets {
    let mut out = Nets::default();
    let drawn = |l: LayerIndex| match lib.find_layer(&tech.layers[l.0].name) {
        Some(id) => lib.region(cell, id).ok(),
        None => Some(Region::new()),
    };
    let mut regions: BTreeMap<LayerIndex, Region> = BTreeMap::new();
    let vias = tech.connections.iter().map(|c| c.via);
    let wires = (0..tech.layers.len()).map(LayerIndex);
    for l in wires.filter(|l| tech.layers[l.0].wire).chain(vias) {
        if regions.contains_key(&l) || out.unchecked.contains(&l) {
            continue;
        }
        let region = drawn(l).and_then(|r| match tech.layers[l.0].cut_by {
            Some(by) => Some(r.difference(&drawn(by)?)),
            None => Some(r),
        });
        match region {
            Some(r) => {
                regions.insert(l, r);
            }
            None => out.unchecked.push(l),
        }
    }
    for (l, region) in &regions {
        out.add_layer(*l, region);
    }
    // Before the layers are joined to each other.
    for (piece, shape) in out.groups().into_iter().enumerate() {
        out.pieces[piece].shape = shape;
    }
    for c in &tech.connections {
        let Some(vias) = out.layers.get(&c.via) else {
            continue;
        };
        let mut joins = Vec::new();
        for (_, _, range) in &vias.strips {
            for via in range.clone() {
                for l in &c.between {
                    if let Some(s) = out.layers.get(l) {
                        let over = s.overlapping(&out.pieces, out.pieces[via].rect);
                        joins.extend(over.map(|p| (via, p)));
                    }
                }
            }
        }
        out.joins.append(&mut joins);
    }
    out.number_nets();

    for (id, label) in lib.cell(cell).into_iter().flat_map(|c| c.labels()) {
        let layer = lib.layer_name(label.layer).and_then(|n| tech.layer(n));
        let piece = layer.and_then(|l| out.piece_at(l, label.at));
        // Some layers, such as a well, have labels of their own in foundry files,
        // and there is no telling on a layer that couldn't be followed. In a
        // technology like that, text on unknown layers is only a remark.
        let own = tech.layers.iter().any(|l| l.label.is_some());
        let fine = match layer {
            Some(l) => {
                let layer = &tech.layers[l.0];
                out.unchecked.contains(&l) || layer.label.is_some() && !layer.wire
            }
            None => own,
        };
        if piece.is_none() && !fine {
            out.stray.push(id);
        }
        out.labels.insert(id, (label.clone(), piece));
        if let Some(p) = piece {
            let net = &mut out.nets[out.pieces[p].net];
            net.labels.push(id);
            if let Err(at) = net.names.binary_search(&label.text) {
                net.names.insert(at, label.text.clone());
            }
        }
    }
    out
}

impl Nets {
    /// Wires that have a name but no place, as those of a netlist.
    pub(crate) fn from_names(names: impl IntoIterator<Item = Option<String>>) -> Nets {
        let one = |name: Option<String>| Net {
            names: name.into_iter().collect(),
            ..Net::default()
        };
        Nets {
            nets: names.into_iter().map(one).collect(),
            ..Nets::default()
        }
    }

    fn add_layer(&mut self, layer: LayerIndex, region: &Region) {
        let mut out = Strips::default();
        for (x0, x1, ys) in region.strips() {
            let start = self.pieces.len();
            self.pieces.extend(ys.iter().map(|&(y0, y1)| Piece {
                layer,
                rect: Rect::new(x0, y0, x1, y1),
                net: 0,
                shape: 0,
            }));
            let here = start..self.pieces.len();
            if let Some((_, end, before)) = out.strips.last()
                && *end == x0
            {
                // Walk up both columns together.
                let (mut a, mut b) = (before.start, here.start);
                while a < before.end && b < here.end {
                    let (p, q) = (self.pieces[a].rect, self.pieces[b].rect);
                    if p.y0.max(q.y0) < p.y1.min(q.y1) {
                        self.joins.push((a, b));
                    }
                    if p.y1 < q.y1 {
                        a += 1;
                    } else {
                        b += 1;
                    }
                }
            }
            out.strips.push((x0, x1, here));
        }
        self.layers.insert(layer, out);
    }

    /// Numbers the groups of pieces that are joined so far: a number for each
    /// piece, counting up from 0.
    fn groups(&self) -> Vec<usize> {
        let mut parent: Vec<usize> = (0..self.pieces.len()).collect();
        fn root(parent: &mut [usize], mut a: usize) -> usize {
            while parent[a] != a {
                parent[a] = parent[parent[a]];
                a = parent[a];
            }
            a
        }
        for &(a, b) in &self.joins {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[a.max(b)] = a.min(b);
        }
        let mut numbers = HashMap::new();
        (0..self.pieces.len())
            .map(|i| {
                let next = numbers.len();
                *numbers.entry(root(&mut parent, i)).or_insert(next)
            })
            .collect()
    }

    fn number_nets(&mut self) {
        let groups = self.groups();
        let count = groups.iter().max().map_or(0, |n| n + 1);
        self.nets = vec![Net::default(); count];
        for (i, net) in groups.into_iter().enumerate() {
            self.pieces[i].net = net;
            self.nets[net].pieces.push(i);
        }
    }

    /// What there is on `layer` along the edges of `r`: for each piece, its
    /// connected shape, its net and the edge they share.
    pub(crate) fn beside(
        &self,
        layer: LayerIndex,
        r: Rect,
    ) -> impl Iterator<Item = (usize, usize, Rect)> {
        let around = Rect::new(r.x0 - 1, r.y0 - 1, r.x1 + 1, r.y1 + 1);
        let strips = self.layers.get(&layer).into_iter();
        strips
            .flat_map(move |s| s.overlapping(&self.pieces, around))
            .filter_map(move |i| {
                let p = &self.pieces[i];
                let door = shared(r, p.rect);
                // One of the two is 0. Corners share nothing.
                (door.width() + door.height() > 0).then_some((p.shape, p.net, door))
            })
    }

    /// The piece of `layer` at `p`. Edges count.
    fn piece_at(&self, layer: LayerIndex, p: Point) -> Option<usize> {
        let area = Rect::new(p.x - 1, p.y - 1, p.x + 1, p.y + 1);
        let strips = self.layers.get(&layer)?;
        strips.overlapping(&self.pieces, area).next()
    }

    /// How many nets there are.
    pub fn len(&self) -> usize {
        self.nets.len()
    }

    /// True if nothing that conducts has been drawn.
    pub fn is_empty(&self) -> bool {
        self.nets.is_empty()
    }

    /// The nets. They are numbered by their place here.
    pub fn iter(&self) -> impl Iterator<Item = &Net> {
        self.nets.iter()
    }

    /// One net.
    pub fn net(&self, net: usize) -> Option<&Net> {
        self.nets.get(net)
    }

    /// What a net is called, for reading.
    pub fn name(&self, net: usize) -> String {
        match self.net(net).map_or(&[][..], |n| &n.names) {
            [] => "a wire with no name".to_owned(),
            names => names.join("/"),
        }
    }

    /// The nets at a point, from the top layer to the bottom one, each once.
    pub fn at(&self, p: Point) -> Vec<usize> {
        let mut out = Vec::new();
        for l in self.layers.keys().rev() {
            if let Some(net) = self.at_on(*l, p)
                && !out.contains(&net)
            {
                out.push(net);
            }
        }
        out
    }

    /// The net on one layer at a point.
    pub fn at_on(&self, layer: LayerIndex, p: Point) -> Option<usize> {
        self.piece_at(layer, p).map(|i| self.pieces[i].net)
    }

    /// The layers a net has something on at a point, from the top one down.
    pub fn layers_at(&self, net: usize, p: Point) -> Vec<LayerIndex> {
        let layers = self.layers.keys().rev().copied();
        layers.filter(|l| self.at_on(*l, p) == Some(net)).collect()
    }

    /// What a net is made of: the area it covers on each layer.
    pub fn regions(&self, net: usize) -> BTreeMap<LayerIndex, Region> {
        let mut rects: BTreeMap<_, Vec<Rect>> = BTreeMap::new();
        for &p in self.nets.get(net).map_or(&[][..], |n| &n.pieces) {
            let Piece { layer, rect, .. } = self.pieces[p];
            rects.entry(layer).or_default().push(rect);
        }
        rects
            .into_iter()
            .map(|(l, r)| (l, Region::from_rects(r)))
            .collect()
    }

    /// Every net cut up into rectangles, from the bottom layer up: the layer,
    /// the rectangle and the net.
    pub fn pieces(&self) -> impl Iterator<Item = (LayerIndex, Rect, usize)> {
        let ranges = self.layers.values().flat_map(|s| &s.strips);
        ranges
            .flat_map(|(_, _, range)| &self.pieces[range.clone()])
            .map(|p| (p.layer, p.rect, p.net))
    }

    /// Where a label is, if it is on a wire.
    pub fn label_place(&self, id: LabelId) -> Option<(LayerIndex, Point)> {
        let (label, piece) = self.labels.get(&id)?;
        Some((self.pieces[(*piece)?].layer, label.at))
    }

    /// A label as it was when the nets were worked out.
    pub fn label(&self, id: LabelId) -> Option<&Label> {
        self.labels.get(&id).map(|l| &l.0)
    }

    /// Everything odd about the names: first the names that are joined, then
    /// those that are apart, then labels that aren't on a wire.
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        let mut named: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, net) in self.nets.iter().enumerate() {
            for name in &net.names {
                named.entry(name).or_default().push(i);
            }
            let text = |id: &LabelId| self.labels[id].0.text.as_str();
            let Some((first, others)) = net.names.split_first() else {
                continue;
            };
            // One problem for each extra name.
            for other in others {
                let pairs = net
                    .labels
                    .iter()
                    .filter(|l| text(l) == first)
                    .flat_map(|a| {
                        let others = net.labels.iter().filter(|l| text(l) == other);
                        others.map(move |b| (*a, *b))
                    });
                let nearest = pairs.min_by_key(|(a, b)| {
                    let (p, q) = (self.labels[a].0.at, self.labels[b].0.at);
                    (p.x - q.x).abs() + (p.y - q.y).abs()
                });
                if let Some((a, b)) = nearest {
                    out.push(Problem::Joined { net: i, a, b });
                }
            }
        }
        for (name, nets) in named {
            if nets.len() > 1 {
                let name = name.to_owned();
                out.push(Problem::Apart { name, nets });
            }
        }
        out.extend(self.stray.iter().map(|id| Problem::Stray(*id)));
        out
    }

    /// The shortest way along the wires from one label to another, as a line
    /// of level and upright parts that never leaves the wires. Empty if they aren't joined.
    pub fn route(&self, from: LabelId, to: LabelId) -> Vec<Point> {
        let place = |id| {
            let (label, piece) = self.labels.get(&id)?;
            Some((label.at, (*piece)?))
        };
        match (place(from), place(to)) {
            (Some(a), Some(b)) => self.route_between(a, b),
            _ => Vec::new(),
        }
    }

    /// The shortest way along the wires between two places, each a layer and a
    /// point on it, like [`route`](Self::route).
    pub fn way(&self, from: (LayerIndex, Point), to: (LayerIndex, Point)) -> Vec<Point> {
        let place = |(layer, p)| Some((p, self.piece_at(layer, p)?));
        match (place(from), place(to)) {
            (Some(a), Some(b)) => self.route_between(a, b),
            _ => Vec::new(),
        }
    }

    fn route_between(&self, from: (Point, usize), to: (Point, usize)) -> Vec<Point> {
        let ((start, first), (end, last)) = (from, to);
        let net = self.pieces[first].net;
        if net != self.pieces[last].net {
            return Vec::new();
        }
        let mut near: HashMap<usize, Vec<usize>> = HashMap::new();
        for &(a, b) in self.joins.iter().filter(|j| self.pieces[j.0].net == net) {
            near.entry(a).or_default().push(b);
            near.entry(b).or_default().push(a);
        }
        // Dijkstra's algorithm. The line enters each piece where it touches the
        // one before, as near as it can to where it was.
        let mut best: HashMap<usize, (i64, Point, usize)> = HashMap::new();
        let mut queue = BinaryHeap::new();
        best.insert(first, (0, start, first));
        queue.push(Reverse((0, first)));
        while let Some(Reverse((far, piece))) = queue.pop() {
            let (known, at, _) = best[&piece];
            if far > known {
                continue;
            }
            if piece == last {
                break;
            }
            for &next in near.get(&piece).into_iter().flatten() {
                let door = shared(self.pieces[piece].rect, self.pieces[next].rect);
                let p = Point::new(
                    middle(at.x, door.x0, door.x1),
                    middle(at.y, door.y0, door.y1),
                );
                // Changing layer counts for a little, so that the line doesn't
                // do it needlessly.
                let far = far + (p.x - at.x).abs() + (p.y - at.y).abs() + 1;
                if best.get(&next).is_none_or(|b| far < b.0) {
                    best.insert(next, (far, p, piece));
                    queue.push(Reverse((far, next)));
                }
            }
        }
        let mut line = vec![end];
        let mut at = last;
        while at != first {
            let (_, p, before) = best[&at];
            line.push(p);
            at = before;
        }
        line.push(start);
        line.reverse();
        // Go along and then up, as wires do. Both corners of a step are in the
        // same rectangle, so this stays on the wire.
        let corners = line
            .windows(2)
            .flat_map(|w| [w[0], Point::new(w[1].x, w[0].y)]);
        let mut square: Vec<Point> = corners.chain([end]).collect();
        square.dedup();
        square
    }
}

/// Where two rectangles overlap, or the edge they share.
fn shared(a: Rect, b: Rect) -> Rect {
    Rect::new(
        a.x0.max(b.x0),
        a.y0.max(b.y0),
        a.x1.min(b.x1),
        a.y1.min(b.y1),
    )
}

/// The nearest place to `at` between `low` and `high` that keeps clear of both
/// ends, so that a line looks as if it is inside the wire.
fn middle(at: i64, low: i64, high: i64) -> i64 {
    let room = (high - low) / 4;
    at.clamp(low + room, high - room)
}

impl Problem {
    /// What is odd, in one line. `nets` must be what found the problem.
    pub fn title(&self, nets: &Nets) -> String {
        let name = |id| nets.label(id).map_or("?", |l| l.text.as_str());
        match self {
            Problem::Joined { a, b, .. } => {
                format!("{} and {} are joined together", name(*a), name(*b))
            }
            Problem::Apart { name, nets } => {
                format!("{name} is in {} separate parts", nets.len())
            }
            Problem::Stray(id) => format!("The label {} isn't on a wire", name(*id)),
        }
    }

    /// What it means and what to do about it.
    pub fn explain(&self) -> &'static str {
        match self {
            Problem::Joined { .. } => {
                "Both names are on the same wire. If they should be two wires, this is a short \
                 circuit: follow the line from one label to the other to find where they meet."
            }
            Problem::Apart { .. } => {
                "Nothing in this cell joins them. That's fine if they get joined outside it. \
                 If not, a connection is missing."
            }
            Problem::Stray(_) => {
                "It doesn't name anything here. Move it onto its wire, or check that it's on the \
                 right layer."
            }
        }
    }
}
