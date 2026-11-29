//! The plot battery (`batteries/plot`), natively: scales and their ticks (time across a change
//! of the clocks, a leap day, a new year), stacks, bins and the other numbers, the reduction of a
//! line (it must reach every pixel column's true least and most), and the layouts' promises.

use crate::plot::data::Frame;
use crate::plot::json;
use crate::plot::scale::{self, Kind, Scale, Zone, DAY, HOUR};
use crate::plot::{hier, hit, layout, m, out, reduce, scene, stats, wire};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn utc(y: i64, mo: i64, d: i64, h: i64) -> f64 {
    scale::days_from_civil(y, mo, d) as f64 * DAY + h as f64 * HOUR
}

/// New York in 2026: clocks forward at 02:00 on 8 March (07:00 UTC), back at 02:00 on 1 November
/// (06:00 UTC).
fn new_york() -> Zone {
    Zone { at: vec![(-1e15, -5.0 * HOUR), (utc(2026, 3, 8, 7), -4.0 * HOUR), (utc(2026, 11, 1, 6), -5.0 * HOUR)] }
}

fn vals(ts: &[scale::Tick]) -> Vec<f64> {
    ts.iter().map(|t| t.v).collect()
}

#[test]
fn plot_math() {
    for x in [0.5, 1.0, 2.0, 10.0, 1e-5, 12345.678, 1e300] {
        assert!((m::ln(x) - x.ln()).abs() < 1e-12 * (1.0 + x.ln().abs()), "ln {x}");
    }
    for x in [-20.0, -1.0, 0.0, 0.5, 3.0, 50.0] {
        assert!((m::exp(x) - x.exp()).abs() <= 1e-12 * x.exp(), "exp {x}");
    }
    for a in [-7.0, -3.2, -1.0, 0.0, 0.3, 1.5707963, 2.0, 6.0, 100.0] {
        let (s, c) = m::sincos(a);
        assert!((s - f64::sin(a)).abs() < 1e-12 && (c - f64::cos(a)).abs() < 1e-12, "sincos {a}");
    }
    for (y, x) in [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (0.0, -1.0), (3.0, 0.2), (-0.1, 5.0)] {
        assert!((m::atan2(y, x) - f64::atan2(y, x)).abs() < 1e-12, "atan2 {y} {x}");
    }
    assert_eq!(m::log10(1000.0), 3.0);
    assert_eq!(m::pow10(-3), 0.001);
    let mut v = vec![3.0, f64::NAN, -1.0, 2.0, 2.0, 0.5];
    m::sort(&mut v);
    assert_eq!(&v[..5], &[-1.0, 0.5, 2.0, 2.0, 3.0]);
    assert!(v[5].is_nan());
}

#[test]
fn plot_json_numbers() {
    let j = json::parse(r#"{"a": 1777000000000, "b": 0.1, "c": -2.5e-3, "d": [1, 2], "s": "xé\n"}"#).unwrap();
    assert_eq!(j.f("a", 0.0), 1777000000000.0);
    assert_eq!(j.f("b", 0.0), 0.1);
    assert_eq!(j.f("c", 0.0), -0.0025);
    assert_eq!(j.pair("d"), Some((1.0, 2.0)));
    assert_eq!(j.s("s"), "xé\n");
    assert!(json::parse("{\"a\": }").is_none());
}

#[test]
fn plot_linear_ticks() {
    // The old bar chart's ticks: 0 to 400 in hundreds for a largest value of 305.
    let mut s = Scale::new(Kind::Linear, 0.0, 305.0, 200.0, 0.0);
    s.nice(4);
    assert_eq!((s.d0, s.d1), (0.0, 400.0));
    assert_eq!(vals(&s.ticks(4)), vec![0.0, 100.0, 200.0, 300.0, 400.0]);
    // No drift: these are the decimals as written.
    let s = Scale::new(Kind::Linear, 0.1, 0.3, 0.0, 100.0);
    assert_eq!(vals(&s.ticks(5)), vec![0.1, 0.15, 0.2, 0.25, 0.3]);
    assert_eq!(s.decimals(5), 2);
    let s = Scale::new(Kind::Linear, -0.7, 0.7, 0.0, 100.0);
    let t = vals(&s.ticks(6));
    assert!(t.contains(&0.0) && t.iter().all(|v| (v * 10.0).round() / 10.0 == *v), "{t:?}");
    // A reversed range, and the map back.
    let s = Scale::new(Kind::Linear, 0.0, 50.0, 300.0, 0.0);
    assert_eq!(s.map(25.0), 150.0);
    assert!(near(s.invert(60.0), 40.0));
    // One value: still a domain.
    let s = Scale::new(Kind::Linear, 5.0, 5.0, 0.0, 10.0);
    assert_eq!(s.map(5.0), 5.0);
}

#[test]
fn plot_log_symlog_pow() {
    let s = Scale::new(Kind::Log, 1.0, 1000.0, 0.0, 300.0);
    assert!(near(s.map(10.0), 100.0) && near(s.map(100.0), 200.0));
    let t = vals(&s.ticks(10));
    assert!([1.0, 10.0, 100.0, 1000.0].iter().all(|v| t.contains(v)), "{t:?}");
    assert!(t.contains(&2.0) && t.contains(&500.0), "few decades: 2 and 5 between: {t:?}");
    let mut s = Scale::new(Kind::Log, 3.0, 4200.0, 0.0, 1.0);
    s.nice(5);
    assert_eq!((s.d0, s.d1), (1.0, 10000.0));
    let s = Scale::new(Kind::Symlog, -1000.0, 1000.0, 0.0, 200.0);
    assert!(near(s.map(0.0), 100.0));
    assert!(near(s.map(10.0) - 100.0, 100.0 - s.map(-10.0)));
    assert!(near(s.invert(s.map(250.0)), 250.0));
    let t = vals(&s.ticks(8));
    assert!(t.contains(&0.0) && t.contains(&1000.0) && t.contains(&-1000.0), "{t:?}");
    let mut s = Scale::new(Kind::Pow, 0.0, 100.0, 0.0, 10.0);
    s.k = 0.5;
    assert!(near(s.map(25.0), 5.0));
    assert!(near(s.invert(5.0), 25.0));
}

#[test]
fn plot_band_point() {
    let s = Scale::band(4, 0.0, 400.0, 0.2, 0.1);
    let (start, w) = s.bar(0.0);
    // Four bands over 4.2 steps: each a step of 400 / 4.2, 80% of it a bar.
    assert!(near(w, 400.0 / 4.2 * 0.8));
    assert!(near(start, 400.0 / 4.2 * 0.2));
    assert!(near(s.mid(3.0), 400.0 / 4.2 * 3.6));
    assert_eq!(vals(&s.ticks(10)), vec![0.0, 1.0, 2.0, 3.0]);
    // 50,000 categories, zoomed to 100 of them: only those are in view, and few are labelled.
    let mut s = Scale::band(50_000, 0.0, 800.0, 0.2, 0.0);
    s.d0 = 1000.0;
    s.d1 = 1100.0;
    assert_eq!(s.shown(), (1000, 1100));
    assert!(near(s.step(), 8.0));
    assert!(s.ticks(10).len() <= 10);
    let p = Scale::point(3, 0.0, 100.0, 0.5);
    assert!(near(p.map(0.0), 100.0 / 6.0) && near(p.map(2.0), 500.0 / 6.0));
}

#[test]
fn plot_civil_days() {
    for (y, mo, d) in [(1970, 1, 1), (2000, 2, 29), (2026, 11, 28), (1969, 12, 31), (1600, 3, 1), (2400, 12, 31)] {
        assert_eq!(scale::civil_from_days(scale::days_from_civil(y, mo, d)), (y, mo, d));
    }
    assert_eq!(scale::days_from_civil(1970, 1, 1), 0);
    // 1 January 2026 was a Thursday.
    assert_eq!(scale::fields(utc(2026, 1, 1, 0)).wd, 4);
}

#[test]
fn plot_time_ticks_utc() {
    // Six hours: hourly or so, each on the hour.
    let s = Scale::new(Kind::Time, utc(2026, 5, 4, 0) + 1.0, utc(2026, 5, 4, 6), 0.0, 600.0);
    let t = s.ticks(6);
    assert!(t.len() >= 5, "{t:?}");
    for k in &t {
        assert_eq!(k.v % HOUR, 0.0);
    }
    // Months, each on the 1st at midnight, a month's level; January's a year's.
    let s = Scale::new(Kind::Time, utc(2025, 9, 15, 0), utc(2026, 3, 2, 0), 0.0, 600.0);
    let t = s.ticks(6);
    let want: Vec<f64> = [(2025, 10), (2025, 11), (2025, 12), (2026, 1), (2026, 2), (2026, 3)]
        .iter()
        .map(|(y, mo)| utc(*y, *mo, 1, 0))
        .collect();
    assert_eq!(vals(&t), want);
    assert_eq!(t[0].level, scale::U_MONTH);
    assert_eq!(t[3].level, scale::U_YEAR);
    // A new year inside daily ticks says the year.
    let s = Scale::new(Kind::Time, utc(2026, 12, 29, 0), utc(2027, 1, 3, 0), 0.0, 600.0);
    let t = s.ticks(6);
    let jan1 = t.iter().find(|k| k.v == utc(2027, 1, 1, 0)).expect("1 January");
    assert_eq!(jan1.level, scale::U_YEAR);
    assert!(t.iter().filter(|k| k.v != utc(2027, 1, 1, 0)).all(|k| k.level == scale::U_DAY));
    // A leap day is a day like any other.
    let s = Scale::new(Kind::Time, utc(2028, 2, 27, 0), utc(2028, 3, 2, 0), 0.0, 600.0);
    assert!(vals(&s.ticks(5)).contains(&utc(2028, 2, 29, 0)));
    // Decades.
    let s = Scale::new(Kind::Time, utc(1900, 1, 1, 0), utc(2030, 1, 1, 0), 0.0, 600.0);
    let t = s.ticks(6);
    assert!(t.len() >= 4 && t.len() <= 14, "{}", t.len());
    for k in &t {
        let f = scale::fields(k.v);
        assert!(f.mo == 1 && f.d == 1 && f.y % 10 == 0, "{f:?}");
    }
    // Milliseconds.
    let s = Scale::new(Kind::Time, 1000.0, 1100.0, 0.0, 600.0);
    assert!(vals(&s.ticks(5)).contains(&1060.0));
}

#[test]
fn plot_time_ticks_across_the_clocks() {
    let ny = new_york();
    // 8 March 2026 in New York, midnight to six: 02:00 never happened.
    let mut s = Scale::new(Kind::Time, utc(2026, 3, 8, 5), utc(2026, 3, 8, 10), 0.0, 600.0);
    s.zone = ny.clone();
    let t = s.ticks(6);
    let hours: Vec<i64> = t.iter().map(|k| scale::fields(ny.local(k.v)).h).collect();
    assert_eq!(hours, vec![0, 1, 3, 4, 5, 6], "local hours");
    assert!(t.windows(2).all(|w| w[1].v > w[0].v));
    assert_eq!(t[0].level, scale::U_DAY);
    // 1 November: 01:00 came twice; each tick still on an hour, none twice.
    let mut s = Scale::new(Kind::Time, utc(2026, 11, 1, 4), utc(2026, 11, 1, 9), 0.0, 600.0);
    s.zone = ny.clone();
    let t = s.ticks(6);
    for k in &t {
        let f = scale::fields(ny.local(k.v));
        assert!(f.mi == 0 && f.s == 0, "{f:?}");
    }
    assert!(t.windows(2).all(|w| w[1].v > w[0].v));
    // Days across the change: each tick at local midnight; the day of the change is 23 hours.
    let mut s = Scale::new(Kind::Time, utc(2026, 3, 5, 12), utc(2026, 3, 11, 12), 0.0, 600.0);
    s.zone = ny.clone();
    let t = s.ticks(6);
    for k in &t {
        let f = scale::fields(ny.local(k.v));
        assert!(f.h == 0 && f.mi == 0, "midnight: {f:?}");
    }
    let gaps: Vec<f64> = t.windows(2).map(|w| (w[1].v - w[0].v) / HOUR).collect();
    assert!(gaps.contains(&23.0), "{gaps:?}");
    // A wall time read twice is the first of the two; one skipped is when the clocks jumped.
    assert_eq!(ny.utc_of(utc(2026, 11, 1, 1)), utc(2026, 11, 1, 5));
    assert_eq!(ny.utc_of(utc(2026, 3, 8, 2) + 30.0 * 60000.0), utc(2026, 3, 8, 7));
    // Weeks start on the day asked.
    let mut s = Scale::new(Kind::Time, utc(2026, 1, 1, 0), utc(2026, 2, 20, 0), 0.0, 600.0);
    s.week = 1;
    let t = s.ticks(7);
    assert!(t.iter().all(|k| scale::fields(k.v).wd == 1), "Mondays");
}

#[test]
fn plot_stacks() {
    let v = vec![vec![1.0, 2.0, -1.0], vec![3.0, f64::NAN, -2.0]];
    let s = stats::stack(&v, stats::Offset::Zero);
    assert_eq!(s[0], (vec![0.0, 0.0, 0.0], vec![1.0, 2.0, -1.0]));
    assert_eq!(s[1], (vec![1.0, 2.0, -1.0], vec![4.0, 2.0, -3.0]));
    let e = stats::stack(&[vec![1.0, 2.0], vec![3.0, 2.0]], stats::Offset::Expand);
    assert_eq!(e[1].1, vec![1.0, 1.0]);
    assert_eq!(e[0].1, vec![0.25, 0.5]);
    let c = stats::stack(&[vec![2.0, 4.0], vec![2.0, 4.0]], stats::Offset::Center);
    assert_eq!(c[0].0, vec![-2.0, -4.0]);
    assert_eq!(c[1].1, vec![2.0, 4.0]);
    // A stream: the layers keep their thickness, about a middle near zero.
    let layers: Vec<Vec<f64>> = (0..4).map(|k| (0..50).map(|i| 1.0 + ((i * (k + 1)) % 7) as f64).collect()).collect();
    let w = stats::stack(&layers, stats::Offset::Wiggle);
    for (k, l) in layers.iter().enumerate() {
        for i in 0..50 {
            assert!(near(w[k].1[i] - w[k].0[i], l[i]));
        }
    }
    let mid: f64 = (0..50).map(|i| (w[0].0[i] + w[3].1[i]) / 2.0).sum::<f64>() / 50.0;
    assert!(mid.abs() < 1e-9, "{mid}");
}

#[test]
fn plot_bins_and_boxes() {
    let xs: Vec<f64> = (0..100).map(|i| i as f64).collect();
    let (edges, counts) = stats::bin(&xs, stats::Bins::Sturges);
    assert_eq!(counts.iter().sum::<f64>(), 100.0);
    assert!(edges[0] <= 0.0 && *edges.last().unwrap() > 99.0);
    let w = edges[1] - edges[0];
    assert!(edges.windows(2).all(|e| near(e[1] - e[0], w)));
    assert!([1.0, 2.0, 5.0, 10.0, 20.0, 50.0].contains(&w), "a nice width: {w}");
    let (_, c) = stats::bin(&xs, stats::Bins::Width(25.0));
    assert_eq!(c, vec![25.0, 25.0, 25.0, 25.0]);
    let (e, c) = stats::bin(&xs, stats::Bins::Fd);
    assert_eq!(c.iter().sum::<f64>(), 100.0);
    assert!(e.len() > 3);
    assert_eq!(stats::quantile(&[1.0, 2.0, 3.0, 4.0], 0.5), 2.5);
    let mut v: Vec<f64> = (1..=11).map(|i| i as f64).collect();
    v.push(100.0);
    let b = stats::boxed(&v);
    assert_eq!(b.median, 6.5);
    assert_eq!(b.outliers, vec![100.0]);
    assert_eq!(b.hi, 11.0);
    assert_eq!(b.lo, 1.0);
    let (places, dens) = stats::density(&[0.0, 0.0, 1.0, 5.0], 64, None);
    assert_eq!(places.len(), 64);
    let i0 = places.iter().position(|p| *p >= 0.0).unwrap();
    let i5 = places.len() - 1;
    assert!(dens[i0] > dens[i5], "more weight where more values are");
    // The density integrates to about one over the values' range (some lies past the ends).
    let step = places[1] - places[0];
    let area: f64 = dens.iter().sum::<f64>() * step;
    assert!(area > 0.5 && area < 1.05, "{area}");
}

#[test]
fn plot_fits_sums_ranks() {
    let xs: Vec<f64> = (0..20).map(|i| i as f64).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0 + if (*x as i64) % 2 == 0 { 0.5 } else { -0.5 }).collect();
    let (slope, icpt, _, fit, low, high) = stats::linear_fit(&xs, &ys, 5).unwrap();
    assert!((slope - 2.0).abs() < 0.05 && (icpt - 1.0).abs() < 0.5);
    assert!(low.iter().zip(&fit).zip(&high).all(|((l, f), h)| l < f && f < h));
    // The band is narrowest at the middle of the x's.
    assert!(high[2] - low[2] < high[0] - low[0]);
    let (px, py, _, _) = stats::loess(&xs, &ys, 0.5, 10);
    assert_eq!(px.len(), 10);
    assert!(py.iter().zip(&px).all(|(y, x)| (y - (2.0 * x + 1.0)).abs() < 1.0));
    assert_eq!(stats::moving_mean(&[1.0, 2.0, 3.0, 4.0], 2), vec![1.0, 1.5, 2.5, 3.5]);
    assert_eq!(
        stats::running(&[10.0, -3.0, 5.0, 0.0], &[false, false, false, true]),
        vec![(0.0, 10.0), (10.0, 7.0), (7.0, 12.0), (0.0, 12.0)]
    );
    let (order, share) = stats::pareto(&[1.0, 5.0, 4.0]);
    assert_eq!(order, vec![1, 2, 0]);
    assert!(near(share[1], 0.9) && near(share[2], 1.0));
    assert_eq!(stats::rank(&[10.0, 30.0, 20.0, 20.0]), vec![1.0, 4.0, 2.5, 2.5]);
}

/// A frame of a long random walk.
fn walk(n: usize) -> Frame {
    let mut y = 0.0;
    let mut seed = 12345u64;
    let mut ys = Vec::with_capacity(n);
    for _ in 0..n {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        y += ((seed >> 33) as f64 / (1u64 << 31) as f64) - 0.5;
        ys.push(y);
    }
    Frame::new(vec!["x".into(), "y".into()], vec![(0..n).map(|i| i as f64).collect(), ys], vec![0, 0], 0)
}

#[test]
fn plot_line_reduced_touches_every_column() {
    let mut f = walk(200_000);
    let sx = Scale::new(Kind::Linear, 0.0, 199_999.0, 0.0, 731.0);
    let (lo, hi) = m::extent((0..f.len).map(|i| f.at(1, i)));
    let sy = Scale::new(Kind::Linear, lo, hi, 400.0, 0.0);
    let n = f.len;
    let pts = reduce::line(&mut f, 0, 1, 0, n, &sx, &sy);
    assert!(pts.len() / 2 <= 4 * 732, "at most four points a column: {}", pts.len() / 2);
    // The true least and most of each column, from the data, against the points drawn there.
    let mut truth: std::collections::BTreeMap<i64, (f64, f64)> = Default::default();
    for i in 0..f.len {
        let col = sx.map(f.at(0, i)).floor() as i64;
        let e = truth.entry(col).or_insert((f64::INFINITY, f64::NEG_INFINITY));
        e.0 = e.0.min(f.at(1, i));
        e.1 = e.1.max(f.at(1, i));
    }
    let mut drawn: std::collections::BTreeMap<i64, (f64, f64)> = Default::default();
    for p in pts.chunks(2) {
        let col = p[0].floor() as i64;
        let v = sy.invert(p[1]);
        let e = drawn.entry(col).or_insert((f64::INFINITY, f64::NEG_INFINITY));
        e.0 = e.0.min(v);
        e.1 = e.1.max(v);
    }
    for (col, (tlo, thi)) in &truth {
        let (dlo, dhi) = drawn[col];
        assert!(
            (dlo - tlo).abs() < 1e-6 && (dhi - thi).abs() < 1e-6,
            "column {col}: drawn {dlo}..{dhi}, true {tlo}..{thi}"
        );
    }
    // Zoomed in, the same.
    let sx = Scale::new(Kind::Linear, 50_000.0, 52_345.0, 0.0, 500.0);
    let (a, b) = reduce::rows_in_view(&f, 0, &sx);
    assert!(a <= 50_000 && b >= 52_346);
    let pts = reduce::line(&mut f, 0, 1, a, b, &sx, &sy);
    for col in 0..500i64 {
        let rows: Vec<usize> = (a..b).filter(|i| sx.map(f.at(0, *i)).floor() as i64 == col).collect();
        if rows.is_empty() {
            continue;
        }
        let tmax = rows.iter().map(|i| f.at(1, *i)).fold(f64::NEG_INFINITY, f64::max);
        let tmin = rows.iter().map(|i| f.at(1, *i)).fold(f64::INFINITY, f64::min);
        let here: Vec<f64> = pts.chunks(2).filter(|p| p[0].floor() as i64 == col).map(|p| sy.invert(p[1])).collect();
        assert!(
            here.iter().any(|v| (v - tmax).abs() < 1e-6) && here.iter().any(|v| (v - tmin).abs() < 1e-6),
            "column {col}"
        );
    }
}

#[test]
fn plot_ring_window_and_pyramid() {
    // A window of 1000: 5000 rows added a few at a time keep the newest 1000, and the pyramid
    // (made before) answers as a scan would.
    let mut f = Frame::new(vec!["x".into(), "y".into()], vec![vec![], vec![]], vec![0, 0], 1000);
    let _ = f.minmax(1, 0, 0);
    let mut k = 0.0;
    for _ in 0..1000 {
        let xs: Vec<f64> = (0..5).map(|i| k + i as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| (x * 0.37).sin() * 100.0 + x * 0.01).collect();
        f.append(&[xs, ys]);
        k += 5.0;
    }
    assert_eq!(f.len, 1000);
    assert_eq!(f.at(0, 0), 4000.0);
    assert_eq!(f.at(0, 999), 4999.0);
    assert!(f.rising(0));
    for (a, b) in [(0, 1000), (3, 17), (100, 900), (990, 1000), (0, 1)] {
        let (lo, li, hi, hj, _) = f.minmax(1, a, b);
        let slo = (a..b).map(|i| f.at(1, i)).fold(f64::INFINITY, f64::min);
        let shi = (a..b).map(|i| f.at(1, i)).fold(f64::NEG_INFINITY, f64::max);
        assert_eq!((lo, hi), (slo, shi), "{a}..{b}");
        assert_eq!((f.at(1, li), f.at(1, hj)), (slo, shi), "rows of {a}..{b}");
    }
    // The oldest let go by the page.
    f.drop_front(200);
    assert_eq!(f.len, 800);
    assert_eq!(f.at(0, 0), 4200.0);
    // Over the wire, the same.
    let b = wire::encode(0, &[("t", 0, &[1.0, 2.0, 3.0]), ("v", 0, &[5.0, 6.0, 7.0])]);
    let mut g = wire::frame(&b).unwrap();
    assert_eq!((g.len, g.at(1, 2)), (3, 7.0));
    let mut tail = Vec::new();
    tail.extend_from_slice(&1u32.to_le_bytes());
    tail.extend_from_slice(&2u32.to_le_bytes());
    for col in [[4.0f64], [8.0]] {
        tail.extend_from_slice(&1u32.to_le_bytes());
        tail.extend_from_slice(&col[0].to_le_bytes());
    }
    wire::append(&mut g, &tail).unwrap();
    assert_eq!((g.len, g.at(0, 0), g.at(1, 2)), (3, 2.0, 8.0));
}

#[test]
fn plot_lttb_keeps_ends() {
    let f = walk(10_000);
    let keep = reduce::lttb(&f, 0, 1, 0, f.len, 300);
    assert_eq!(keep.len(), 300);
    assert_eq!((keep[0], keep[299]), (0, 9999));
    assert!(keep.windows(2).all(|w| w[1] > w[0]));
}

/// The operations of a draw list, as (code, paint, n) and its floats.
fn ops(o: &out::Out) -> Vec<(u32, i32, u32)> {
    o.ops.chunks(8).map(|w| (w[0], w[1] as i32, w[3])).collect()
}

fn frame_of(cols: &[(&str, u32, Vec<f64>)]) -> Frame {
    Frame::new(
        cols.iter().map(|c| c.0.to_string()).collect(),
        cols.iter().map(|c| c.2.clone()).collect(),
        cols.iter().map(|c| c.1).collect(),
        0,
    )
}

#[test]
fn plot_scene_bars_and_hit() {
    // The old bar chart's February: desktop 305, mobile 200, of 400.
    let mut f = frame_of(&[
        ("m", 6, (0..6).map(|i| i as f64).collect()),
        ("d", 0, vec![186.0, 305.0, 237.0, 73.0, 209.0, 214.0]),
        ("mo", 0, vec![80.0, 200.0, 120.0, 190.0, 130.0, 140.0]),
    ]);
    let spec = json::parse(r#"{"plot":[40,10,600,200],"x":{"col":"m","type":"band"},"y":{"zero":true},"marks":[{"kind":"bar","y":"d","series":0},{"kind":"bar","y":"mo","series":1}]}"#).unwrap();
    let mut d = scene::Drawn::default();
    let o = scene::build(&mut f, &spec, &mut d);
    let list = ops(&o);
    let ticks: Vec<&[u32]> = o.ops.chunks(8).filter(|w| w[0] == out::TICKS).collect();
    assert_eq!(ticks.len(), 2);
    let y = ticks[1];
    let vals: Vec<f32> = (0..y[3] as usize).map(|k| o.f[y[4] as usize + 3 * k + 1]).collect();
    assert_eq!(vals, vec![0.0, 100.0, 200.0, 300.0, 400.0]);
    let bars: Vec<&(u32, i32, u32)> = list.iter().filter(|op| op.0 == out::RECTS).collect();
    assert_eq!(bars.len(), 2);
    assert_eq!((bars[0].2, bars[1].2), (6, 6));
    // February's desktop bar: 305 of 400 tall, from the baseline.
    let r = o.ops.chunks(8).find(|w| w[0] == out::RECTS).unwrap();
    let at = r[4] as usize + 5;
    let (bx, by, bw, bh) = (o.f[at], o.f[at + 1], o.f[at + 2], o.f[at + 3]);
    assert!((bh - 200.0 * 305.0 / 400.0).abs() < 0.01 && (by + bh - 210.0).abs() < 0.01, "{by} {bh}");
    // The pointer over February finds both, side by side.
    let (found, _) = hit::find(&d, &f, bx as f64 + bw as f64 / 2.0, 150.0, true, 24.0);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].row, found[0].y, found[1].y), (1, 305.0, 200.0));
}

#[test]
fn plot_scene_million_line() {
    let mut f = walk(1_000_000);
    let spec = json::parse(
        r#"{"plot":[0,0,1200,400],"x":{"col":"x","type":"linear"},"marks":[{"kind":"line","y":"y","series":0}]}"#,
    )
    .unwrap();
    let mut d = scene::Drawn::default();
    let t = std::time::Instant::now();
    let o = scene::build(&mut f, &spec, &mut d);
    let first = t.elapsed();
    let path = o.ops.chunks(8).find(|w| w[0] == out::PATH).unwrap();
    assert!(path[3] <= 4 * 1201, "{} points", path[3]);
    // A view: fewer rows, the same bound.
    let spec = json::parse(r#"{"plot":[0,0,1200,400],"x":{"col":"x","type":"linear","view":[250000,260000]},"marks":[{"kind":"line","y":"y","series":0}]}"#).unwrap();
    let t = std::time::Instant::now();
    let o = scene::build(&mut f, &spec, &mut d);
    let again = t.elapsed();
    let path = o.ops.chunks(8).find(|w| w[0] == out::PATH).unwrap();
    assert!(path[3] <= 4 * 1201 + 8);
    // (Debug builds are slow: the bound is loose; bench/charts has the real numbers.)
    assert!(again < first + std::time::Duration::from_millis(500), "{again:?} vs {first:?}");
    let (found, _) = hit::find(&d, &f, 600.0, 200.0, true, 24.0);
    assert_eq!(found.len(), 1);
    assert!((found[0].x - 255_000.0).abs() < 10.0, "{}", found[0].x);
}

#[test]
fn plot_scene_scatter_density() {
    let n = 200_000;
    let mut seed = 7u64;
    let mut rnd = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let xs: Vec<f64> = (0..n).map(|_| rnd() * 100.0).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x * 0.5).collect::<Vec<_>>().iter().map(|v| v + 0.0).collect();
    let ys: Vec<f64> = ys.iter().map(|v| v + rnd() * 10.0).collect();
    let mut f = frame_of(&[("x", 0, xs), ("y", 0, ys)]);
    let spec = json::parse(
        r#"{"plot":[0,0,800,400],"x":{"col":"x","type":"linear"},"marks":[{"kind":"point","y":"y","series":0}]}"#,
    )
    .unwrap();
    let mut d = scene::Drawn::default();
    let o = scene::build(&mut f, &spec, &mut d);
    let r = o.ops.chunks(8).find(|w| w[0] == out::RASTER).expect("a density, at this many");
    let cells = r[5] as usize * r[6] as usize;
    let total: f32 = o.f[r[4] as usize + 4..r[4] as usize + 4 + cells].iter().sum();
    assert!(total > n as f32 * 0.95, "every point in view is counted: {total}");
    // Zoomed in to a corner: points, one by one, and the nearest found.
    let spec = json::parse(r#"{"plot":[0,0,800,400],"x":{"col":"x","type":"linear","view":[10,11]},"y":{"view":[5,10]},"marks":[{"kind":"point","y":"y","series":0}]}"#).unwrap();
    let o = scene::build(&mut f, &spec, &mut d);
    let mk = o.ops.chunks(8).find(|w| w[0] == out::MARKS).expect("points");
    assert!(mk[3] > 50 && mk[3] < 5000, "{}", mk[3]);
    let px = o.f[mk[4] as usize] as f64;
    let py = o.f[mk[4] as usize + 1] as f64;
    let (found, _) = hit::find(&d, &f, px + 0.5, py, false, 12.0);
    assert_eq!(found.len(), 1);
}

#[test]
fn plot_scene_heat_lod() {
    // 1000 × 1000 cells: drawn from a coarser grid at 500 pixels, the whole grid when zoomed.
    let n = 1000;
    let mut xs = Vec::with_capacity(n * n);
    let mut ys = Vec::with_capacity(n * n);
    let mut vs = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            xs.push(x as f64);
            ys.push(y as f64);
            vs.push((x + y) as f64);
        }
    }
    let mut f = frame_of(&[("x", n as u32, xs), ("y", n as u32, ys), ("v", 0, vs)]);
    let spec = json::parse(r#"{"plot":[0,0,500,500],"x":{"col":"x","type":"band","inner":0},"marks":[{"kind":"heat","x":"x","y":"y","value":"v"}]}"#).unwrap();
    let mut d = scene::Drawn::default();
    let o = scene::build(&mut f, &spec, &mut d);
    let r = o.ops.chunks(8).find(|w| w[0] == out::RASTER).unwrap();
    assert!(r[5] <= 750 && r[6] <= 750 && r[5] >= 250, "{} × {}", r[5], r[6]);
    let spec = json::parse(r#"{"plot":[0,0,500,500],"x":{"col":"x","type":"band","inner":0,"view":[100,150]},"y":{"view":[200,240]},"marks":[{"kind":"heat","x":"x","y":"y","value":"v"}]}"#).unwrap();
    let o = scene::build(&mut f, &spec, &mut d);
    let rects = o.ops.chunks(8).find(|w| w[0] == out::RECTS || w[0] == out::RASTER).unwrap();
    assert!(rects[3] <= 51 * 41 * 5, "{}", rects[3]);
    let (found, _) = hit::find(&d, &f, 5.0, 5.0, false, 12.0);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].x, found[0].y, found[0].v[0]), (100.0, 200.0, 300.0));
}

#[test]
fn plot_bars_fifty_thousand() {
    let n = 50_000;
    let mut f = frame_of(&[
        ("c", n as u32, (0..n).map(|i| i as f64).collect()),
        ("v", 0, (0..n).map(|i| ((i * 7919) % 1000) as f64).collect()),
    ]);
    // All of them on 800 pixels: a bar a pixel, the most of the bars in it.
    let spec = json::parse(
        r#"{"plot":[0,0,800,300],"x":{"col":"c","type":"band"},"marks":[{"kind":"bar","y":"v","series":0}]}"#,
    )
    .unwrap();
    let mut d = scene::Drawn::default();
    let o = scene::build(&mut f, &spec, &mut d);
    let r = o.ops.chunks(8).find(|w| w[0] == out::RECTS).unwrap();
    assert!(r[3] <= 802, "{}", r[3]);
    // A hundred in view: those hundred.
    let spec = json::parse(r#"{"plot":[0,0,800,300],"x":{"col":"c","type":"band","view":[20000,20100]},"marks":[{"kind":"bar","y":"v","series":0}]}"#).unwrap();
    let o = scene::build(&mut f, &spec, &mut d);
    let r = o.ops.chunks(8).find(|w| w[0] == out::RECTS).unwrap();
    assert!(r[3] >= 100 && r[3] <= 102, "{}", r[3]);
}

#[test]
fn plot_layouts() {
    let a = layout::pie(&[1.0, 2.0, 0.0, -1.0, 1.0], 0.0, 2.0 * std::f64::consts::PI, false);
    assert!(near(a[4].1, 2.0 * std::f64::consts::PI));
    assert!(near(a[1].1 - a[1].0, std::f64::consts::PI));
    assert_eq!(a[2].0, a[2].1);
    let (x, y) = layout::polar(0.0, 0.0, 1.0, 0.0);
    assert!(near(x, 0.0) && near(y, -1.0), "twelve o'clock is up");
    assert!(near(layout::angle(0.0, 0.0, 1.0, 0.0), std::f64::consts::FRAC_PI_2), "three o'clock");
    let (lanes, n) = layout::lanes(&[0.0, 1.0, 2.0, 5.0], &[3.0, 4.0, 6.0, 7.0]);
    assert_eq!(n, 3);
    assert_eq!(lanes, vec![0, 1, 2, 0]);
    let fun = layout::funnel(&[100.0, 50.0, 25.0]);
    assert_eq!(fun, vec![(1.0, 0.5), (0.5, 0.25), (0.25, 0.25)]);
    // A calendar: 1 January 2026 (a Thursday) in its week's row with weeks from Monday.
    let (cells, first) = layout::calendar(&[utc(2026, 1, 1, 12), utc(2026, 1, 5, 12)], &Zone::utc(), 1);
    assert_eq!(first, 2026);
    assert_eq!(cells[0], (0, 0, 3));
    assert_eq!(cells[1], (0, 1, 0));
}

#[test]
fn plot_treemap_sunburst_sankey() {
    // root → a (6: a1 4, a2 2), b 3, c 1.
    let parent = vec![None, Some(0), Some(0), Some(0), Some(1), Some(1)];
    let own = vec![0.0, 0.0, 3.0, 1.0, 4.0, 2.0];
    let t = hier::Tree::new(parent, &own);
    assert_eq!(t.value[0], 10.0);
    assert_eq!(t.value[1], 6.0);
    let r = hier::treemap(&t, [0.0, 0.0, 100.0, 100.0], 0.0, 0.0);
    let area = |k: usize| r[k][2] * r[k][3];
    assert!(near(area(1), 6000.0) && near(area(2), 3000.0) && near(area(3), 1000.0));
    assert!(near(area(4) + area(5), area(1)));
    // Siblings inside their parent, and apart.
    for k in [4, 5] {
        assert!(r[k][0] >= r[1][0] - 1e-9 && r[k][0] + r[k][2] <= r[1][0] + r[1][2] + 1e-9);
    }
    let overlap = |a: [f64; 4], b: [f64; 4]| {
        a[0] < b[0] + b[2] - 1e-9 && b[0] < a[0] + a[2] - 1e-9 && a[1] < b[1] + b[3] - 1e-9 && b[1] < a[1] + a[3] - 1e-9
    };
    assert!(!overlap(r[1], r[2]) && !overlap(r[2], r[3]) && !overlap(r[4], r[5]));
    // Squarified: no rectangle of these is thinner than one in four.
    for k in 1..6 {
        let ratio = r[k][2].max(r[k][3]) / r[k][2].min(r[k][3]);
        assert!(ratio < 4.0, "{k}: {ratio}");
    }
    let p = hier::partition(&t, 0.0, 1.0);
    assert!(near(p[1].1 - p[1].0, 0.6) && near(p[4].1 - p[4].0, 0.4));
    // A Sankey: two sources into one, into two.
    let s =
        hier::sankey(5, &[0, 1, 2, 2], &[2, 2, 3, 4], &[3.0, 2.0, 4.0, 1.0], [0.0, 0.0, 300.0, 200.0], 10.0, 8.0, 6);
    assert_eq!(s.column, vec![0, 0, 1, 2, 2]);
    let k = s.nodes[2][3] / 5.0;
    assert!(near(s.nodes[0][3], 3.0 * k) && near(s.nodes[3][3], 4.0 * k));
    for n in &s.nodes {
        assert!(n[1] >= -1e-9 && n[1] + n[3] <= 200.0 + 1e-9);
    }
    assert!(
        s.nodes[0][1] + s.nodes[0][3] <= s.nodes[1][1] + 1e-9 || s.nodes[1][1] + s.nodes[1][3] <= s.nodes[0][1] + 1e-9
    );
    // The links into node 2 stack up its height.
    let (y0, _, w0) = s.links[0];
    let (_, y1, w1) = s.links[1];
    let _ = y0;
    assert!(near(w0 + w1, s.nodes[2][3]));
    assert!(y1 >= s.nodes[2][1] - 1e-9);
}

#[test]
fn plot_scene_round_charts() {
    let mut f = frame_of(&[("name", 3, vec![0.0, 1.0, 2.0]), ("v", 0, vec![50.0, 30.0, 20.0])]);
    let spec = json::parse(r#"{"kind":"pie","plot":[0,0,200,200],"marks":[{"value":"v","inner":0.6}]}"#).unwrap();
    let mut d = scene::Drawn::default();
    let o = scene::build(&mut f, &spec, &mut d);
    let a = o.ops.chunks(8).find(|w| w[0] == out::ARCS).unwrap();
    assert_eq!(a[3], 3);
    // The pointer at four o'clock, in the ring, is on the first slice (half the pie).
    let (found, _) = hit::find(&d, &f, 100.0 + 80.0 * 0.866, 100.0 + 80.0 * 0.5, false, 0.0);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].row, 0);
    let (none, _) = hit::find(&d, &f, 100.0, 100.0, false, 0.0);
    assert!(none.is_empty(), "the hole is nothing");
    for kind in ["radial", "gauge", "funnel", "polar"] {
        let spec = json::parse(&format!(
            r#"{{"kind":"{kind}","plot":[0,0,200,200],"marks":[{{"value":"v","name":"name"}}]}}"#
        ))
        .unwrap();
        let o = scene::build(&mut f, &spec, &mut d);
        assert!(!o.ops.is_empty(), "{kind}");
    }
}

#[test]
fn plot_moving_mean_mark() {
    // A line of the trailing mean of three rows: drawn from a column worked out once, which goes
    // when rows are added (and is made again).
    let mut f = frame_of(&[("x", 0, vec![0.0, 1.0, 2.0, 3.0]), ("y", 0, vec![3.0, 6.0, 9.0, 12.0])]);
    let spec = json::parse(r#"{"plot":[0,0,300,300],"x":{"col":"x","type":"linear"},"y":{"domain":[0,12],"nice":false},"marks":[{"kind":"line","y":"y","mean":3,"series":0}]}"#).unwrap();
    let mut d = scene::Drawn::default();
    let o = scene::build(&mut f, &spec, &mut d);
    let p = o.ops.chunks(8).find(|w| w[0] == out::PATH).unwrap();
    let ys: Vec<f32> = (0..p[3] as usize).map(|i| o.f[p[4] as usize + 2 * i + 1]).collect();
    // Means 3, 4.5, 6, 9 of 12 on 300 px, from the bottom.
    assert_eq!(ys, vec![225.0, 187.5, 150.0, 75.0]);
    assert_eq!(f.cols.len(), 3);
    f.append(&[vec![4.0], vec![15.0]]);
    assert_eq!(f.cols.len(), 2);
    let o = scene::build(&mut f, &spec, &mut d);
    let p = o.ops.chunks(8).find(|w| w[0] == out::PATH).unwrap();
    assert_eq!(p[3], 5);
}
