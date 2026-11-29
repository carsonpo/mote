//! The icons that come with Mote: Lucide's (ISC licence, `icons/LICENSE`),
//! each drawn on a 24 × 24 grid with a stroke. The table is made by the
//! build script from `icons/lucide.txt`. Only the icons a page names are
//! written into it.

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// What goes inside the `<svg>` of the icon called `name`.
pub fn find(name: &str) -> Option<&'static str> {
    ICONS.binary_search_by(|i| i.0.cmp(name)).ok().map(|i| ICONS[i].1)
}

/// Up to five names like `name`: those a slip of the hand away, those that
/// hold it or that it holds, then those that share a word with it.
pub fn near(name: &str) -> Vec<&'static str> {
    // How many letters must change to turn `a` into `b`.
    fn apart(a: &str, b: &str) -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut last = row[0];
            row[0] = i;
            for j in 1..=b.len() {
                let next = (last + (a[i - 1] != b[j - 1]) as usize).min(row[j] + 1).min(row[j - 1] + 1);
                last = row[j];
                row[j] = next;
            }
        }
        row[b.len()]
    }
    let mut close: Vec<(usize, &'static str)> =
        ICONS.iter().map(|i| (apart(i.0, name), i.0)).filter(|c| c.0 <= 2).collect();
    close.sort();
    let mut out: Vec<&'static str> = close.iter().map(|c| c.1).take(5).collect();
    let words: Vec<&str> = name.split('-').filter(|w| w.len() > 2).collect();
    let holds = ICONS.iter().filter(|i| i.0.contains(name) || name.contains(i.0));
    let shares = ICONS.iter().filter(|i| i.0.split('-').any(|w| words.contains(&w)));
    for i in holds.chain(shares) {
        if !out.contains(&i.0) && out.len() < 5 {
            out.push(i.0);
        }
    }
    out
}
