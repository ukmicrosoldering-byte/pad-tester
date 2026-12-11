//! 3D DualSense model (the user's textured model, split into movable parts in Blender: see assets/rig_blender.py)
//! rendered with three-d. Every input animates about its real pivot: buttons press in and glow, sticks tilt
//! around a ball joint, triggers swing on their hinge, bumpers click down, touch points show,
//! lightbar / player LEDs / mute LED mirror the outputs, motors shake the model, mics/speaker/actuators glow.

use crate::dualsense::{Btn, InputState, OutState, PadKind, TOUCH_W};
use crate::geom::*;
use three_d::*;

static MODEL_GLB: &[u8] = include_bytes!("../assets/dualsense.glb");
static DS4_GLB: &[u8] = include_bytes!("../assets/dualshock4.glb");
static XBOX_SERIES_GLB: &[u8] = include_bytes!("../assets/xbox_series.glb");
static XBOX_ONE_GLB: &[u8] = include_bytes!("../assets/xbox_one.glb");
static XBOX_ELITE_GLB: &[u8] = include_bytes!("../assets/xbox_elite.glb");
static SWITCH_PRO_GLB: &[u8] = include_bytes!("../assets/switch_pro.glb");

/// Model space -> app space: glTF units (controller 2.0 wide) scaled to 16 wide, centred like the camera expects.
fn model_tf() -> Mat4 { Mat4::from_translation(vec3(0.0, -1.9, 0.0)) * Mat4::from_scale(8.0) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View { Front, Rear, Free }

#[derive(Clone)]
pub struct RenderParams {
    pub kind: PadKind,
    pub state: Option<InputState>,
    pub out: OutState,
    pub view: View,
    pub user_yaw: f32,
    pub user_pitch: f32,
    pub zoom: f32,
    pub model_rot: Quat,
    pub edge: bool,
    pub mic_levels: [f32; 2],
    pub speaker_level: f32,
    pub haptic_levels: [f32; 2],
    pub time: f32,
    pub highlight: Option<Btn>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Group {
    Body,
    Button(Btn),
    /// Xbox one-piece D-pad: rocks toward the pressed direction
    DPad,
    /// Switch Pro D-pad arm: moves with the whole cross, lights only for its own direction
    DPadArm(Btn),
    StickCap(bool),
    Trigger(bool),
    Bumper(bool),
    TouchDot(usize),
    Static,
    Lightbar,
    PlayerLed(usize),
    MuteLed,
    /// Switch Pro: the light ring around the Home button
    HomeRing,
    Mic(usize),
    Speaker,
    Haptic(usize),
    EdgeOnly(Option<Btn>),
}

struct Part {
    gm: Gm<Mesh, PhysicalMaterial>,
    local: Mat4,
    group: Group,
    highlight: bool,
    base_emissive: Srgba,
    /// contributes to the bloom pass with its emissive colour
    glows: bool,
    /// shown only while its indicator is active (overlay markers)
    overlay: bool,
}

const ACCENT: [f32; 3] = [0.22, 0.78, 1.0];

#[derive(Clone, Copy)]
struct MatDef { albedo: [u8; 3], rough: f32, metal: f32 }
const GLOSS: MatDef = MatDef { albedo: [34, 36, 42], rough: 0.16, metal: 0.05 };
const DOME: MatDef = MatDef { albedo: [20, 21, 24], rough: 0.5, metal: 0.0 };
const HOLE: MatDef = MatDef { albedo: [6, 6, 7], rough: 0.95, metal: 0.0 };

#[derive(Clone, Copy)]
struct Bounds { min: Vec3, max: Vec3 }
impl Default for Bounds { fn default() -> Self { Bounds { min: vec3(0.0, 0.0, 0.0), max: vec3(0.0, 0.0, 0.0) } } }
impl Bounds {
    fn center(&self) -> Vec3 { (self.min + self.max) * 0.5 }
}

struct GlowEffect { mode: i32, dir: Vec2, gain: f32 }

impl Effect for GlowEffect {
    fn fragment_shader_source(&self, _l: &[&dyn Light], color_texture: Option<ColorTexture>, _d: Option<DepthTexture>) -> String {
        format!("{}
            in vec2 uvs;
            layout (location = 0) out vec4 outColor;
            uniform int mode;
            uniform vec2 dir;
            uniform float gain;
            void main() {{
                if (mode == 1) {{
                    float w0 = 0.227027; float w1 = 0.1945946; float w2 = 0.1216216; float w3 = 0.054054; float w4 = 0.016216;
                    vec3 r = sample_color(uvs).rgb * w0;
                    r += (sample_color(uvs + dir).rgb + sample_color(uvs - dir).rgb) * w1;
                    r += (sample_color(uvs + 2.0 * dir).rgb + sample_color(uvs - 2.0 * dir).rgb) * w2;
                    r += (sample_color(uvs + 3.0 * dir).rgb + sample_color(uvs - 3.0 * dir).rgb) * w3;
                    r += (sample_color(uvs + 4.0 * dir).rgb + sample_color(uvs - 4.0 * dir).rgb) * w4;
                    outColor = vec4(r, 1.0);
                }} else if (mode == 2) {{
                    vec3 c = sample_color(uvs).rgb * gain;
                    outColor = vec4(c, 0.0);
                }} else {{
                    vec4 c = sample_color(uvs);
                    outColor = vec4(c.rgb, c.a);
                }}
            }}", color_texture.map(|t| t.fragment_shader_source()).unwrap_or_default())
    }
    fn id(&self, _c: Option<ColorTexture>, _d: Option<DepthTexture>) -> EffectMaterialId { EffectMaterialId(0x0101) }
    fn use_uniforms(&self, program: &Program, _v: &dyn Viewer, _l: &[&dyn Light], color_texture: Option<ColorTexture>, _d: Option<DepthTexture>) {
        program.use_uniform("mode", self.mode);
        program.use_uniform_if_required("dir", self.dir);
        program.use_uniform_if_required("gain", self.gain);
        if let Some(t) = color_texture { t.use_uniforms(program); }
    }
    fn render_states(&self) -> RenderStates {
        let blend = match self.mode {
            2 => Blend::Enabled { source_rgb_multiplier: BlendMultiplierType::One, source_alpha_multiplier: BlendMultiplierType::Zero,
                destination_rgb_multiplier: BlendMultiplierType::One, destination_alpha_multiplier: BlendMultiplierType::One,
                rgb_equation: BlendEquationType::Add, alpha_equation: BlendEquationType::Add },
            0 => Blend::Enabled { source_rgb_multiplier: BlendMultiplierType::One, source_alpha_multiplier: BlendMultiplierType::One,
                destination_rgb_multiplier: BlendMultiplierType::OneMinusSrcAlpha, destination_alpha_multiplier: BlendMultiplierType::OneMinusSrcAlpha,
                rgb_equation: BlendEquationType::Add, alpha_equation: BlendEquationType::Add },
            _ => Blend::Disabled,
        };
        RenderStates { depth_test: DepthTest::Always, write_mask: WriteMask::COLOR, cull: Cull::None, blend }
    }
}

struct Post {
    w: u32,
    h: u32,
    msaa: RenderTargetMultisample<[u8; 4], f32>,
    color: Texture2D,
    glow: Texture2D,
    glow_depth: DepthTexture2D,
    blur_a: Texture2D,
    blur_b: Texture2D,
}

impl Post {
    fn new(ctx: &Context, w: u32, h: u32, samples: u32) -> Self {
        let tex = |w: u32, h: u32| Texture2D::new_empty::<[u8; 4]>(ctx, w.max(1), h.max(1), Interpolation::Linear, Interpolation::Linear, None, Wrapping::ClampToEdge, Wrapping::ClampToEdge);
        let (gw, gh) = ((w / 2).max(1), (h / 2).max(1));
        let (bw, bh) = ((w / 4).max(1), (h / 4).max(1));
        Post {
            w, h,
            msaa: RenderTargetMultisample::new(ctx, w.max(1), h.max(1), samples),
            color: tex(w, h),
            glow: tex(gw, gh),
            glow_depth: DepthTexture2D::new::<f32>(ctx, gw, gh, Wrapping::ClampToEdge, Wrapping::ClampToEdge),
            blur_a: tex(bw, bh),
            blur_b: tex(bw, bh),
        }
    }
}


pub struct Scene3D {
    ctx: Context,
    parts: Vec<Part>,
    ambient: AmbientLight,
    lights: Vec<DirectionalLight>,
    btn_amt: [f32; 23],
    cam_pos: Vec3,
    cam_target: Vec3,
    rot: Quat,
    last_time: f32,
    rng: u32,
    post: Option<Post>,
    pub msaa_samples: u32,
    touch_box: Bounds,
    pub kind: PadKind,
}

/// Drop triangles that reach below `z` (node-local). Used to cut the original stick's wide base skirt, which
/// otherwise shows as a pale ring around the cap; the dark dome replaces it.
fn trim_below(tri: &mut three_d_asset::TriMesh, z: f32) {
    let pos = tri.positions.to_f32();
    let idx: Vec<u32> = match &tri.indices {
        three_d_asset::Indices::U8(v) => v.iter().map(|&i| i as u32).collect(),
        three_d_asset::Indices::U16(v) => v.iter().map(|&i| i as u32).collect(),
        three_d_asset::Indices::U32(v) => v.clone(),
        three_d_asset::Indices::None => (0..pos.len() as u32).collect(),
    };
    let kept: Vec<u32> = idx.chunks(3).filter(|t| t.len() == 3 && t.iter().all(|&i| pos[i as usize].z >= z)).flatten().copied().collect();
    tri.indices = three_d_asset::Indices::U32(kept);
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

fn studio_environment(ctx: &Context) -> TextureCubeMap {
    let n = 64usize;
    let face = |f: usize| -> CpuTexture {
        let mut data = Vec::with_capacity(n * n);
        for t in 0..n {
            for s in 0..n {
                let u = (s as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let v = (t as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let d = match f {
                    0 => vec3(1.0, -v, -u),
                    1 => vec3(-1.0, -v, u),
                    2 => vec3(u, 1.0, v),
                    3 => vec3(u, -1.0, -v),
                    4 => vec3(u, -v, 1.0),
                    _ => vec3(-u, -v, -1.0),
                }.normalize();
                let base = 0.05 + 0.25 * smoothstep(-0.3, 0.9, d.y);
                let mut c = [base * 0.9, base * 0.95, base * 1.05];
                let soft = |dir: Vec3, size: f32, power: f32| { let a = d.dot(dir.normalize()); smoothstep(1.0 - size, 1.0 - size * 0.4, a) * power };
                let k1 = soft(vec3(0.3, 1.0, 0.5), 0.18, 5.0);
                let k2 = soft(vec3(-1.0, 0.4, 0.9), 0.10, 3.0);
                let rim = soft(vec3(0.9, 0.2, -1.0), 0.08, 2.5);
                c[0] += k1 + k2 + rim * 0.6; c[1] += k1 + k2 + rim * 0.8; c[2] += k1 + k2 * 1.05 + rim * 1.2;
                let floor = smoothstep(0.0, -0.6, d.y) * 0.03;
                c[0] -= floor; c[1] -= floor; c[2] -= floor;
                data.push([c[0].max(0.0), c[1].max(0.0), c[2].max(0.0)]);
            }
        }
        CpuTexture { data: TextureData::RgbF32(data), width: n as u32, height: n as u32, ..Default::default() }
    };
    let faces: Vec<CpuTexture> = (0..6).map(face).collect();
    TextureCubeMap::new(ctx, &faces[0], &faces[1], &faces[2], &faces[3], &faces[4], &faces[5])
}


impl Scene3D {
    pub fn new(ctx: Context, kind: PadKind) -> Self {
        let env = studio_environment(&ctx);
        let ambient = AmbientLight::new_with_environment(&ctx, 0.6, Srgba::WHITE, &env);
        let lights = vec![
            DirectionalLight::new(&ctx, 1.7, Srgba::new_opaque(255, 250, 242), vec3(-0.4, -0.7, -1.0)),
            DirectionalLight::new(&ctx, 0.6, Srgba::new_opaque(170, 205, 255), vec3(0.8, -0.3, 0.9)),
            DirectionalLight::new(&ctx, 0.6, Srgba::WHITE, vec3(0.0, 1.0, -0.4)),
            DirectionalLight::new(&ctx, 0.75, Srgba::new_opaque(255, 248, 240), vec3(0.35, -0.75, 1.0)),
            DirectionalLight::new(&ctx, 0.7, Srgba::new_opaque(150, 190, 255), vec3(0.95, -0.2, -0.35)),
            DirectionalLight::new(&ctx, 0.7, Srgba::new_opaque(150, 190, 255), vec3(-0.95, -0.2, -0.35)),
        ];
        let mut s = Scene3D {
            ctx, parts: Vec::new(), ambient, lights, btn_amt: [0.0; 23],
            cam_pos: vec3(0.0, 0.8, 34.0), cam_target: vec3(0.0, 0.2, 0.0),
            rot: Quat::new(1.0, 0.0, 0.0, 0.0), last_time: 0.0, rng: 12345, post: None, msaa_samples: 4,
            touch_box: Bounds::default(), kind,
        };
        s.build();
        s
    }

    pub fn context(&self) -> &Context { &self.ctx }

    fn add_e(&mut self, mesh: MeshData, m: MatDef, local: Mat4, group: Group, highlight: bool, emissive: Srgba, overlay: bool) {
        let cpu = mesh.to_cpu();
        let mut mat = PhysicalMaterial::new_opaque(&self.ctx, &CpuMaterial {
            albedo: Srgba::new_opaque(m.albedo[0], m.albedo[1], m.albedo[2]),
            roughness: m.rough, metallic: m.metal, emissive, ..Default::default()
        });
        mat.render_states.cull = Cull::None;
        let gm = Gm::new(Mesh::new(&self.ctx, &cpu), mat);
        self.parts.push(Part { gm, local, group, highlight, base_emissive: emissive, glows: true, overlay });
    }

    /// Load the rigged glTF model: one node per movable part, its origin at the part's pivot.
    fn build(&mut self) {
        use std::f32::consts::FRAC_PI_2;
        let mut raw = three_d_asset::io::RawAssets::new();
        let _ds4 = self.kind.ds4();
        let xbox = self.kind.xbox();
        // Switch Pro: no touchpad, and its sticks were cut from the shell, so it gets the same treatment as the Xbox pads here
        let no_extras = xbox || self.kind.switch();
        raw.insert("pad.glb", match self.kind {
            PadKind::DualShock4 => DS4_GLB, PadKind::XboxSeries => XBOX_SERIES_GLB, PadKind::XboxOne => XBOX_ONE_GLB,
            PadKind::XboxElite => XBOX_ELITE_GLB, PadKind::DualSense => MODEL_GLB, PadKind::SwitchPro => SWITCH_PRO_GLB,
        }.to_vec());
        let scene: three_d_asset::Scene = raw.deserialize("pad.glb").expect("embedded controller model");
        // one GPU material per source material; parts share its textures
        let mats: Vec<PhysicalMaterial> = scene.materials.iter().map(|m| {
            // Xbox models: the face-button domes are tinted clear plastic over the coloured letters
            let mut pm = if xbox && m.albedo.a < 255 { PhysicalMaterial::new_transparent(&self.ctx, m) } else { PhysicalMaterial::new_opaque(&self.ctx, m) };
            // Switch Pro: the shell is a single surface cut into parts, so draw both sides (no see-through gaps)
            pm.render_states.cull = Cull::Back;
            pm
        }).collect();
        // face buttons and D-pad caps are clear plastic over printed symbols: those use the model's opacity map
        let clear: Vec<Option<PhysicalMaterial>> = scene.materials.iter().map(|m| {
            if m.albedo_texture.as_ref().map(|t| matches!(t.data, TextureData::RgbaU8(_))).unwrap_or(false) {
                let mut pm = PhysicalMaterial::new_transparent(&self.ctx, m);
                pm.render_states.cull = Cull::Back;
                Some(pm)
            } else { None }
        }).collect();
        let tf = model_tf();
        let mut boxes: std::collections::HashMap<String, Bounds> = Default::default();
        fn walk(n: &three_d_asset::Node, parent: Mat4, out: &mut Vec<(String, Mat4, three_d_asset::Geometry, Option<usize>)>, name: &str) {
            let t = parent * n.transformation;
            let nm = if name.is_empty() { n.name.clone() } else { name.to_string() };
            if let Some(g) = &n.geometry { out.push((nm.clone(), t, g.clone(), n.material_index)); }
            for c in &n.children { walk(c, t, out, &nm); }
        }
        let mut prims = vec![];
        for n in &scene.children { walk(n, Mat4::identity(), &mut prims, ""); }
        let mut pivots: std::collections::HashMap<String, Mat4> = Default::default();
        let mut body_pts: Vec<Vec3> = vec![];
        for (name, node_tf, geom, mi) in prims {
            let three_d_asset::Geometry::Triangles(mut tri) = geom else { continue };
            if self.kind.dualsense() && (name == "stick_l" || name == "stick_r") { trim_below(&mut tri, 0.1385); }
            if tri.normals.is_none() { tri.compute_normals(); }
            if tri.tangents.is_none() && tri.uvs.is_some() { tri.compute_tangents(); }
            let local = tf * node_tf;
            pivots.entry(name.clone()).or_insert(local);
            // bounds in app space (rest pose)
            let b = boxes.entry(name.clone()).or_insert(Bounds { min: vec3(1e9, 1e9, 1e9), max: vec3(-1e9, -1e9, -1e9) });
            for p in tri.positions.to_f32() {
                let q = (local * p.extend(1.0)).truncate();
                if name == "body" { body_pts.push(q); }
                b.min = vec3(b.min.x.min(q.x), b.min.y.min(q.y), b.min.z.min(q.z));
                b.max = vec3(b.max.x.max(q.x), b.max.y.max(q.y), b.max.z.max(q.z));
            }
            let (group, highlight) = match name.as_str() {
                "stick_l" => (Group::StickCap(true), true),
                "stick_r" => (Group::StickCap(false), true),
                "trig_l" => (Group::Trigger(true), true),
                "trig_r" => (Group::Trigger(false), true),
                "bump_l" => (Group::Bumper(true), true),
                "bump_r" => (Group::Bumper(false), true),
                "touchpad" => (Group::Button(Btn::Touchpad), true),
                "lightbar" => (Group::Lightbar, false),
                "btn_mute" => (Group::MuteLed, false),
                "btn_cross" => (Group::Button(Btn::Cross), true),
                "btn_circle" => (Group::Button(Btn::Circle), true),
                "btn_square" => (Group::Button(Btn::Square), true),
                "btn_triangle" => (Group::Button(Btn::Triangle), true),
                "btn_up" => (Group::Button(Btn::Up), true),
                "btn_down" => (Group::Button(Btn::Down), true),
                "btn_left" => (Group::Button(Btn::Left), true),
                "btn_right" => (Group::Button(Btn::Right), true),
                "btn_create" => (Group::Button(Btn::Create), true),
                "btn_options" => (Group::Button(Btn::Options), true),
                "btn_ps" => (Group::Button(Btn::Ps), true),
                "dpad" => (Group::DPad, true),
                "dpad_up" => (Group::DPadArm(Btn::Up), true),
                "dpad_down" => (Group::DPadArm(Btn::Down), true),
                "dpad_left" => (Group::DPadArm(Btn::Left), true),
                "dpad_right" => (Group::DPadArm(Btn::Right), true),
                // Xbox: Share (Series X|S) and the Elite back paddles P1-P4
                "btn_share" => (Group::Button(Btn::Mute), true),
                "pad_p1" => (Group::Button(Btn::BackR), true),
                "pad_p2" => (Group::Button(Btn::FnR), true),
                "pad_p3" => (Group::Button(Btn::BackL), true),
                "pad_p4" => (Group::Button(Btn::FnL), true),
                _ => (Group::Body, false),
            };
            let is_cap = matches!(group, Group::Button(Btn::Cross | Btn::Circle | Btn::Square | Btn::Triangle | Btn::Up | Btn::Down | Btn::Left | Btn::Right));
            let clear_mat = if is_cap { mi.and_then(|i| clear.get(i).cloned().flatten()) } else { None };
            let clear_mat_used = clear_mat.is_some();
            let mut mat = clear_mat.or_else(|| mi.and_then(|i| mats.get(i)).cloned()).unwrap_or_else(|| PhysicalMaterial::new_opaque(&self.ctx, &CpuMaterial::default()));
            // Switch Pro: the moving parts are open shells cut from one surface; draw both sides so a tilted stick or
            // pressed trigger never shows a gap (the shell's own openings are closed in the model itself)
            if self.kind.switch() && group != Group::Body { mat.render_states.cull = Cull::None; }
            if name.starts_with("well_") {
                // DualShock 4 D-pad / face-button surrounds: glossy black plastic (their texture is a grey mask)
                mat = PhysicalMaterial::new_opaque(&self.ctx, &CpuMaterial { albedo: Srgba::new_opaque(8, 8, 9), roughness: 0.92, metallic: 0.0, ..Default::default() });
                mat.render_states.cull = Cull::None;
            }
            let base_emissive = mat.emissive;
            // body: its emissive texture is the lightbar light guide; driven by the lightbar colour, no bloom of the whole shell
            let glows = group != Group::Body;
            if group != Group::Body { mat.emissive = Srgba::BLACK; }
            if is_cap && clear_mat_used {
                // the symbols are clear windows in the cap: put a smoky backing under it so they read on any background
                let mut back = PhysicalMaterial::new_opaque(&self.ctx, &CpuMaterial { albedo: Srgba::new_opaque(52, 55, 64), roughness: 0.4, metallic: 0.0, ..Default::default() });
                back.render_states.cull = Cull::Back;
                let bgm = Gm::new(Mesh::new(&self.ctx, &tri), back);
                // squash the cap into a thin disc at its own back face, behind the printed symbol insert
                let zmin = tri.positions.to_f32().iter().map(|p| p.z).fold(f32::MAX, f32::min);
                let flat = Mat4::from_translation(vec3(0.0, 0.0, zmin + 0.0005)) * Mat4::from_nonuniform_scale(0.97, 0.97, 0.04) * Mat4::from_translation(vec3(0.0, 0.0, -zmin));
                self.parts.push(Part { gm: bgm, local: local * flat, group, highlight: false, base_emissive: Srgba::BLACK, glows: false, overlay: false });
            }
            let gm = Gm::new(Mesh::new(&self.ctx, &tri), mat);
            self.parts.push(Part { gm, local, group, highlight, base_emissive: if group == Group::Body { base_emissive } else { Srgba::BLACK }, glows, overlay: false });
        }
        let get = |n: &str| boxes.get(n).copied().unwrap_or_default();
        let body = get("body");
        let tp = get("touchpad");
        self.touch_box = tp;
        // ---- overlays positioned from the model's own part bounds ----
        for i in 0..if no_extras { 0 } else { 2 } {
            let col = if i == 0 { Srgba::new_opaque(60, 200, 255) } else { Srgba::new_opaque(255, 110, 220) };
            self.add_e(sphere(0.13, 20, 10), HOLE, translate(0.0, 0.0, 0.0), Group::TouchDot(i), false, col, false);
            self.add_e(cylinder(0.3, 0.3, 0.01, 32, true), HOLE, rot_x(FRAC_PI_2), Group::TouchDot(i), false, Srgba::new_opaque(col.r / 3, col.g / 3, col.b / 3), false);
        }
        let pl = get("player_leds");
        for i in 0..if !self.kind.dualsense() { 0 } else { 5 } {
            let x = pl.min.x + (pl.max.x - pl.min.x) * (0.1 + 0.2 * i as f32);
            // the real indicator strip sits just under the touchpad's bottom edge; follow the shell surface there
            let y = tp.min.y - 0.16;
            let z = body_pts.iter().filter(|q| (q.x - x).abs() < 0.12 && (q.y - y).abs() < 0.1).map(|q| q.z).fold(f32::MIN, f32::max);
            let z = if z > f32::MIN { z } else { pl.max.z };
            let m = translate(x, y, z + 0.03) * rot_z(FRAC_PI_2);
            self.add_e(capsule(0.06, 0.16, 12, 4), HOLE, m, Group::PlayerLed(i), false, Srgba::BLACK, false);
        }
        // microphones sit either side of the headset jack on the bottom edge
        // (placed on the lowest body surface point near x = +-0.5, i.e. the bottom centre edge)
        let mute = get("btn_mute");
        for (i, x) in (if !self.kind.dualsense() { &[][..] } else { &[-0.5f32, 0.5][..] }).iter().enumerate() {
            let pt = body_pts.iter().filter(|q| (q.x - x).abs() < 0.12 && q.y > mute.min.y - 2.5 && q.y < mute.min.y)
                .min_by(|a, b| a.y.partial_cmp(&b.y).unwrap()).copied()
                .unwrap_or(vec3(*x, mute.min.y - 0.8, mute.center().z));
            self.add_e(sphere(0.09, 12, 6), HOLE, translate(pt.x, pt.y + 0.02, pt.z), Group::Mic(i), false, Srgba::BLACK, true);
        }
        // stick wells: like the real part, each stick sits on a dark dome (a sphere around the stick's ball joint) that fills
        // the opening in the shell at any tilt, plus the shaft between dome and cap
        // (the Switch Pro stick model has its own skirt dome and its opening is lined with a closed dark well)
        for (nm, left) in if (xbox && self.kind != PadKind::XboxOne) || self.kind.switch() { &[][..] } else { &[("stick_l", true), ("stick_r", false)][..] } {
            let (nm, left) = (*nm, *left);
            let sb = get(nm);
            let Some(pv) = pivots.get(nm).copied() else { continue };
            let pc = (pv * vec3(0.0, 0.0, 0.0).extend(1.0)).truncate();
            let r_cap = (sb.max.x - sb.min.x) * 0.5;
            // the shell opening: nearest shell vertex to the stick axis above the ball joint
            let rim = body_pts.iter().filter(|q| q.z > pc.z + 0.05)
                .map(|q| (((q.x - pc.x).powi(2) + (q.y - pc.y).powi(2)).sqrt(), q.z))
                .filter(|(d, _)| *d > r_cap * 0.6)
                .fold((f32::MAX, pc.z), |a, b| if b.0 < a.0 { b } else { a });
            let (hole_r, rim_z) = if rim.0 < r_cap * 2.5 { rim } else { (r_cap * 1.2, sb.min.z + 0.3) };
            let dome_r = ((hole_r * 1.04).powi(2) + (rim_z - pc.z).powi(2)).sqrt() * 0.985;
            // never let the dome reach the front of the cap (a shallow ball joint with a high rim would swallow it)
            let dome_r = dome_r.min((sb.max.z - pc.z) - 0.3 * (sb.max.z - sb.min.z)).max(hole_r);
            self.add_e(sphere(dome_r, 48, 24), DOME, translate(pc.x, pc.y, pc.z), Group::Static, false, Srgba::BLACK, true);
            let top = (sb.min.z - pc.z) / 8.0 + 0.01;
            let bot = dome_r / 8.0 * 0.8;
            if top > bot {
                let rr = r_cap / 8.0 * 0.32;
                self.add_e(cylinder(rr, rr * 1.2, top - bot, 24, true), DOME,
                    pv * translate(0.0, 0.0, (top + bot) * 0.5) * rot_x(FRAC_PI_2), Group::StickCap(left), false, Srgba::BLACK, true);
            }
        }
        if self.kind.switch() {
            // four player lights on the top edge, left of the USB-C port (position approximate)
            let w = body.max.x - body.min.x;
            for i in 0..4 {
                let x = -0.115 * w + 0.03 * w * i as f32;
                let top = body_pts.iter().filter(|q| (q.x - x).abs() < 0.08).fold(None::<Vec3>, |a, q| match a { Some(b) if b.y >= q.y => Some(b), _ => Some(*q) });
                if let Some(t) = top {
                    self.add_e(capsule(0.07, 0.22, 12, 4), HOLE, translate(t.x, t.y + 0.02, t.z) * rot_z(FRAC_PI_2), Group::PlayerLed(i), false, Srgba::BLACK, false);
                }
            }
            // ring light around the Home button
            let ps = get("btn_ps");
            let r = (ps.max.x - ps.min.x) * 0.5;
            if let Some(pv) = pivots.get("btn_ps").copied() {
                let c = (pv * vec3(0.0, 0.0, 0.0).extend(1.0)).truncate();
                self.add_e(torus(r * 1.08, r * 0.12, 40, 10), HOLE, translate(c.x, c.y, ps.max.z - (ps.max.z - ps.min.z) * 0.35), Group::HomeRing, false, Srgba::BLACK, false);
            }
            return;
        }
        if !self.kind.dualsense() { return; }
        // speaker indicator just above the PS button
        let ps = get("btn_ps");
        self.add_e(capsule(0.12, 0.9, 16, 4).transformed(scale3(1.0, 1.0, 0.25)), HOLE, translate(0.0, ps.max.y + 0.42, ps.max.z - 0.02) * rot_z(FRAC_PI_2), Group::Speaker, false, Srgba::BLACK, true);
        // voice-coil actuators inside the grips (glow through the back)
        for (i, s) in [-1.0f32, 1.0].iter().enumerate() {
            self.add_e(sphere(0.45, 16, 8).transformed(scale3(1.0, 1.4, 0.3)), HOLE, translate(5.6 * s, body.min.y + 2.4, body.min.z + 0.15), Group::Haptic(i), false, Srgba::BLACK, true);
        }
        // DualSense Edge extras: back paddles and Fn buttons (shown only for an Edge)
        for (b, s) in [(Btn::BackL, -1.0f32), (Btn::BackR, 1.0)] {
            self.add_e(capsule(0.2, 0.9, 20, 6), GLOSS, translate(5.0 * s, body.min.y + 2.2, body.min.z - 0.05) * rot_z(0.3 * s), Group::EdgeOnly(Some(b)), true, Srgba::BLACK, false);
        }
        let sl = get("stick_l");
        for (b, s) in [(Btn::FnL, -1.0f32), (Btn::FnR, 1.0)] {
            self.add_e(capsule(0.08, 0.22, 16, 4), GLOSS, translate(1.25 * s, sl.min.y - 0.35, sl.min.z + 0.05) * rot_z(FRAC_PI_2), Group::EdgeOnly(Some(b)), true, Srgba::BLACK, false);
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 17; self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) - 0.5
    }

    /// Render into the given target / viewport.
    pub fn render(&mut self, target: &RenderTarget, viewport: Viewport, scissor: ScissorBox, p: &RenderParams) {
        let dt = (p.time - self.last_time).clamp(0.0, 0.1);
        self.last_time = p.time;
        let ease = 1.0 - 0.0005f32.powf(dt);
        let aspect = viewport.width as f32 / viewport.height.max(1) as f32;
        let fit = if aspect < 1.25 { 1.25 / aspect } else { 1.0 } * p.zoom;
        let (cp, ct) = match p.view {
            View::Rear => (vec3(0.0, 20.0, -27.0) * fit, vec3(0.0, 1.2, 0.0)),
            _ => (vec3(0.0, 9.5, 32.0) * fit, vec3(0.0, 0.4, 0.0)),
        };
        self.cam_pos = self.cam_pos + (cp - self.cam_pos) * ease;
        self.cam_target = self.cam_target + (ct - self.cam_target) * ease;
        let camera = Camera::new_perspective(viewport, self.cam_pos, self.cam_target, vec3(0.0, 1.0, 0.0), degrees(30.0), 0.5, 200.0);

        let user = Quat::from_angle_y(Rad(p.user_yaw)) * Quat::from_angle_x(Rad(p.user_pitch));
        let target_rot = if p.view == View::Free { user * p.model_rot } else { user };
        let k = if p.view == View::Free { (ease * 3.0).min(1.0) } else { ease };
        self.rot = self.rot.nlerp(target_rot, k);
        let mut root = Mat4::from(self.rot) * translate(0.0, 0.9, 0.0);

        // rumble shake
        let amp = (p.out.motor_left.max(p.out.motor_right) as f32 / 255.0)
            .max(p.haptic_levels[0].max(p.haptic_levels[1]).min(1.0) * 0.6);
        if amp > 0.01 {
            let j = 0.06 * amp;
            let (a, b, c) = (self.rand(), self.rand(), self.rand());
            root = translate(a * j, b * j, 0.0) * root * rot_z(c * j * 0.3);
        }

        // button smoothing (fast spring so presses read as mechanical, not floaty)
        if let Some(s) = &p.state {
            for b in Btn::ALL {
                let target = match b {
                    Btn::L2 => s.l2 as f32 / 255.0,
                    Btn::R2 => s.r2 as f32 / 255.0,
                    _ => if s.btn(b) { 1.0 } else { 0.0 },
                };
                let a = &mut self.btn_amt[b.idx()];
                *a += (target - *a) * (dt * 40.0).min(1.0);
            }
        } else {
            for a in self.btn_amt.iter_mut() { *a *= 1.0 - (dt * 10.0).min(1.0); }
        }
        let amt = self.btn_amt;
        let st = p.state.clone();
        let lightbar = { let c = p.out.lightbar; Srgba::new_opaque(c[0], c[1], c[2]) };
        let led_b = [255u8, 150, 70][p.out.led_brightness.min(2) as usize];
        let mute_on = p.out.mute_led == 1 || (p.out.mute_led == 2 && (p.time * 4.0).sin() > 0.0);
        let pulse = (p.time * 6.0).sin() * 0.5 + 0.5;
        let tb = self.touch_box;

        let mut visible: Vec<usize> = Vec::with_capacity(self.parts.len());
        for (i, part) in self.parts.iter_mut().enumerate() {
            // `anim` is applied in the part's own pivot space (model units: controller = 2.0 wide)
            let mut anim = Mat4::identity();
            let mut pre = Mat4::identity();
            let mut glow = 0.0f32;
            let mut show = true;
            match part.group {
                Group::Body => { part.gm.material.emissive = if part.gm.material.emissive_texture.is_some() { lightbar } else { Srgba::BLACK }; }
                Group::Button(b) | Group::EdgeOnly(Some(b)) => {
                    if let Group::EdgeOnly(_) = part.group { show = p.edge; }
                    let a = amt[b.idx()];
                    let depth = match b {
                        Btn::Touchpad => 0.009,
                        Btn::Ps | Btn::Create | Btn::Options => 0.012,
                        Btn::Up | Btn::Down | Btn::Left | Btn::Right => 0.016,
                        Btn::BackL | Btn::BackR => -0.012,
                        // Elite lower paddles are pushed toward the front like the upper ones
                        Btn::FnL | Btn::FnR if p.kind.xbox() => -0.012,
                        // Xbox View / Menu / Share are small and shallow
                        Btn::Mute if p.kind.xbox() => 0.008,
                        _ => 0.02,
                    };
                    anim = Mat4::from_translation(vec3(0.0, 0.0, -depth * a));
                    // D-pad arms rock slightly toward the centre pivot like the real cross
                    let rock = 0.05 * a;
                    anim = anim * match b {
                        Btn::Up => rot_x(-rock), Btn::Down => rot_x(rock), Btn::Left => rot_y(rock), Btn::Right => rot_y(-rock), _ => Mat4::identity(),
                    };
                    if matches!(part.group, Group::EdgeOnly(_)) { anim = Mat4::from_translation(vec3(0.0, 0.0, -depth * 8.0 * a)); }
                    glow = a;
                    if p.highlight == Some(b) && a < 0.5 { glow = glow.max(0.35 + pulse * 0.3); }
                }
                Group::DPad | Group::DPadArm(_) => {
                    let (u, d, l, r) = (amt[Btn::Up.idx()], amt[Btn::Down.idx()], amt[Btn::Left.idx()], amt[Btn::Right.idx()]);
                    // the cross pivots on its centre: the pressed arm dips in, the opposite one rises
                    anim = rot_x((d - u) * 0.09) * rot_y((l - r) * 0.09) * Mat4::from_translation(vec3(0.0, 0.0, -0.004 * (u + d + l + r).min(1.0)));
                    if let Group::DPadArm(b) = part.group {
                        // split cross (Switch Pro): only the pressed arm lights up
                        glow = amt[b.idx()];
                        if p.highlight == Some(b) && glow < 0.5 { glow = glow.max(0.35 + pulse * 0.3); }
                    } else if self.kind.switch() || self.kind.xbox() {
                        // the centre of a split cross stays dark
                    } else {
                        glow = u.max(d).max(l).max(r);
                        if matches!(p.highlight, Some(Btn::Up | Btn::Down | Btn::Left | Btn::Right)) && glow < 0.5 { glow = glow.max(0.35 + pulse * 0.3); }
                    }
                }
                Group::EdgeOnly(None) => show = p.edge,
                Group::Static => {}
                Group::StickCap(left) => {
                    let (x, y) = st.as_ref().map(|s| s.stick(left)).unwrap_or((0.0, 0.0));
                    let b = if left { Btn::L3 } else { Btn::R3 };
                    let a = amt[b.idx()];
                    // ball joint ~0.16 behind the cap: tilt up to ~24 degrees, L3/R3 pushes the whole stick in
                    anim = rot_y(x * 0.42) * rot_x(y * 0.42) * Mat4::from_translation(vec3(0.0, 0.0, -0.018 * a));
                    glow = a;
                    if p.highlight == Some(b) && a < 0.5 { glow = glow.max(0.35 + pulse * 0.3); }
                }
                Group::Trigger(left) => {
                    let b = if left { Btn::L2 } else { Btn::R2 };
                    let a = amt[b.idx()];
                    // swings about its hinge at the top-front edge; tip travels toward the grip
                    // Switch Pro ZL/ZR have a short travel
                    anim = rot_x(-a * if p.kind.switch() { 0.16 } else { 0.34 });
                    // Xbox impulse trigger motor running: the trigger buzzes
                    let imp = if left { p.out.imp_l } else { p.out.imp_r } as f32 / 255.0;
                    if imp > 0.01 { anim = anim * rot_x((p.time * 90.0).sin() * 0.025 * imp); }
                    glow = (a * 0.25).max(imp * 0.6);
                    if p.highlight == Some(b) && a < 0.3 { glow = glow.max(0.3 + pulse * 0.25); }
                }
                Group::Bumper(left) => {
                    let b = if left { Btn::L1 } else { Btn::R1 };
                    let a = amt[b.idx()];
                    anim = Mat4::from_translation(vec3(0.0, -0.012 * a, 0.0)) * rot_x(0.06 * a);
                    glow = a;
                    if p.highlight == Some(b) && a < 0.5 { glow = glow.max(0.35 + pulse * 0.3); }
                }
                Group::TouchDot(t) => {
                    match st.as_ref().map(|s| s.touches[t]) {
                        Some(tp) if tp.active => {
                            let v = (tp.y as f32 / (p.kind.touch_h() - 1.0)).min(1.0);
                            let u = (tp.x as f32 / (TOUCH_W - 1.0)).min(1.0);
                            // the pad is a trapezoid, narrower at the bottom, and bows forward in the middle
                            let half = (tb.max.x - tb.min.x) * 0.5 * (0.95 - 0.12 * v);
                            let y = tb.max.y - 0.3 - v * (tb.max.y - tb.min.y - 0.6);
                            let z = tb.max.z + 0.04 - 0.009 * 8.0 * amt[Btn::Touchpad.idx()];
                            pre = translate((u * 2.0 - 1.0) * half, y, z);
                        }
                        _ => show = false,
                    }
                }
                Group::Lightbar => { part.gm.material.emissive = lightbar; }
                Group::PlayerLed(n) => {
                    let on = (p.out.player_leds >> n) & 1 == 1;
                    part.gm.material.emissive = if !on { Srgba::BLACK } else if p.kind.switch() { Srgba::new_opaque(60, 255, 90) } else { Srgba::new_opaque(led_b, led_b, led_b) };
                    // Switch Pro: unlit lights stay visible as dark windows so all four read on the model
                    show = on || p.kind.switch();
                    if !on && p.kind.switch() { part.gm.material.emissive = Srgba::new_opaque(28, 30, 32); }
                }
                Group::HomeRing => {
                    let l = p.out.home_led.min(15) as f32 / 15.0;
                    part.gm.material.emissive = Srgba::new_opaque((90.0 * l) as u8, (170.0 * l) as u8, (255.0 * l) as u8);
                    show = l > 0.0;
                }
                Group::MuteLed => {
                    let pressed = amt[Btn::Mute.idx()];
                    anim = Mat4::from_translation(vec3(0.0, 0.0, -0.012 * pressed));
                    part.gm.material.emissive = if mute_on { Srgba::new_opaque(255, 90, 20) } else {
                        let g = (pressed * 255.0) as u8; Srgba::new_opaque((ACCENT[0] * g as f32) as u8, (ACCENT[1] * g as f32) as u8, (ACCENT[2] * g as f32) as u8)
                    };
                    if p.highlight == Some(Btn::Mute) && pressed < 0.5 && !mute_on {
                        let g = (60.0 + pulse * 110.0) as u8; part.gm.material.emissive = Srgba::new_opaque(g / 4, g, g);
                    }
                }
                Group::Mic(n) => {
                    let l = (p.mic_levels[n] * 4.0).min(1.0);
                    part.gm.material.emissive = Srgba::new_opaque((40.0 * l) as u8, (255.0 * l) as u8, (120.0 * l) as u8);
                    show = l > 0.02;
                }
                Group::Speaker => {
                    let l = (p.speaker_level * 3.0).min(1.0);
                    part.gm.material.emissive = Srgba::new_opaque((50.0 * l) as u8, (200.0 * l) as u8, (255.0 * l) as u8);
                    show = l > 0.02;
                }
                Group::Haptic(n) => {
                    let l = p.haptic_levels[n].min(1.0);
                    part.gm.material.emissive = Srgba::new_opaque((255.0 * l) as u8, (150.0 * l) as u8, (40.0 * l) as u8);
                    show = l > 0.02;
                }
            }
            if part.highlight {
                let g = glow.clamp(0.0, 1.0);
                part.gm.material.emissive = Srgba::new_opaque(
                    (ACCENT[0] * 255.0 * g * 0.5) as u8,
                    (ACCENT[1] * 255.0 * g * 0.5) as u8,
                    (ACCENT[2] * 255.0 * g * 0.5) as u8,
                );
            }
            let _ = part.overlay;
            part.gm.set_transformation(root * pre * part.local * anim);
            if show { visible.push(i); }
        }
        let lights: Vec<&dyn Light> = std::iter::once(&self.ambient as &dyn Light)
            .chain(self.lights.iter().map(|l| l as &dyn Light))
            .collect();
        let (w, h) = (viewport.width.max(1), viewport.height.max(1));
        if self.post.as_ref().map(|p| p.w != w || p.h != h).unwrap_or(true) {
            self.post = Some(Post::new(&self.ctx, w, h, self.msaa_samples));
        }
        let post = self.post.as_ref().unwrap();
        // 1) main pass: 4x MSAA offscreen with proper depth, transparent background
        let local_cam = Camera::new_perspective(Viewport::new_at_origo(w, h), self.cam_pos, self.cam_target, vec3(0.0, 1.0, 0.0), degrees(30.0), 0.5, 200.0);
        let objs: Vec<&Gm<Mesh, PhysicalMaterial>> = visible.iter().map(|&i| &self.parts[i].gm).collect();
        post.msaa.clear(ClearState::color_and_depth(0.0, 0.0, 0.0, 0.0, 1.0));
        post.msaa.render(&local_cam, objs, &lights);
        post.msaa.resolve_color_to(&post.color.as_color_target(None));
        // 2) glow pass: emissive parts in colour, everything else black (for occlusion), half resolution
        let (gw, gh) = (post.glow.width(), post.glow.height());
        let glow_cam = Camera::new_perspective(Viewport::new_at_origo(gw, gh), self.cam_pos, self.cam_target, vec3(0.0, 1.0, 0.0), degrees(30.0), 0.5, 200.0);
        let gt = RenderTarget::new(post.glow.as_color_target(None), post.glow_depth.as_depth_target());
        gt.clear(ClearState::color_and_depth(0.0, 0.0, 0.0, 1.0, 1.0));
        for &i in &visible {
            let part = &self.parts[i];
            let e = part.gm.material.emissive;
            let glowing = part.glows && e.r as u32 + e.g as u32 + e.b as u32 > 30;
            let mat = ColorMaterial { color: if glowing { e } else { Srgba::BLACK }, ..Default::default() };
            gt.render_with_material(&mat, &glow_cam, std::iter::once(&part.gm.geometry), &[]);
        }
        // 3) blur glow at quarter resolution
        let (bw, bh) = (post.blur_a.width(), post.blur_a.height());
        let blur_cam = Camera::new_perspective(Viewport::new_at_origo(bw, bh), self.cam_pos, self.cam_target, vec3(0.0, 1.0, 0.0), degrees(30.0), 0.5, 200.0);
        post.blur_a.as_color_target(None).apply_screen_effect(&GlowEffect { mode: 3, dir: vec2(0.0, 0.0), gain: 1.0 }, &blur_cam, &[], Some(ColorTexture::Single(&post.glow)), None);
        for k in 0..3 {
            let s = 1.0 + k as f32;
            post.blur_b.as_color_target(None).apply_screen_effect(&GlowEffect { mode: 1, dir: vec2(s / bw as f32, 0.0), gain: 1.0 }, &blur_cam, &[], Some(ColorTexture::Single(&post.blur_a)), None);
            post.blur_a.as_color_target(None).apply_screen_effect(&GlowEffect { mode: 1, dir: vec2(0.0, s / bh as f32), gain: 1.0 }, &blur_cam, &[], Some(ColorTexture::Single(&post.blur_b)), None);
        }
        // 4) composite onto the egui frame: premultiplied colour, then additive glow
        target.apply_screen_effect_partially(scissor, &GlowEffect { mode: 0, dir: vec2(0.0, 0.0), gain: 1.0 }, &camera, &[], Some(ColorTexture::Single(&post.color)), None);
        target.apply_screen_effect_partially(scissor, &GlowEffect { mode: 2, dir: vec2(0.0, 0.0), gain: 1.5 }, &camera, &[], Some(ColorTexture::Single(&post.blur_a)), None);
    }
}
