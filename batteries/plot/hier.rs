//! The rarer layouts: a tree as nested rectangles (a treemap) or as rings (a sunburst), and flows
//! between steps (a Sankey diagram).

use super::m;
use alloc::vec;
use alloc::vec::Vec;

/// A tree from its rows: each row's parent (a row index, or none for a root) and its own value.
/// A node's value is its own and its children's together.
pub struct Tree {
    pub parent: Vec<Option<usize>>,
    pub value: Vec<f64>,
    pub kids: Vec<Vec<usize>>,
    pub depth: Vec<usize>,
    pub roots: Vec<usize>,
}

impl Tree {
    pub fn new(parent: Vec<Option<usize>>, own: &[f64]) -> Tree {
        let n = parent.len();
        let mut kids = vec![Vec::new(); n];
        let mut roots = Vec::new();
        // (A parent that is not a row, or a loop, makes a root.)
        let mut parent = parent;
        for i in 0..n {
            let mut seen = 0;
            let mut p = parent[i];
            while let Some(q) = p {
                if q >= n || q == i || seen > n {
                    parent[i] = None;
                    break;
                }
                p = parent[q];
                seen += 1;
            }
        }
        for i in 0..n {
            match parent[i] {
                Some(p) => kids[p].push(i),
                None => roots.push(i),
            }
        }
        let mut value: Vec<f64> = own.iter().map(|v| if v.is_nan() || *v < 0.0 { 0.0 } else { *v }).collect();
        value.resize(n, 0.0);
        let mut depth = vec![0; n];
        // Deepest first: a node's children are summed before it.
        let mut order = Vec::with_capacity(n);
        let mut stack: Vec<usize> = roots.clone();
        while let Some(i) = stack.pop() {
            order.push(i);
            for &k in &kids[i] {
                depth[k] = depth[i] + 1;
                stack.push(k);
            }
        }
        for &i in order.iter().rev() {
            if let Some(p) = parent[i] {
                value[p] += value[i];
            }
        }
        for k in &mut kids {
            m::order(k, &|i| -value[i]);
        }
        Tree { parent, value, kids, depth, roots }
    }
}

/// Squarified rectangles (Bruls, Huizing and van Wijk, "Squarified Treemaps", 2000): children laid
/// in rows along the shorter side, a row taking another child while that makes its worst aspect
/// ratio no worse. `rect` is x, y, w, h; `top` is room kept at a parent's head for its name, `pad`
/// room between siblings. Every node's rectangle, by row (zero size for one with no value).
pub fn treemap(t: &Tree, rect: [f64; 4], top: f64, pad: f64) -> Vec<[f64; 4]> {
    let n = t.parent.len();
    let mut out = vec![[0.0; 4]; n];
    let roots = &t.roots;
    let place = |items: &[usize], r: [f64; 4], out: &mut Vec<[f64; 4]>| {
        let vals: Vec<f64> = items.iter().map(|i| t.value[*i]).collect();
        let rs = squarify(&vals, r);
        for (k, i) in items.iter().enumerate() {
            out[*i] = rs[k];
        }
    };
    place(roots, rect, &mut out);
    let mut stack: Vec<usize> = roots.clone();
    while let Some(i) = stack.pop() {
        if t.kids[i].is_empty() {
            continue;
        }
        let r = out[i];
        let inner = [
            r[0] + pad,
            r[1] + top.min(r[3] / 3.0) + pad,
            (r[2] - 2.0 * pad).max(0.0),
            (r[3] - top.min(r[3] / 3.0) - 2.0 * pad).max(0.0),
        ];
        place(&t.kids[i], inner, &mut out);
        // Room between siblings: each child shrunk by half the room a side.
        for &k in &t.kids[i] {
            let c = &mut out[k];
            let h = pad / 2.0;
            *c = [c[0] + h, c[1] + h, (c[2] - pad).max(0.0), (c[3] - pad).max(0.0)];
            stack.push(k);
        }
    }
    out
}

/// Rectangles for values (largest first) filling `r` in proportion.
pub fn squarify(values: &[f64], r: [f64; 4]) -> Vec<[f64; 4]> {
    let total: f64 = values.iter().sum();
    let mut out = vec![[r[0], r[1], 0.0, 0.0]; values.len()];
    if total <= 0.0 || r[2] <= 0.0 || r[3] <= 0.0 {
        return out;
    }
    let k = r[2] * r[3] / total;
    let areas: Vec<f64> = values.iter().map(|v| v * k).collect();
    let (mut x, mut y, mut w, mut h) = (r[0], r[1], r[2], r[3]);
    let mut i = 0;
    while i < areas.len() {
        let side = w.min(h);
        let worst = |a: usize, b: usize| {
            let s: f64 = areas[a..b].iter().sum();
            let (lo, hi) = m::extent(areas[a..b].iter().copied());
            if s <= 0.0 || lo <= 0.0 {
                return f64::INFINITY;
            }
            let s2 = s * s;
            let w2 = side * side;
            (w2 * hi / s2).max(s2 / (w2 * lo))
        };
        let mut j = i + 1;
        while j < areas.len() && areas[j] > 0.0 && worst(i, j + 1) <= worst(i, j) {
            j += 1;
        }
        let s: f64 = areas[i..j].iter().sum();
        let thick = if side > 0.0 { s / side } else { 0.0 };
        let mut at = 0.0;
        for k in i..j {
            let len = if thick > 0.0 { areas[k] / thick } else { 0.0 };
            out[k] = if w >= h { [x, y + at, thick, len] } else { [x + at, y, len, thick] };
            at += len;
        }
        if w >= h {
            x += thick;
            w -= thick;
        } else {
            y += thick;
            h -= thick;
        }
        i = j;
        // (Values of zero at the end take no room.)
        while i < areas.len() && areas[i] <= 0.0 {
            out[i] = [x, y, 0.0, 0.0];
            i += 1;
        }
    }
    out
}

/// A sunburst: each node's angles (a share of its parent's, in proportion to value) and its ring
/// (depth). A single root is the middle disc.
pub fn partition(t: &Tree, start: f64, end: f64) -> Vec<(f64, f64)> {
    let n = t.parent.len();
    let mut out = vec![(start, start); n];
    let total: f64 = t.roots.iter().map(|r| t.value[*r]).sum();
    let mut at = start;
    for &r in &t.roots {
        let sweep = if total > 0.0 { t.value[r] / total * (end - start) } else { 0.0 };
        out[r] = (at, at + sweep);
        at += sweep;
    }
    let mut stack = t.roots.clone();
    while let Some(i) = stack.pop() {
        let (a0, a1) = out[i];
        let sum: f64 = t.kids[i].iter().map(|k| t.value[*k]).sum();
        let room = if t.value[i] > 0.0 { (a1 - a0) * (sum / t.value[i]).min(1.0) } else { 0.0 };
        let mut at = a0;
        for &k in &t.kids[i] {
            let sweep = if sum > 0.0 { t.value[k] / sum * room } else { 0.0 };
            out[k] = (at, at + sweep);
            at += sweep;
            stack.push(k);
        }
    }
    out
}

/// A Sankey diagram laid out: nodes in columns by how many steps from a source they are (sinks in
/// the last column), each as tall as what flows through it, moved by turns towards the middle of
/// what it is joined to (right to left, then left to right, a little less each turn), and pushed
/// apart where they overlap. Links leave and reach their nodes in the order of the other end.
pub struct Sankey {
    /// Per node: x, y, w, h.
    pub nodes: Vec<[f64; 4]>,
    /// Per link: the y of its top at the source and at the target, and its thickness.
    pub links: Vec<(f64, f64, f64)>,
    pub column: Vec<usize>,
}

pub fn sankey(
    n: usize,
    src: &[usize],
    dst: &[usize],
    val: &[f64],
    rect: [f64; 4],
    node_w: f64,
    pad: f64,
    turns: usize,
) -> Sankey {
    let links = src.len();
    let v: Vec<f64> = val.iter().map(|x| if x.is_nan() || *x < 0.0 { 0.0 } else { *x }).collect();
    let mut ins = vec![0.0; n];
    let mut outs = vec![0.0; n];
    for l in 0..links {
        if src[l] < n && dst[l] < n {
            outs[src[l]] += v[l];
            ins[dst[l]] += v[l];
        }
    }
    let value: Vec<f64> = (0..n).map(|i| ins[i].max(outs[i])).collect();
    // Columns: the longest way from a source, links back over a loop passed over.
    let mut depth = vec![0usize; n];
    for _ in 0..n {
        let mut moved = false;
        for l in 0..links {
            let (s, t) = (src[l], dst[l]);
            if s < n && t < n && s != t && depth[t] < depth[s] + 1 && depth[s] + 1 < n {
                depth[t] = depth[s] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let last = depth.iter().copied().max().unwrap_or(0);
    // A node nothing leaves stands in the last column.
    for i in 0..n {
        if outs[i] == 0.0 && ins[i] > 0.0 {
            depth[i] = last;
        }
    }
    let cols = last + 1;
    let mut by_col: Vec<Vec<usize>> = vec![Vec::new(); cols];
    for i in 0..n {
        by_col[depth[i]].push(i);
    }
    let ky = by_col
        .iter()
        .filter(|c| !c.is_empty())
        .map(|c| {
            let sum: f64 = c.iter().map(|i| value[*i]).sum();
            let room = rect[3] - pad * (c.len() as f64 - 1.0);
            if sum > 0.0 {
                room.max(1.0) / sum
            } else {
                f64::INFINITY
            }
        })
        .fold(f64::INFINITY, f64::min);
    let ky = if ky.is_finite() { ky } else { 1.0 };
    let step = if cols > 1 { (rect[2] - node_w) / (cols - 1) as f64 } else { 0.0 };
    let mut nodes = vec![[0.0; 4]; n];
    for (c, col) in by_col.iter().enumerate() {
        let mut y = rect[1];
        for &i in col {
            let h = value[i] * ky;
            nodes[i] = [rect[0] + c as f64 * step, y, node_w, h];
            y += h + pad;
        }
    }
    let centre = |r: &[f64; 4]| r[1] + r[3] / 2.0;
    let mut alpha = 1.0;
    for _ in 0..turns {
        // Right to left: each node towards what it flows into; then left to right.
        for back in [true, false] {
            let order: Vec<usize> = if back { (0..cols).rev().collect() } else { (0..cols).collect() };
            for c in order {
                for &i in &by_col[c] {
                    let (mut sum, mut w) = (0.0, 0.0);
                    for l in 0..links {
                        let other = if back && src[l] == i {
                            dst[l]
                        } else if !back && dst[l] == i {
                            src[l]
                        } else {
                            continue;
                        };
                        if other < n && other != i {
                            sum += centre(&nodes[other]) * v[l];
                            w += v[l];
                        }
                    }
                    if w > 0.0 {
                        let to = sum / w;
                        nodes[i][1] += (to - centre(&nodes[i])) * alpha;
                    }
                }
                settle(&mut nodes, &by_col[c], rect, pad);
            }
        }
        alpha *= 0.85;
    }
    // Where each link leaves and reaches: in the order of the other end, top first.
    let mut out_at: Vec<f64> = (0..n).map(|i| nodes[i][1]).collect();
    let mut in_at: Vec<f64> = out_at.clone();
    let mut by_src: Vec<usize> = (0..links).collect();
    m::order(&mut by_src, &|l| nodes[dst[l].min(n - 1)][1]);
    let mut by_dst: Vec<usize> = (0..links).collect();
    m::order(&mut by_dst, &|l| nodes[src[l].min(n - 1)][1]);
    let mut link_out = vec![(0.0, 0.0, 0.0); links];
    for &l in &by_src {
        if src[l] < n {
            link_out[l].0 = out_at[src[l]];
            out_at[src[l]] += v[l] * ky;
            link_out[l].2 = v[l] * ky;
        }
    }
    for &l in &by_dst {
        if dst[l] < n {
            link_out[l].1 = in_at[dst[l]];
            in_at[dst[l]] += v[l] * ky;
        }
    }
    Sankey { nodes, links: link_out, column: depth }
}

/// A column's nodes put in order and pushed apart, then back up if the last runs out of room.
fn settle(nodes: &mut [[f64; 4]], col: &[usize], rect: [f64; 4], pad: f64) {
    let mut order: Vec<usize> = col.to_vec();
    m::order(&mut order, &|i| nodes[i][1]);
    let mut y = rect[1];
    for &i in &order {
        if nodes[i][1] < y {
            nodes[i][1] = y;
        }
        y = nodes[i][1] + nodes[i][3] + pad;
    }
    let mut bottom = rect[1] + rect[3];
    for &i in order.iter().rev() {
        if nodes[i][1] + nodes[i][3] > bottom {
            nodes[i][1] = bottom - nodes[i][3];
        }
        bottom = nodes[i][1] - pad;
    }
}
