//! The pictures of the rarer layouts, as `scene.rs` makes the rest: a treemap, a sunburst and a
//! Sankey diagram. They are a battery of their own (`batteries/layouts`), so a page that draws
//! only the common charts does not carry them.
//!
//! - treemap and sunburst: a row a node; `parent` is the row of its parent (none for a root),
//!   `value` its own value, `name` its name (a category);
//! - sankey: a row a link; `from` and `to` are its two nodes (codes of one dictionary, which
//!   `name` names), `value` how much flows.

use super::data::Frame;
use super::hier;
use super::json::J;
use super::layout;
use super::out::{self, Out};
use super::scene::{rect_of, Drawn, Hit};
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;

pub fn build(f: &mut Frame, spec: &J, drawn: &mut Drawn) -> Out {
    let mut o = Out::default();
    let plot = rect_of(spec.get("plot"));
    *drawn = Drawn { plot, ..Drawn::default() };
    let mk = spec.a("marks").first().cloned().unwrap_or(J::Null);
    let col = |k: &str| match mk.get(k) {
        J::Str(s) => f.col(s),
        _ => None,
    };
    let hidden: Vec<i32> = spec.nums("hidden").iter().map(|v| *v as i32).collect();
    match spec.s("kind") {
        "treemap" | "sunburst" => {
            let (Some(pc), Some(vc)) = (col("parent"), col("value")) else { return o };
            let name = col("name");
            let n = f.len;
            let parent: Vec<Option<usize>> = (0..n)
                .map(|i| {
                    let p = f.at(pc, i);
                    if p.is_nan() || p < 0.0 {
                        None
                    } else {
                        Some(p as usize)
                    }
                })
                .collect();
            let own: Vec<f64> = (0..n).map(|i| f.at(vc, i)).collect();
            let t = hier::Tree::new(parent, &own);
            // Each node coloured as the top branch it is under.
            let mut branch = vec![0usize; n];
            for i in 0..n {
                let mut j = i;
                while let Some(p) = t.parent[j] {
                    if t.parent[p].is_none() && t.roots.len() == 1 {
                        break;
                    }
                    j = p;
                }
                branch[i] = t
                    .roots
                    .iter()
                    .position(|r| *r == j)
                    .unwrap_or_else(|| t.kids.iter().flatten().position(|k| *k == j).unwrap_or(0));
            }
            // (One root: its children are the branches.)
            if t.roots.len() == 1 {
                let r = t.roots[0];
                for i in 0..n {
                    let mut j = i;
                    while let Some(p) = t.parent[j] {
                        if p == r {
                            break;
                        }
                        j = p;
                    }
                    branch[i] = t.kids[r].iter().position(|k| *k == j).unwrap_or(0);
                }
            }
            if spec.s("kind") == "treemap" {
                let single = t.roots.len() == 1;
                // (A single root is the frame, not a box of its own: its children fill the plot.)
                let rects = if single {
                    hier::treemap(&t, [plot[0] - 2.0, plot[1] - 18.0, plot[2] + 4.0, plot[3] + 20.0], 16.0, 2.0)
                } else {
                    hier::treemap(&t, plot, 16.0, 2.0)
                };
                let most = t.depth.iter().copied().max().unwrap_or(0);
                let mut by_depth: Vec<Vec<f64>> = vec![Vec::new(); most + 1];
                let mut labels = Vec::new();
                for i in 0..n {
                    let r = rects[i];
                    if r[2] <= 0.5
                        || r[3] <= 0.5
                        || (single && Some(i) == t.roots.first().copied())
                        || hidden.contains(&(branch[i] as i32))
                    {
                        continue;
                    }
                    by_depth[t.depth[i]].extend_from_slice(&[r[0], r[1], r[2], r[3], branch[i] as f64]);
                    if let Some(nc) = name {
                        let leaf = t.kids[i].is_empty();
                        if r[2] > 30.0 && r[3] > 14.0 {
                            labels.extend_from_slice(&[
                                r[0] + 4.0,
                                r[1] + if leaf { 4.0 } else { 2.0 },
                                f.at(nc, i),
                                r[2] - 8.0,
                            ]);
                        }
                    }
                    drawn.hits.push(Hit::Rect {
                        r,
                        mark: 0,
                        series: branch[i] as i32,
                        row: i,
                        v: [t.value[i], t.depth[i] as f64, 0.0, 0.0],
                    });
                }
                for (dpt, items) in by_depth.iter().enumerate() {
                    o.rects(out::BY, 2 << 8, items, if dpt + 1 == by_depth.len() || most == 0 { 0.9 } else { 0.35 });
                }
                if let Some(nc) = name {
                    o.text(out::FG, out::T_CAT, out::LEFT, out::TOP, 11, true, &labels, nc as u32, 0);
                }
                // The smallest boxes last, so the pointer finds the innermost.
            } else {
                let (cx, cy) = (plot[0] + plot[2] / 2.0, plot[1] + plot[3] / 2.0);
                let r = plot[2].min(plot[3]) / 2.0;
                let angles = hier::partition(&t, 0.0, 2.0 * PI);
                let single = t.roots.len() == 1;
                let most = t.depth.iter().copied().max().unwrap_or(0) + 1;
                let ring = r / (most as f64 + if single { 0.0 } else { 0.5 });
                let mut items = Vec::new();
                let mut labels = Vec::new();
                for i in 0..n {
                    let (a0, a1) = angles[i];
                    if a1 - a0 <= 1e-4 || hidden.contains(&(branch[i] as i32)) {
                        continue;
                    }
                    let d = t.depth[i] as f64;
                    let (r0, r1) = if single {
                        if d == 0.0 {
                            (0.0, ring)
                        } else {
                            (d * ring, (d + 1.0) * ring)
                        }
                    } else {
                        ((d + 0.5) * ring, (d + 1.5) * ring)
                    };
                    let c = if single && d == 0.0 { f64::NAN } else { branch[i] as f64 };
                    items.extend_from_slice(&[cx, cy, r0, r1 - 1.0, a0, a1, c]);
                    if let Some(nc) = name {
                        if (a1 - a0) * (r0 + r1) / 2.0 > 36.0 && r1 - r0 > 14.0 {
                            let (lx, ly) = layout::polar(cx, cy, (r0 + r1) / 2.0, (a0 + a1) / 2.0);
                            labels.extend_from_slice(&[
                                lx,
                                ly,
                                f.at(nc, i),
                                (r1 - r0).min((a1 - a0) * (r0 + r1) / 2.0) - 4.0,
                            ]);
                        }
                    }
                    drawn.hits.push(Hit::Arc {
                        c: [cx, cy, r0, r1, a0, a1],
                        mark: 0,
                        series: branch[i] as i32,
                        row: i,
                        v: t.value[i],
                    });
                }
                o.arcs(out::BY, 0, &items, 0.9, 0.004);
                if let Some(nc) = name {
                    o.text(out::FG, out::T_CAT, out::CENTER, out::MIDDLE, 11, false, &labels, nc as u32, 0);
                }
            }
        }
        "sankey" => {
            let (Some(sc), Some(dc), Some(vc)) = (col("from"), col("to"), col("value")) else { return o };
            let n = f.len;
            let nodes = (f.cols[sc].cats.max(f.cols[dc].cats) as usize)
                .max((0..n).map(|i| f.at(sc, i).max(f.at(dc, i)) as usize + 1).max().unwrap_or(0));
            let src: Vec<usize> = (0..n).map(|i| f.at(sc, i).max(0.0) as usize).collect();
            let dst: Vec<usize> = (0..n).map(|i| f.at(dc, i).max(0.0) as usize).collect();
            let val: Vec<f64> = (0..n).map(|i| f.at(vc, i)).collect();
            let s = hier::sankey(nodes, &src, &dst, &val, plot, mk.f("nodeWidth", 12.0), mk.f("pad", 10.0), 8);
            let cols = s.column.iter().copied().max().unwrap_or(0);
            for l in 0..n {
                let (a, b) = (src[l], dst[l]);
                if a >= nodes || b >= nodes || hidden.contains(&(a as i32)) {
                    continue;
                }
                let (y0, y1, w) = s.links[l];
                let x0 = s.nodes[a][0] + s.nodes[a][2];
                let x1 = s.nodes[b][0];
                let xm = (x0 + x1) / 2.0;
                // The top edge out, the bottom edge back.
                let pts = [
                    x0,
                    y0,
                    xm,
                    y0,
                    xm,
                    y1,
                    x1,
                    y1,
                    x1,
                    y1,
                    x1,
                    y1 + w,
                    x1,
                    y1 + w,
                    xm,
                    y1 + w,
                    xm,
                    y0 + w,
                    x0,
                    y0 + w,
                    x0,
                    y0 + w,
                    x0,
                    y0,
                    x0,
                    y0,
                ];
                o.path(a as i32, out::FILL | out::CLOSED | out::CUBIC, &pts, 0.0, 0.35, 0.0);
                drawn.hits.push(Hit::Ribbon { x0, y0, x1, y1, w, row: l, v: [val[l], a as f64, b as f64, 0.0] });
            }
            let mut items = Vec::new();
            let (mut left, mut right) = (Vec::new(), Vec::new());
            let name = col("name").unwrap_or(sc);
            for i in 0..nodes {
                let r = s.nodes[i];
                if r[3] <= 0.0 {
                    continue;
                }
                items.extend_from_slice(&[r[0], r[1], r[2], r[3].max(1.0), i as f64]);
                let last = s.column[i] == cols && cols > 0;
                if last {
                    left.extend_from_slice(&[r[0] - 6.0, r[1] + r[3] / 2.0, i as f64, 0.0]);
                } else {
                    right.extend_from_slice(&[r[0] + r[2] + 6.0, r[1] + r[3] / 2.0, i as f64, 0.0]);
                }
                let flow: f64 = (0..n)
                    .filter(|l| src[*l] == i)
                    .map(|l| val[l])
                    .sum::<f64>()
                    .max((0..n).filter(|l| dst[*l] == i).map(|l| val[l]).sum());
                drawn.hits.push(Hit::Rect {
                    r,
                    mark: 0,
                    series: i as i32,
                    row: i,
                    v: [flow, i as f64, s.column[i] as f64, 0.0],
                });
            }
            o.rects(out::BY, 0, &items, 1.0);
            o.text(out::FG, out::T_CAT, out::RIGHT, out::MIDDLE, 12, false, &left, name as u32, 0);
            o.text(out::FG, out::T_CAT, out::LEFT, out::MIDDLE, 12, false, &right, name as u32, 0);
        }
        _ => {}
    }
    o
}
