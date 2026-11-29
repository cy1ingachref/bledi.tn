//! Great-circle geometry, ported from Python `domain/geo.py`.
//! f64 haversine with EARTH_RADIUS_M = 6371000.0 and the same formula.

pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let p1 = lat1.to_radians();
    let p2 = lat2.to_radians();
    let dp = p2 - p1;
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.min(1.0).sqrt().asin()
}

pub fn polyline_length(pts: &[[f64; 2]]) -> f64 {
    let mut total = 0.0;
    for w in pts.windows(2) {
        total += haversine_m(w[0][0], w[0][1], w[1][0], w[1][1]);
    }
    total
}

/// Douglas-Peucker on [lat, lon] pairs, tolerance in degrees.
pub fn simplify(pts: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if pts.len() < 3 || tol <= 0.0 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let (a0, a1) = (pts[i][0], pts[i][1]);
        let (s0, s1) = (pts[j][0] - a0, pts[j][1] - a1);
        let seg_len = s0.hypot(s1);
        let mut best_k = usize::MAX;
        let mut best_d = -1.0;
        for (k, pt) in pts.iter().enumerate().take(j).skip(i + 1) {
            let (p0, p1) = (pt[0] - a0, pt[1] - a1);
            let d = if seg_len == 0.0 {
                p0.hypot(p1)
            } else {
                (s1 * p0 - s0 * p1).abs() / seg_len
            };
            if d > best_d {
                best_k = k;
                best_d = d;
            }
        }
        if best_d > tol {
            keep[best_k] = true;
            stack.push((i, best_k));
            stack.push((best_k, j));
        }
    }
    pts.iter()
        .zip(keep)
        .filter_map(|(p, k)| if k { Some(*p) } else { None })
        .collect()
}
