//! Gyro + accelerometer fusion (Mahony-style complementary filter) for the free view.
use three_d::{InnerSpace, Quat, Rad, Rotation3, Vec3};

#[derive(Clone, Debug)]
pub struct Orientation {
    pub q: Quat,
    pub reference: Quat,
    pub bias: [f32; 3],
    pub invert: [bool; 3],
    still_time: f32,
    acc: [f32; 3],
    n: u32,
    prev_ts: Option<u32>,
    settle: f32,
    need_recenter: bool,
}

impl Orientation {
    pub fn new() -> Self {
        Self {
            q: Quat::new(1.0, 0.0, 0.0, 0.0),
            reference: Quat::new(1.0, 0.0, 0.0, 0.0),
            bias: [0.0; 3], invert: [false; 3], still_time: 0.0, acc: [0.0; 3], n: 0,
            prev_ts: None, settle: 0.0, need_recenter: true,
        }
    }

    pub fn recenter(&mut self) { self.reference = self.q; }

    pub fn update(&mut self, gyro_deg: [f32; 3], accel_g: [f32; 3], ts: u32) {
        let mut dt = 1.0 / 250.0;
        if let Some(p) = self.prev_ts {
            let d = ts.wrapping_sub(p) as f32 / 3.0e6; // sensor ticks are ~0.33 us
            if d > 0.0 && d < 0.1 { dt = d; }
        }
        self.prev_ts = Some(ts);
        let sg = |i: usize| if self.invert[i] { -1.0 } else { 1.0 };
        let mut w = Vec3::new(
            (gyro_deg[0] - self.bias[0]) * sg(0),
            (gyro_deg[1] - self.bias[1]) * sg(1),
            (gyro_deg[2] - self.bias[2]) * sg(2),
        ) * (std::f32::consts::PI / 180.0);

        // learn gyro bias while the pad lies still
        let mag = (accel_g[0].powi(2) + accel_g[1].powi(2) + accel_g[2].powi(2)).sqrt();
        let still = (mag - 1.0).abs() < 0.05 && (0..3).all(|i| (gyro_deg[i] - self.bias[i]).abs() < 2.5);
        if still {
            self.still_time += dt;
            for i in 0..3 { self.acc[i] += gyro_deg[i]; }
            self.n += 1;
            if self.still_time > 1.0 && self.n > 50 {
                for i in 0..3 { self.bias[i] = self.bias[i] * 0.5 + (self.acc[i] / self.n as f32) * 0.5; }
                self.still_time = 0.0; self.acc = [0.0; 3]; self.n = 0;
            }
        } else {
            self.still_time = 0.0; self.acc = [0.0; 3]; self.n = 0;
        }

        // accelerometer tilt correction
        if mag > 0.6 && mag < 1.4 {
            let a = Vec3::new(accel_g[0] * sg(0), accel_g[1] * sg(1), accel_g[2] * sg(2)).normalize();
            let up = self.q.conjugate() * Vec3::new(0.0, 1.0, 0.0);
            let e = a.cross(up);
            w += e * 1.5;
        }
        let ang = w.magnitude() * dt;
        if ang > 1e-9 {
            let dq = Quat::from_axis_angle(w.normalize(), Rad(ang));
            self.q = (self.q * dq).normalize();
        }
        if self.need_recenter {
            self.settle += dt;
            if self.settle > 0.6 { self.recenter(); self.need_recenter = false; }
        }
    }

    /// Rotation to apply to the 3D model. Device frame: X right, Y out of the face, Z towards the player.
    /// Model frame: X right, Y up (towards the triggers), Z out of the face.
    pub fn model_rotation(&self) -> Quat {
        let d = self.q * self.reference.conjugate();
        let m = Quat::from_angle_x(Rad(std::f32::consts::FRAC_PI_2));
        m * d * m.conjugate()
    }
}

impl Default for Orientation { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accel_correction_converges() {
        let mut o = Orientation::new();
        o.q = Quat::from_angle_x(Rad(0.6)) * Quat::from_angle_z(Rad(-0.4));
        let mut ts = 0u32;
        for _ in 0..4000 { ts = ts.wrapping_add(12_000); o.update([0.0; 3], [0.0, 1.0, 0.0], ts); }
        let up = o.q.conjugate() * Vec3::new(0.0, 1.0, 0.0);
        assert!((up - Vec3::new(0.0, 1.0, 0.0)).magnitude() < 0.02, "estimated up {up:?}");
    }
}
