//! 2D polygon helpers used for sketch-extrude and parametric gears.
//!
//! Polygons live in the XZ work-plane: the `[x, z]` pair maps to world X/Z,
//! and extrusion happens along Y.

/// Compute the signed area of a 2D polygon (positive for CCW in x-right/z-up
/// coordinates).
pub fn signed_area(points: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    let n = points.len();
    for i in 0..n {
        let [x1, z1] = points[i];
        let [x2, z2] = points[(i + 1) % n];
        a += x1 * z2 - x2 * z1;
    }
    a * 0.5
}

/// Return a CCW copy of the polygon.
pub fn ensure_ccw(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut v = points.to_vec();
    if signed_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

/// Remove consecutive duplicate points.
pub fn dedup(points: &[[f64; 2]], eps: f64) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().map_or(true, |q: &[f64; 2]| {
            (q[0] - p[0]).abs() > eps || (q[1] - p[1]).abs() > eps
        }) {
            out.push(*p);
        }
    }
    if out.len() > 1
        && let (Some(first), Some(last)) = (out.first(), out.last())
        && (first[0] - last[0]).abs() <= eps
        && (first[1] - last[1]).abs() <= eps
    {
        out.pop();
    }
    out
}

fn cross2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn point_in_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let c1 = cross2(a, b, p);
    let c2 = cross2(b, c, p);
    let c3 = cross2(c, a, p);
    let has_neg = c1 < -1e-10 || c2 < -1e-10 || c3 < -1e-10;
    let has_pos = c1 > 1e-10 || c2 > 1e-10 || c3 > 1e-10;
    !(has_neg && has_pos)
}

/// Ear-clipping triangulation of a simple (possibly concave) polygon.
///
/// Returns triangle index triples into `points`. Returns an empty vector when
/// the polygon is degenerate; callers should fall back to a convex hull.
pub fn triangulate(points: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let pts = ensure_ccw(&dedup(points, 1e-9));
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }

    // Vertex index list forming the current polygon ring.
    let mut verts: Vec<usize> = (0..n).collect();
    let mut triangles = Vec::new();
    let mut guard = 0usize;
    let max_guard = n * n + 16;

    while verts.len() > 3 && guard < max_guard {
        guard += 1;
        let m = verts.len();
        let mut ear_found = false;

        for i in 0..m {
            let i0 = verts[(i + m - 1) % m];
            let i1 = verts[i];
            let i2 = verts[(i + 1) % m];
            let a = pts[i0];
            let b = pts[i1];
            let c = pts[i2];

            // Convex vertex? (CCW => cross > 0)
            if cross2(a, b, c) <= 1e-10 {
                continue;
            }

            // No other polygon vertex may lie inside this ear.
            let mut contains_other = false;
            for &j in &verts {
                if j == i0 || j == i1 || j == i2 {
                    continue;
                }
                if point_in_triangle(pts[j], a, b, c) {
                    contains_other = true;
                    break;
                }
            }
            if contains_other {
                continue;
            }

            triangles.push([i0, i1, i2]);
            verts.remove(i);
            ear_found = true;
            break;
        }

        if !ear_found {
            // Numerical / self-intersecting fallback: emit a fan from vertex 0.
            for i in 1..verts.len() - 1 {
                triangles.push([verts[0], verts[i], verts[i + 1]]);
            }
            verts.clear();
            break;
        }
    }

    if verts.len() == 3 {
        triangles.push([verts[0], verts[1], verts[2]]);
    }

    triangles
}

/// Generate the 2D outline of a spur gear centred at the origin.
///
/// The outline alternates `teeth` tips and roots; it is CCW and suitable for
/// extrusion, triangulation and rendering.
pub fn gear_outline(teeth: u32, root_radius: f64, tip_radius: f64) -> Vec<[f64; 2]> {
    let teeth = teeth.clamp(3, 128);
    let root = root_radius.max(0.01);
    let tip = tip_radius.max(root + 0.02);
    // Four samples per tooth: root-up, tip-up, tip-down, root-down.
    let mut out = Vec::with_capacity(teeth as usize * 4);
    let step = std::f64::consts::TAU / teeth as f64;
    // Fraction of the pitch occupied by the tooth tip.
    let tip_frac = 0.32;
    let root_frac = 0.18;
    for t in 0..teeth {
        let base = t as f64 * step;
        // Symmetric profile: root -> tip -> tip -> root.
        let a_root_l = base - step * 0.5;
        let a_tip_l = base - step * tip_frac;
        let a_tip_r = base + step * tip_frac;
        let a_root_r = base + step * 0.5;
        let _ = root_frac;
        out.push([(a_root_l).cos() * root, (a_root_l).sin() * root]);
        out.push([a_tip_l.cos() * tip, a_tip_l.sin() * tip]);
        out.push([a_tip_r.cos() * tip, a_tip_r.sin() * tip]);
        out.push([a_root_r.cos() * root, a_root_r.sin() * root]);
    }
    out
}

/// Compute the centroid of a polygon (area weighted), falling back to the
/// arithmetic mean for degenerate polygons.
pub fn centroid(points: &[[f64; 2]]) -> [f64; 2] {
    if points.is_empty() {
        return [0.0, 0.0];
    }
    let mut area2 = 0.0;
    let mut cx = 0.0;
    let mut cz = 0.0;
    for i in 0..points.len() {
        let [x0, z0] = points[i];
        let [x1, z1] = points[(i + 1) % points.len()];
        let cross = x0 * z1 - x1 * z0;
        area2 += cross;
        cx += (x0 + x1) * cross;
        cz += (z0 + z1) * cross;
    }
    if area2.abs() > 1e-12 {
        [cx / (3.0 * area2), cz / (3.0 * area2)]
    } else {
        let n = points.len() as f64;
        let sx: f64 = points.iter().map(|p| p[0]).sum();
        let sz: f64 = points.iter().map(|p| p[1]).sum();
        [sx / n, sz / n]
    }
}

/// Which coordinate axis a vertical slicing plane is perpendicular to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceAxis2 {
    /// Cut at constant X (plane normal = X).
    X,
    /// Cut at constant Z (plane normal = Z).
    Z,
}

/// Clip a polygon against one axis-aligned half-plane (Sutherland–Hodgman).
///
/// Keeps points with `coord(axis) >= bound` when `keep_greater` is true,
/// otherwise points with `coord(axis) <= bound`.
pub fn clip_axis(
    polygon: &[[f64; 2]],
    axis: SliceAxis2,
    bound: f64,
    keep_greater: bool,
) -> Vec<[f64; 2]> {
    let ai = match axis {
        SliceAxis2::X => 0,
        SliceAxis2::Z => 1,
    };
    let inside = |p: [f64; 2]| {
        if keep_greater {
            p[ai] >= bound - 1e-10
        } else {
            p[ai] <= bound + 1e-10
        }
    };

    if polygon.is_empty() {
        return Vec::new();
    }

    // Single-pass Sutherland–Hodgman against the infinite clipping line.
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(polygon.len() + 4);
    for i in 0..polygon.len() {
        let s = polygon[i];
        let e = polygon[(i + 1) % polygon.len()];
        let s_in = inside(s);
        let e_in = inside(e);
        let intersect = || {
            let denom = e[ai] - s[ai];
            if denom.abs() < 1e-12 {
                s
            } else {
                let t = (bound - s[ai]) / denom;
                [s[0] + (e[0] - s[0]) * t, s[1] + (e[1] - s[1]) * t]
            }
        };
        if e_in {
            if !s_in {
                out.push(intersect());
            }
            out.push(e);
        } else if s_in {
            out.push(intersect());
        }
    }
    dedup(&out, 1e-9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangulates_square() {
        let sq = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let tris = triangulate(&sq);
        assert_eq!(tris.len(), 2);
    }

    #[test]
    fn triangulates_concave_l_shape() {
        // L-shaped simple polygon (CCW).
        let l = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        let tris = triangulate(&l);
        assert!(tris.len() >= 4, "expected >=4 triangles, got {}", tris.len());
        // Every index must be in range.
        for t in &tris {
            for &i in t {
                assert!(i < l.len());
            }
        }
    }

    #[test]
    fn gear_outline_is_closed_and_ccw() {
        let g = gear_outline(12, 0.4, 0.55);
        assert_eq!(g.len(), 48);
        assert!(signed_area(&g) > 0.0);
    }

    #[test]
    fn clip_square_in_half() {
        let sq = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let right = clip_axis(&sq, SliceAxis2::X, 0.0, true);
        let left = clip_axis(&sq, SliceAxis2::X, 0.0, false);
        assert!(right.len() >= 3);
        assert!(left.len() >= 3);
        // Every retained point satisfies its half-plane.
        assert!(right.iter().all(|p| p[0] >= -1e-9));
        assert!(left.iter().all(|p| p[0] <= 1e-9));
        // Each half has roughly half the area.
        assert!((signed_area(&right) - 2.0).abs() < 1e-6);
        assert!((signed_area(&left) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn centroid_of_square() {
        let sq = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let c = centroid(&sq);
        assert!((c[0]).abs() < 1e-9);
        assert!((c[1]).abs() < 1e-9);
    }
}
