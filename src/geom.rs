//! Procedural mesh builders: bevelled extrusions of bezier outlines, tori, capsules, cylinders.
use three_d::{Srgba, Matrix, CpuMesh, Indices, InnerSpace, Mat4, Positions, SquareMatrix, Transform, Vec2, Vec3, Vec4};

#[derive(Clone, Default)]
pub struct MeshData {
    pub pos: Vec<Vec3>,
    pub nrm: Vec<Vec3>,
    pub idx: Vec<u32>,
    pub col: Vec<Srgba>,
}

impl MeshData {
    pub fn append(&mut self, other: &MeshData) {
        let base = self.pos.len() as u32;
        self.pos.extend_from_slice(&other.pos);
        self.nrm.extend_from_slice(&other.nrm);
        self.idx.extend(other.idx.iter().map(|i| i + base));
        self.col.clear();
    }
    pub fn transformed(mut self, m: Mat4) -> Self {
        let nm = m.invert().unwrap_or(Mat4::identity()).transpose();
        for p in self.pos.iter_mut() { *p = m.transform_point(three_d::Point3::new(p.x, p.y, p.z)).to_vec_(); }
        for n in self.nrm.iter_mut() {
            let v = nm * Vec4::new(n.x, n.y, n.z, 0.0);
            *n = Vec3::new(v.x, v.y, v.z).normalize();
        }
        self
    }
    pub fn recompute_normals(&mut self) {
        let mut acc = vec![Vec3::new(0.0, 0.0, 0.0); self.pos.len()];
        for t in self.idx.chunks(3) {
            let (a, b, c) = (self.pos[t[0] as usize], self.pos[t[1] as usize], self.pos[t[2] as usize]);
            let n = (b - a).cross(c - a);
            for &i in t { acc[i as usize] += n; }
        }
        self.nrm = acc.into_iter().map(|n| if n.magnitude2() > 0.0 { n.normalize() } else { Vec3::new(0.0, 0.0, 1.0) }).collect();
    }
    pub fn to_cpu(&self) -> CpuMesh {
        CpuMesh {
            positions: Positions::F32(self.pos.clone()),
            normals: Some(self.nrm.clone()),
            indices: Indices::U32(self.idx.clone()),
            colors: if self.col.len() == self.pos.len() && !self.col.is_empty() { Some(self.col.clone()) } else { None },
            ..Default::default()
        }
    }
}

trait ToVec { fn to_vec_(self) -> Vec3; }
impl ToVec for three_d::Point3<f32> { fn to_vec_(self) -> Vec3 { Vec3::new(self.x, self.y, self.z) } }

// ---------------- 2D outlines ----------------
#[derive(Clone, Copy)]
pub enum Seg { Line(Vec2), Quad(Vec2, Vec2), Cubic(Vec2, Vec2, Vec2) }

pub fn v2(x: f32, y: f32) -> Vec2 { Vec2::new(x, y) }

/// Flatten a path (start point + segments) into a polyline, `steps` points per curve.
pub fn flatten(start: Vec2, segs: &[Seg], steps: usize) -> Vec<Vec2> {
    let mut out = vec![start];
    let mut p0 = start;
    for s in segs {
        match *s {
            Seg::Line(p) => { out.push(p); p0 = p; }
            Seg::Quad(c, p) => {
                for i in 1..=steps {
                    let t = i as f32 / steps as f32; let u = 1.0 - t;
                    out.push(p0 * (u * u) + c * (2.0 * u * t) + p * (t * t));
                }
                p0 = p;
            }
            Seg::Cubic(c1, c2, p) => {
                for i in 1..=steps {
                    let t = i as f32 / steps as f32; let u = 1.0 - t;
                    out.push(p0 * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + p * (t * t * t));
                }
                p0 = p;
            }
        }
    }
    // drop closing duplicate / near-duplicates
    let mut clean: Vec<Vec2> = Vec::with_capacity(out.len());
    for p in out { if clean.last().map(|q: &Vec2| (*q - p).magnitude() > 1e-4).unwrap_or(true) { clean.push(p); } }
    if clean.len() > 2 && (clean[0] - *clean.last().unwrap()).magnitude() < 1e-4 { clean.pop(); }
    clean
}

/// Mirror a right-half path (top centre clockwise to bottom centre) to a closed outline.
pub fn mirrored_outline(start: Vec2, right: &[Seg], steps: usize) -> Vec<Vec2> {
    let half = flatten(start, right, steps);
    let mut full = half.clone();
    for p in half.iter().rev().skip(1) {
        if p.x.abs() < 1e-5 { continue; }
        full.push(v2(-p.x, p.y));
    }
    full
}

pub fn rounded_rect(w: f32, h: f32, r: f32, steps: usize) -> Vec<Vec2> {
    let (x0, y0, x1, y1) = (-w / 2.0, -h / 2.0, w / 2.0, h / 2.0);
    let segs = [
        Seg::Line(v2(x1 - r, y0)), Seg::Quad(v2(x1, y0), v2(x1, y0 + r)),
        Seg::Line(v2(x1, y1 - r)), Seg::Quad(v2(x1, y1), v2(x1 - r, y1)),
        Seg::Line(v2(x0 + r, y1)), Seg::Quad(v2(x0, y1), v2(x0, y1 - r)),
        Seg::Line(v2(x0, y0 + r)), Seg::Quad(v2(x0, y0), v2(x0 + r, y0)),
    ];
    flatten(v2(x0 + r, y0), &segs, steps)
}

pub fn circle(r: f32, n: usize) -> Vec<Vec2> {
    (0..n).map(|i| { let a = i as f32 / n as f32 * std::f32::consts::TAU; v2(r * a.cos(), r * a.sin()) }).collect()
}

fn signed_area(p: &[Vec2]) -> f32 {
    let mut a = 0.0;
    for i in 0..p.len() { let (u, v) = (p[i], p[(i + 1) % p.len()]); a += u.x * v.y - v.x * u.y; }
    a * 0.5
}

/// Resample a polyline so points are spaced roughly evenly (better bevel quality).
pub fn resample(p: &[Vec2], spacing: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    let n = p.len();
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let len = (b - a).magnitude();
        let k = (len / spacing).ceil().max(1.0) as usize;
        for j in 0..k { out.push(a + (b - a) * (j as f32 / k as f32)); }
    }
    out
}

fn smooth_normals_2d(p: &[Vec2]) -> Vec<Vec2> {
    let n = p.len();
    (0..n).map(|i| {
        let prev = p[(i + n - 1) % n];
        let next = p[(i + 1) % n];
        let e1 = (p[i] - prev).normalize();
        let e2 = (next - p[i]).normalize();
        let n1 = v2(e1.y, -e1.x);
        let n2 = v2(e2.y, -e2.x);
        let m = (n1 + n2).normalize();
        let c = m.dot(n1).max(0.35);
        m / c // miter
    }).collect()
}

/// Bevelled extrusion along Z, centred on z = 0. Total thickness = depth + 2 * bevel_t.
pub fn extrude(outline: &[Vec2], depth: f32, bevel_t: f32, bevel_s: f32, segs: usize) -> MeshData {
    extrude_pillow(outline, depth, bevel_t, bevel_s, segs, 0.0, 0.0, 1.0)
}

fn point_in_poly(p: Vec2, poly: &[Vec2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x { inside = !inside; }
        j = i;
    }
    inside
}

fn dist_to_poly(p: Vec2, poly: &[Vec2]) -> f32 {
    let mut best = f32::MAX;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.magnitude2().max(1e-9)).clamp(0.0, 1.0);
        best = best.min((a + ab * t - p).magnitude());
    }
    best
}

/// Constrained Delaunay cap with interior points so the surface can be curved.
fn cap_mesh(poly: &[Vec2], spacing: f32) -> (Vec<Vec2>, Vec<[usize; 3]>) {
    use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
    let mut cdt = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    let mut handles = Vec::with_capacity(poly.len());
    for p in poly {
        if let Ok(h) = cdt.insert(Point2::new(p.x as f64, p.y as f64)) { handles.push(h); }
    }
    for i in 0..handles.len() {
        let (a, b) = (handles[i], handles[(i + 1) % handles.len()]);
        if a != b && cdt.can_add_constraint(a, b) { cdt.add_constraint(a, b); }
    }
    let (mut minx, mut miny, mut maxx, mut maxy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in poly { minx = minx.min(p.x); miny = miny.min(p.y); maxx = maxx.max(p.x); maxy = maxy.max(p.y); }
    let mut y = miny + spacing * 0.5;
    let mut row = 0;
    while y < maxy {
        let mut x = minx + spacing * (0.5 + 0.5 * (row % 2) as f32);
        while x < maxx {
            let q = v2(x, y);
            if point_in_poly(q, poly) && dist_to_poly(q, poly) > spacing * 0.6 {
                let _ = cdt.insert(Point2::new(x as f64, y as f64));
            }
            x += spacing;
        }
        y += spacing * 0.866;
        row += 1;
    }
    let verts: Vec<Vec2> = cdt.vertices().map(|v| { let p = v.position(); v2(p.x as f32, p.y as f32) }).collect();
    let mut tris = Vec::new();
    for f in cdt.inner_faces() {
        let [a, b, c] = f.vertices();
        let (ia, ib, ic) = (a.fix().index(), b.fix().index(), c.fix().index());
        let cen = (verts[ia] + verts[ib] + verts[ic]) / 3.0;
        if point_in_poly(cen, poly) { tris.push([ia, ib, ic]); }
    }
    (verts, tris)
}

/// Bevelled extrusion whose caps bulge outwards ("pillow") away from the edge, like moulded plastic.
#[allow(clippy::too_many_arguments)]
pub fn extrude_pillow(outline: &[Vec2], depth: f32, bevel_t: f32, bevel_s: f32, segs: usize, pillow_front: f32, pillow_back: f32, pillow_r: f32) -> MeshData {
    let mut pts: Vec<Vec2> = outline.to_vec();
    if signed_area(&pts) < 0.0 { pts.reverse(); }
    let n = pts.len();
    let nrm2 = smooth_normals_2d(&pts);
    let mut m = MeshData::default();
    // rings: front bevel (cap edge -> wall), back bevel (wall -> cap edge)
    let mut rings: Vec<(f32, f32, f32, f32)> = Vec::new(); // inset, z, normal radial, normal z
    for k in 0..=segs {
        let phi = k as f32 / segs as f32 * std::f32::consts::FRAC_PI_2;
        let inset = bevel_s * (1.0 - phi.sin());
        let z = depth / 2.0 + bevel_t * phi.cos();
        let (nr, nz) = (bevel_t * phi.sin(), bevel_s * phi.cos());
        let l = (nr * nr + nz * nz).sqrt().max(1e-6);
        rings.push((inset, z, nr / l, nz / l));
    }
    for k in (0..=segs).rev() {
        let (i, z, nr, nz) = rings[k];
        rings.push((i, -z, nr, -nz));
    }
    for &(inset, z, nr, nz) in &rings {
        for i in 0..n {
            let p = pts[i] - nrm2[i] * inset;
            m.pos.push(Vec3::new(p.x, p.y, z));
            let d = nrm2[i].normalize();
            m.nrm.push(Vec3::new(d.x * nr, d.y * nr, nz).normalize());
        }
    }
    for r in 0..rings.len() - 1 {
        let a = (r * n) as u32; let b = ((r + 1) * n) as u32;
        for i in 0..n as u32 {
            let j = (i + 1) % n as u32;
            m.idx.extend_from_slice(&[a + i, b + i, a + j, a + j, b + i, b + j]);
        }
    }
    // caps
    let inner: Vec<Vec2> = (0..n).map(|i| pts[i] - nrm2[i] * bevel_s).collect();
    let zc = depth / 2.0 + bevel_t;
    if pillow_front == 0.0 && pillow_back == 0.0 {
        let flat: Vec<f64> = inner.iter().flat_map(|p| [p.x as f64, p.y as f64]).collect();
        let tris = earcutr::earcut(&flat, &[], 2).unwrap_or_default();
        for (sign, z) in [(1.0f32, zc), (-1.0f32, -zc)] {
            let base = m.pos.len() as u32;
            for p in &inner { m.pos.push(Vec3::new(p.x, p.y, z)); m.nrm.push(Vec3::new(0.0, 0.0, sign)); }
            for t in tris.chunks(3) {
                let (a, b, c) = (inner[t[0]], inner[t[1]], inner[t[2]]);
                let ccw = (b - a).perp_dot(c - a) > 0.0;
                let (i0, i1, i2) = (t[0] as u32, t[1] as u32, t[2] as u32);
                if ccw == (sign > 0.0) { m.idx.extend_from_slice(&[base + i0, base + i1, base + i2]); }
                else { m.idx.extend_from_slice(&[base + i0, base + i2, base + i1]); }
            }
        }
    } else {
        let (verts, tris) = cap_mesh(&inner, 0.13);
        let dist: Vec<f32> = verts.iter().map(|p| dist_to_poly(*p, &inner)).collect();
        for (sign, z, pillow) in [(1.0f32, zc, pillow_front), (-1.0f32, -zc, pillow_back)] {
            let base = m.pos.len() as u32;
            for (p, d) in verts.iter().zip(&dist) {
                let k = 1.0 - (-(d / pillow_r) * (d / pillow_r)).exp();
                m.pos.push(Vec3::new(p.x, p.y, z + sign * pillow * k));
                m.nrm.push(Vec3::new(0.0, 0.0, sign));
            }
            for t in &tris {
                let (a, b, c) = (verts[t[0]], verts[t[1]], verts[t[2]]);
                let ccw = (b - a).perp_dot(c - a) > 0.0;
                let (i0, i1, i2) = (t[0] as u32, t[1] as u32, t[2] as u32);
                if ccw == (sign > 0.0) { m.idx.extend_from_slice(&[base + i0, base + i1, base + i2]); }
                else { m.idx.extend_from_slice(&[base + i0, base + i2, base + i1]); }
            }
        }
    }
    m
}

/// Cylinder along Y, centred, with caps. r_top at +y.
pub fn cylinder(r_top: f32, r_bot: f32, h: f32, seg: usize, caps: bool) -> MeshData {
    let mut m = MeshData::default();
    let slope = (r_bot - r_top) / h;
    for i in 0..=seg {
        let a = i as f32 / seg as f32 * std::f32::consts::TAU;
        let (s, c) = (a.sin(), a.cos());
        let n = Vec3::new(s, slope, c).normalize();
        m.pos.push(Vec3::new(r_top * s, h / 2.0, r_top * c)); m.nrm.push(n);
        m.pos.push(Vec3::new(r_bot * s, -h / 2.0, r_bot * c)); m.nrm.push(n);
    }
    for i in 0..seg as u32 {
        let (a, b, c, d) = (i * 2, i * 2 + 1, i * 2 + 2, i * 2 + 3);
        m.idx.extend_from_slice(&[a, b, c, c, b, d]);
    }
    if caps {
        for (y, r, sy) in [(h / 2.0, r_top, 1.0f32), (-h / 2.0, r_bot, -1.0f32)] {
            let base = m.pos.len() as u32;
            m.pos.push(Vec3::new(0.0, y, 0.0)); m.nrm.push(Vec3::new(0.0, sy, 0.0));
            for i in 0..=seg {
                let a = i as f32 / seg as f32 * std::f32::consts::TAU;
                m.pos.push(Vec3::new(r * a.sin(), y, r * a.cos())); m.nrm.push(Vec3::new(0.0, sy, 0.0));
            }
            for i in 0..seg as u32 {
                if sy > 0.0 { m.idx.extend_from_slice(&[base, base + 1 + i, base + 2 + i]); }
                else { m.idx.extend_from_slice(&[base, base + 2 + i, base + 1 + i]); }
            }
        }
    }
    m
}

/// Torus in the XY plane (axis = Z). `tubular` = 3 gives a triangle, 4 a square.
pub fn torus(radius: f32, tube: f32, radial: usize, tubular: usize) -> MeshData {
    let mut m = MeshData::default();
    for j in 0..=radial {
        for i in 0..=tubular {
            let u = i as f32 / tubular as f32 * std::f32::consts::TAU;
            let v = j as f32 / radial as f32 * std::f32::consts::TAU;
            let cx = radius * u.cos(); let cy = radius * u.sin();
            let p = Vec3::new((radius + tube * v.cos()) * u.cos(), (radius + tube * v.cos()) * u.sin(), tube * v.sin());
            m.pos.push(p);
            m.nrm.push((p - Vec3::new(cx, cy, 0.0)).normalize());
        }
    }
    let t = tubular as u32 + 1;
    for j in 1..=radial as u32 {
        for i in 1..=tubular as u32 {
            let a = t * j + i - 1; let b = t * (j - 1) + i - 1; let c = t * (j - 1) + i; let d = t * j + i;
            m.idx.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
    m
}

/// Capsule along Y: total length = len + 2r.
pub fn capsule(r: f32, len: f32, seg: usize, rings: usize) -> MeshData {
    let mut m = MeshData::default();
    let mut rows: Vec<(f32, f32, f32)> = Vec::new(); // y, radius, ny
    for k in 0..=rings { let a = k as f32 / rings as f32 * std::f32::consts::FRAC_PI_2; rows.push((len / 2.0 + r * a.cos(), r * a.sin(), a.cos())); }
    for k in 0..=rings { let a = k as f32 / rings as f32 * std::f32::consts::FRAC_PI_2; rows.push((-len / 2.0 - r * a.sin(), r * a.cos(), -a.sin())); }
    for &(y, rad, ny) in &rows {
        let rn = (1.0 - ny * ny).max(0.0).sqrt();
        for i in 0..=seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            m.pos.push(Vec3::new(rad * a.sin(), y, rad * a.cos()));
            m.nrm.push(Vec3::new(rn * a.sin(), ny, rn * a.cos()).normalize());
        }
    }
    let w = seg as u32 + 1;
    for r_ in 0..rows.len() as u32 - 1 {
        for i in 0..seg as u32 {
            let (a, b, c, d) = (r_ * w + i, (r_ + 1) * w + i, r_ * w + i + 1, (r_ + 1) * w + i + 1);
            m.idx.extend_from_slice(&[a, b, c, c, b, d]);
        }
    }
    m
}

pub fn sphere(r: f32, seg: usize, rings: usize) -> MeshData { capsule(r, 0.0, seg, rings) }

pub fn bx(w: f32, h: f32, d: f32) -> MeshData {
    let mut m = MeshData::default();
    let faces = [
        (Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()),
        (-Vec3::unit_x(), Vec3::unit_y(), -Vec3::unit_z()),
        (Vec3::unit_y(), Vec3::unit_z(), Vec3::unit_x()),
        (-Vec3::unit_y(), Vec3::unit_z(), -Vec3::unit_x()),
        (Vec3::unit_z(), Vec3::unit_y(), -Vec3::unit_x()),
        (-Vec3::unit_z(), Vec3::unit_y(), Vec3::unit_x()),
    ];
    let half = Vec3::new(w / 2.0, h / 2.0, d / 2.0);
    for (n, u, v) in faces {
        let base = m.pos.len() as u32;
        for (su, sv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = n + u * su + v * sv;
            m.pos.push(Vec3::new(p.x * half.x, p.y * half.y, p.z * half.z));
            m.nrm.push(n);
        }
        // ensure outward winding
        let (a, b, c) = (m.pos[base as usize], m.pos[base as usize + 1], m.pos[base as usize + 2]);
        if (b - a).cross(c - a).dot(n) > 0.0 { m.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]); }
        else { m.idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]); }
    }
    m
}

pub fn translate(x: f32, y: f32, z: f32) -> Mat4 { Mat4::from_translation(Vec3::new(x, y, z)) }
pub fn rot_x(a: f32) -> Mat4 { Mat4::from_angle_x(three_d::Rad(a)) }
pub fn rot_y(a: f32) -> Mat4 { Mat4::from_angle_y(three_d::Rad(a)) }
pub fn rot_z(a: f32) -> Mat4 { Mat4::from_angle_z(three_d::Rad(a)) }
pub fn scale3(x: f32, y: f32, z: f32) -> Mat4 { Mat4::from_nonuniform_scale(x, y, z) }

/// Chaikin corner cutting for a closed polyline (rounds sharp corners).
pub fn chaikin(p: &[Vec2], iters: usize) -> Vec<Vec2> {
    let mut cur = p.to_vec();
    for _ in 0..iters {
        let n = cur.len();
        let mut next = Vec::with_capacity(n * 2);
        for i in 0..n {
            let (a, b) = (cur[i], cur[(i + 1) % n]);
            next.push(a * 0.75 + b * 0.25);
            next.push(a * 0.25 + b * 0.75);
        }
        cur = next;
    }
    cur
}

#[cfg(test)]
mod geom_tests {
    use super::*;
    #[test]
    fn extrude_has_both_caps() {
        let o = rounded_rect(4.0, 2.0, 0.5, 6);
        let m = extrude(&o, 1.0, 0.2, 0.2, 4);
        let front = m.idx.chunks(3).filter(|t| t.iter().all(|&i| m.pos[i as usize].z > 0.69)).count();
        let back = m.idx.chunks(3).filter(|t| t.iter().all(|&i| m.pos[i as usize].z < -0.69)).count();
        println!("front {front} back {back} total {}", m.idx.len() / 3);
        assert!(front > 0 && back > 0);
    }
}
