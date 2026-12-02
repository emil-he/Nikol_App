//! Half-open `[start, end)` interval algebra over UTC milliseconds.
//! All functions return normalized output: sorted, non-empty, non-overlapping,
//! with touching intervals merged.

pub type Iv = (i64, i64);

/// Sort, drop empty intervals and merge overlapping/touching ones.
pub fn normalize(mut v: Vec<Iv>) -> Vec<Iv> {
    v.retain(|(s, e)| e > s);
    v.sort_unstable();
    let mut out: Vec<Iv> = Vec::with_capacity(v.len());
    for (s, e) in v {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

pub fn union(a: &[Iv], b: &[Iv]) -> Vec<Iv> {
    let mut v = a.to_vec();
    v.extend_from_slice(b);
    normalize(v)
}

/// `a − b`; both inputs must be normalized.
pub fn subtract(a: &[Iv], b: &[Iv]) -> Vec<Iv> {
    let mut out = Vec::new();
    let mut j = 0;
    for &(s, e) in a {
        let mut cur = s;
        while j < b.len() && b[j].1 <= cur {
            j += 1;
        }
        let mut k = j;
        while k < b.len() && b[k].0 < e {
            if b[k].0 > cur {
                out.push((cur, b[k].0));
            }
            cur = cur.max(b[k].1);
            if cur >= e {
                break;
            }
            k += 1;
        }
        if cur < e {
            out.push((cur, e));
        }
    }
    out
}

/// `a ∩ b`; both inputs must be normalized.
pub fn intersect(a: &[Iv], b: &[Iv]) -> Vec<Iv> {
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < a.len() && j < b.len() {
        let s = a[i].0.max(b[j].0);
        let e = a[i].1.min(b[j].1);
        if s < e {
            out.push((s, e));
        }
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

pub fn clip(v: &[Iv], lo: i64, hi: i64) -> Vec<Iv> {
    intersect(v, &[(lo, hi)])
}

pub fn total(v: &[Iv]) -> i64 {
    v.iter().map(|(s, e)| e - s).sum()
}

pub fn overlaps(a: Iv, b: Iv) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// True when `iv` lies entirely inside one interval of the normalized set.
pub fn contained(iv: Iv, set: &[Iv]) -> bool {
    set.iter().any(|&(s, e)| s <= iv.0 && iv.1 <= e)
}

pub fn any_overlap(iv: Iv, set: &[Iv]) -> bool {
    set.iter().any(|&x| overlaps(iv, x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_merges_touching_and_overlapping() {
        assert_eq!(normalize(vec![(5, 7), (1, 3), (3, 4), (6, 9), (10, 10)]), vec![(1, 4), (5, 9)]);
    }

    #[test]
    fn subtract_handles_holes_edges_and_multiple_cuts() {
        let a = vec![(0, 10), (20, 30)];
        let b = vec![(2, 3), (5, 6), (9, 22), (29, 40)];
        assert_eq!(subtract(&a, &b), vec![(0, 2), (3, 5), (6, 9), (22, 29)]);
        assert_eq!(subtract(&a, &[]), a);
        assert!(subtract(&a, &[(-5, 50)]).is_empty());
    }

    #[test]
    fn intersect_and_total() {
        let a = vec![(0, 10), (20, 30)];
        let b = vec![(5, 25)];
        assert_eq!(intersect(&a, &b), vec![(5, 10), (20, 25)]);
        assert_eq!(total(&intersect(&a, &b)), 10);
        assert!(contained((21, 24), &a));
        assert!(!contained((9, 21), &a));
    }
}
