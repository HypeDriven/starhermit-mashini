use crate::physics::{
    Bucket, CLEATS, Car, LIFT_FLIGHT_HEIGHT, LIFT_INSET, LIFT_PULLEY_RADIUS, LIFT_SPEED, Segment,
    Surface, World, cleat,
};
use starhermit_guest::{Handle as H, Transform, json::Json, new, read_file};
use std::collections::HashMap;
pub fn href(h: H) -> String {
    format!(r#"{{"$h":{}}}"#, h.0)
}
pub fn group(parent: H) -> H {
    let h = new("Group", "");
    parent.add(h);
    h
}
pub fn mat(color: u32, metal: f32, rough: f32) -> H {
    if crate::dev::on("unlit") {
        return new(
            "MeshBasicMaterial",
            &format!(r#"[{{"color":{color},"side":"double"}}]"#),
        );
    }
    // Without environment lighting a metal has little to reflect: lite renders it as paint
    // (metalness exactly 0 keeps the engine's standard program, never the physical one).
    let metal = if crate::quality::lite() {
        0.
    } else {
        metal
    };
    crate::dev::lit(&format!(
        r#"[{{"color":{color},"roughness":{rough},"metalness":{metal},"side":"double"}}]"#
    ))
}
pub fn mesh(parent: H, geo: H, material: H) -> H {
    let m = new("Mesh", &Json::args().handle(geo).handle(material).finish());
    parent.add(m);
    m.set("castShadow", "true");
    m.set("receiveShadow", "true");
    m
}
/// Material arguments (`[{...}]`, flat values) without the given keys.
fn without(args: &str, keys: &[&str]) -> String {
    let inner = args.trim_start_matches("[{").trim_end_matches("}]");
    let kept: Vec<&str> = inner
        .split(',')
        .filter(|kv| !keys.iter().any(|k| kv.starts_with(&format!(r#""{k}":"#))))
        .collect();
    format!("[{{{}}}]", kept.join(","))
}
const PHYSICAL_ONLY: [&str; 7] = [
    "clearcoat",
    "clearcoatRoughness",
    "ior",
    "thickness",
    "attenuationColor",
    "attenuationDistance",
    "transmission",
];
/// A physical finish; standard without the physical-only keys in lite or with the dev
/// `token`, basic with `unlit`.
fn finish(args: &str, token: &str) -> H {
    if crate::dev::on("unlit") {
        let mut keys = PHYSICAL_ONLY.to_vec();
        keys.extend(["roughness", "metalness"]);
        return new("MeshBasicMaterial", &without(args, &keys));
    }
    if crate::quality::lite() {
        let mut keys = PHYSICAL_ONLY.to_vec();
        keys.push("metalness");
        if crate::dev::on("opaque") {
            // Overdraw A/B: glass is also single-sided.
            keys.push("side");
        }
        return crate::dev::lit(&without(args, &keys));
    }
    if crate::dev::on(token) {
        return crate::dev::lit(&without(args, &PHYSICAL_ONLY));
    }
    new("MeshPhysicalMaterial", args)
}
fn geom(pos: &[f32], ix: &[u16]) -> H {
    let g = new("BufferGeometry", "");
    g.set_attribute("position", 3, pos, false);
    g.set_index(ix);
    g.call("computeVertexNormals", "");
    g
}
const SKY_WARMUP: u32 = 8;
/// A flywheel spoke's size.
const SPOKE: [f32; 3] = [0.54, 0.024, 0.074];
/// A rotation about y (three.js `rotation.y`), as a quaternion.
fn yaw(angle: f32) -> [f32; 4] {
    [0., (angle * 0.5).sin(), 0., (angle * 0.5).cos()]
}
/// A rotation about z (three.js `rotation.z`), as a quaternion.
fn roll(angle: f32) -> [f32; 4] {
    [0., 0., (angle * 0.5).sin(), (angle * 0.5).cos()]
}
const PAINT: [u32; 5] = [0xc43b26, 0x1e847f, 0xf3ba47, 0x668ac1, 0xaa5880];
pub const NAMES: [&str; 6] = [
    "Sprint GT",
    "Vista Wagon",
    "Orchard Pickup",
    "Spoke Bike",
    "Trail ATV",
    "Hen Hauler",
];
/// Sticker names, in `Car::sticker` order.
pub const STICKER_NAMES: [&str; 5] = ["None", "Stripes", "Star", "Checks", "Flames"];
/// Where a hood sticker sits per model: centre x, surface y, half length, half width.
const HOOD: [[f32; 4]; 6] = [
    [0.93, 0.655, 0.3, 0.3],
    [0.98, 0.70, 0.28, 0.3],
    [0.95, 0.65, 0.26, 0.3],
    [0.15, 0.785, 0.26, 0.11],
    [0.15, 0.855, 0.4, 0.28],
    [-0.1, 1.09, 0.4, 0.3],
];
/// Where the rider sits per model: x and the height of the perch.
const PERCH: [[f32; 2]; 6] = [
    [-0.1, 1.09],
    [-0.2, 1.33],
    [0.27, 1.14],
    [-0.3, 0.77],
    [-0.15, 0.97],
    [-0.45, 1.0],
];
/// Tail x and height of the spoiler per model.
const TAIL: [[f32; 2]; 6] = [
    [-1.3, 0.8],
    [-1.38, 0.9],
    [-1.3, 0.85],
    [-1.05, 0.78],
    [-0.95, 0.85],
    [-1.3, 1.05],
];
pub struct Model {
    pub root: H,
    nodes: [H; 8],
    groups: Vec<H>,
    finish: H,
    model: u8,
    /// Wheel radius scale (the model's, times the big-wheel part).
    wheel_scale: f32,
    /// Phase of the rider's wave, advanced by `Model::wave`.
    shake: std::cell::Cell<f32>,
    /// The rider's waving arm and the point it pivots on.
    arm: Option<(H, [f32; 3])>,
    /// Clip-on and sticker meshes with their geometry and materials, disposed with the model.
    extras: Vec<H>,
    owned: Vec<H>,
}
fn sticker_shape(kind: u8, [hx, hy, l, w]: [f32; 4]) -> Option<(Vec<f32>, Vec<u16>)> {
    let mut pos = vec![];
    let mut ix = vec![];
    let mut quad = |x0: f32, x1: f32, z0: f32, z1: f32| {
        let b = (pos.len() / 3) as u16;
        for (x, z) in [(x0, z0), (x1, z0), (x1, z1), (x0, z1)] {
            pos.extend([hx + x, hy, z]);
        }
        ix.extend([b, b + 2, b + 1, b, b + 3, b + 2]);
    };
    match kind {
        1 => {
            quad(-l, l, -w * 0.38, -w * 0.12);
            quad(-l, l, w * 0.12, w * 0.38);
        }
        3 => {
            let (cw, cl) = (w * 0.5, l * 0.5);
            for i in 0..4 {
                for j in 0..2 {
                    if (i + j) % 2 == 0 {
                        let (x, z) = (-l + cl * i as f32, -w + cw * j as f32);
                        quad(x, x + cl, z, z + cw);
                    }
                }
            }
        }
        _ => {}
    }
    let mut tri = |pts: [(f32, f32); 3]| {
        let b = (pos.len() / 3) as u16;
        for (x, z) in pts {
            pos.extend([hx + x, hy, z]);
        }
        ix.extend([b, b + 2, b + 1]);
    };
    match kind {
        2 => {
            let r = w.min(l) * 0.95;
            let pt = |k: usize| {
                let a = std::f32::consts::TAU * k as f32 / 10.;
                let rad = if k % 2 == 0 { r } else { r * 0.42 };
                (rad * a.cos(), rad * a.sin())
            };
            for k in 0..10 {
                tri([(0., 0.), pt(k), pt(k + 1)]);
            }
        }
        4 => {
            for (z, len) in [(-w * 0.55, 0.7), (0., 1.), (w * 0.55, 0.7)] {
                tri([(-l, z - w * 0.28), (-l, z + w * 0.28), (-l + 2. * l * len, z)]);
            }
        }
        _ => {}
    }
    (!ix.is_empty()).then_some((pos, ix))
}
fn load_water(level: u32) -> Option<crate::water::Waves> {
    let tier = if level < 3 {
        0
    } else if level < 7 {
        1
    } else {
        2
    };
    let path = format!("assets/bucket-{tier}.wabc");
    let result = read_file(&path)
        .ok_or_else(|| format!("Missing {path}"))
        .and_then(crate::water::Waves::open);
    match result {
        Ok(w) => Some(w),
        Err(e) => {
            starhermit_guest::log(starhermit_guest::Level::Error, &e);
            None
        }
    }
}
// The water climbs slightly where it meets the bucket wall.
fn meniscus(positions: &mut [f32]) {
    for p in positions.chunks_exact_mut(3) {
        let rim = ((p[0] * p[0] + p[2] * p[2] - 0.80) / 0.20).clamp(0., 1.);
        p[1] += 0.055 * rim * rim;
    }
}
struct WaterSurface {
    geometry: H,
    positions: Vec<f32>,
    stamp: Vec<(u32, usize)>,
}
pub struct Studio {
    pub world: H,
    pub track: H,
    pub camera: H,
    sky: H,
    /// The weather, its volumetric clouds and their update arguments (none in lite).
    clouds: Option<(H, H, String)>,
    pub car_assets: HashMap<(u8, u32), Vec<(usize, usize, H)>>,
    pub mats: Vec<H>,
    cube: H,
    cylinder: H,
    water: H,
    glass: H,
    rim_glass: H,
    bucket_optics: Vec<H>,
    water_side: H,
    open_cylinder: H,
    basin: H,
    bubble_finish: H,
    bubble_nodes: Vec<H>,
    visible_bubbles: usize,
    floor_ring: H,
    bead: H,
    bead_finish: H,
    spray: Vec<H>,
    visible_drops: usize,
    bucket_group: H,
    bucket_nodes: Vec<H>,
    water_source: Option<crate::water::Waves>,
    surfaces: Vec<WaterSurface>,
    wood: H,
    green: H,
    red: H,
    ivory: H,
    shadow: H,
    brass: H,
    rail: H,
    grass: H,
    sand: H,
    rinse: H,
    flame: H,
    steel: H,
    track_geo: Vec<H>,
    track_nodes: Vec<H>,
    /// While the track is built: its fixed meshes (nothing moves, hides, re-materials or picks
    /// them), with their material and the geometry the mesh owns, if any.
    still: Vec<(H, H, Option<H>)>,
    pub level: u32,
    /// Lift pusher bars: their segment, index and fixed heading.
    flights: Vec<(H, Segment, usize, [f32; 4])>,
    pulleys: Vec<(H, [f32; 3])>,
    /// Flywheel spokes: side, motor, position and spin angle.
    flywheels: Vec<(H, f32, usize, [f32; 3], f32)>,
    /// Roller drums: motor and spin angle.
    drums: Vec<(H, usize, f32)>,
    levers: Vec<(H, Segment, [f32; 3])>,
    /// This frame's object transforms, sent to the engine in one call by `flush`.
    batch: Vec<Transform>,
    /// Sky updates left while the sky is off (lite): it needs a few to settle hidden.
    sky_warmup: u32,
    pub socket: H,
    /// Teleport sparkles: engine particles, depth-tested against the scene.
    pub portal_fx: H,
    sun: H,

    pub stage: H,

    pub center: [f32; 3],
    pub radius: f32,
}
impl Studio {
    pub fn new(level: u32) -> Self {
        crate::quality::set_level(level);
        let lite = crate::quality::lite();
        let world = group(H::SCENE);
        let camera = new("PerspectiveCamera", "[37,1,0.05,400]");
        H::RENDERER.set_handle("camera", camera);
        H::SCENE.set_handle("background", new("Color", "[15720927]"));
        H::RENDERER.set(
            "shadowMap.enabled",
            if level >= 2 { "true" } else { "false" },
        );
        // Khronos PBR Neutral keeps the toys' paint and track colours true to their base
        // colours, where ACES Filmic shifted saturated reds and oranges and flattened them.
        H::RENDERER.set_f64("toneMapping", 7.);
        H::RENDERER.set_f64("toneMappingExposure", 0.92);
        H::SCENE.set_f64("environmentIntensity", 0.38);
        if !lite && !crate::dev::on("nograde") {
            H::RENDERER.set("grade",r#"{"space":"display","contrastCurve":"s","contrast":0.12,"saturation":0.98,"vignette":{"amount":0.19,"inner":0.4,"outer":0.96,"scale":[1,1]}}"#);
        }
        let sun = new("DirectionalLight", "[16770007,2.0]");
        sun.set_position(-13., 24., 12.);
        H::SCENE.add(sun);
        sun.set("castShadow", if level > 0 { "true" } else { "false" });
        // The engine's cascaded shadow maps follow the view, so buckets and pieces anywhere on
        // the tabletop are covered (a fixed box round the origin left far buckets at its edge).
        sun.set(
            "shadow.cascades",
            r#"{"count":3,"maxDistance":140,"splitLambda":0.6,"cached":true}"#,
        );
        sun.set_f64("shadow.bias", -0.0012);
        sun.set_f64("shadow.normalBias", 0.038);
        let sz = if level < 4 {
            512
        } else if level < 8 {
            1024
        } else {
            2048
        };
        sun.call("shadow.mapSize.set", &format!("[{sz},{sz}]"));
        // Lite has no environment lighting: a brighter sky light keeps the shade side readable.
        H::SCENE.add(new(
            "HemisphereLight",
            if lite {
                "[16774372,11245434,1.2]"
            } else {
                "[16774372,11245434,0.81]"
            },
        ));
        if !lite && !crate::dev::on("noenv") {
            let room = new("RoomEnvironment", &format!("[{}]", href(H::RENDERER)));
            let pm = new("PMREMGenerator", &format!("[{}]", href(H::RENDERER)));
            let target = pm.call_handle("fromScene", &format!("[{},0.04]", href(room)));
            H::SCENE.set_handle("environment", target.get_handle("texture"));
        }
        let sky = starhermit_guest::module_new(
            "starhermit:sky",
            "SkyAtmosphere",
            r#"[{"day":172,"hours":10,"intensity":9,"environment":false,"moon":false,"milkyWay":false,"turbidity":0.78}]"#,
        );
        H::SCENE.add(sky);
        let clouds = (!lite && !crate::dev::on("noclouds")).then(|| {
            let weather = starhermit_guest::module_new(
                "starhermit:weather",
                "WeatherState",
                r#"[{"coverage":0.37,"cloudType":0.98,"base":650,"thickness":1800,"density":1.12,"cirrus":0.04,"windSpeed":5}]"#,
            );
            let clouds = starhermit_guest::module_new(
                "starhermit:weather",
                "VolumetricClouds",
                &format!(r#"[{},"full"]"#, href(sky)),
            );
            // The fair-weather parameters stay fixed while WeatherState advances their wind offset.
            let inputs = Json::args()
                .handle(weather)
                .handle(weather.get_handle("current"))
                .handle(camera)
                .v4(0., 1., 0., 0.)
                .finish();
            (weather, clouds, inputs)
        });
        let mut mats = vec![];
        for (color, m, r) in [
            (0xcc503e, 0.65, 0.22),
            (0x292b2c, 0.04, 0.78),
            (0x58473e, 0., 0.7),
            (0xa5ced4, 0.12, 0.13),
            (0xcdcfc6, 0.95, 0.21),
            (0xb36f41, 0., 0.67),
            (0xe8d9ac, 0.12, 0.42),
            (0xffedbb, 0.35, 0.16),
            (0xad1815, 0.3, 0.18),
        ] {
            mats.push(mat(color, m, r))
        }
        if !crate::dev::on("opaque") {
            mats[3].set("transparent", "true");
            mats[3].set_f64("opacity", 0.40);
            mats[3].set("depthWrite", "false");
        }
        let wood = mat(0xf4dbba, 0., 0.49);
        let tex = new("TextureLoader", "")
            .call_handle("load", &format!(r#"["assets/maple-{}.jpg"]"#, level));
        tex.set("colorSpace", r#""srgb""#);
        tex.set("wrapS", r#""repeat""#);
        tex.set("wrapT", r#""repeat""#);
        tex.call("repeat.set", "[3,3]");
        wood.set_handle("map", tex);
        let s = Self {
            world,
            track: group(world),
            camera,
            sky,
            clouds,
            car_assets: HashMap::new(),
            mats,
            cube: new("BoxGeometry", "[1,1,1]"),
            cylinder: new("CylinderGeometry", &format!("[1,1,1,{}]", 12 + level * 4)),
            // Lite water is tinted: without the environment's reflections the clear finish reads as haze.
            water: if lite {
                finish(
                    r#"[{"color":7321800,"metalness":0,"roughness":0.12,"transparent":true,"opacity":0.42,"depthWrite":false}]"#,
                    "lite",
                )
            } else {
                finish(
                    r#"[{"color":15728124,"metalness":0,"roughness":0.055,"ior":1.333,"thickness":0.85,"attenuationColor":10346714,"attenuationDistance":3.8}]"#,
                    "lite",
                )
            },
            bucket_optics: vec![],
            rim_glass: if lite || crate::dev::on("norim") || crate::dev::on("unlit") {
                H::NONE
            } else {
                new(
                    "ShaderMaterial",
                    &Json::args()
                        .object()
                        .key("fragmentShader")
                        .str(include_str!("glass_rim.wgsl"))
                        .key("transparent")
                        .bool(true)
                        .key("depthWrite")
                        .bool(false)
                        .end()
                        .finish(),
                )
            },
            glass: finish(
                r#"[{"color":13823985,"roughness":0.075,"metalness":0.04,"ior":1.52,"clearcoat":1,"transparent":true,"opacity":0.20,"side":"double","depthWrite":false}]"#,
                "noglass",
            ),
            water_side: if crate::dev::on("unlit") {
                new(
                    "MeshBasicMaterial",
                    r#"[{"color":5297120,"transparent":true,"opacity":0.14,"side":"double","depthWrite":false}]"#,
                )
            } else {
                new(
                    "MeshStandardMaterial",
                    r#"[{"color":5297120,"roughness":0.17,"transparent":true,"opacity":0.14,"side":"double","depthWrite":false}]"#,
                )
            },
            open_cylinder: new("CylinderGeometry", "[1,1,1,48,1,true]"),
            // The lite basin is opaque: the water above it is the bucket's one translucent layer.
            basin: if lite {
                finish(r#"[{"color":10870472,"roughness":0.1}]"#, "lite")
            } else {
                finish(
                    r#"[{"color":10870472,"roughness":0.1,"clearcoat":1,"transparent":true,"opacity":0.55,"depthWrite":false}]"#,
                    "noglass",
                )
            },
            bubble_finish: finish(
                r#"[{"color":14482424,"roughness":0.045,"metalness":0.30,"clearcoat":1}]"#,
                "lite",
            ),
            bubble_nodes: vec![],
            visible_bubbles: 0,
            floor_ring: new("TorusGeometry", "[1,0.012,6,64]"),
            bead: new("SphereGeometry", "[1,8,6]"),
            bead_finish: finish(
                r#"[{"color":12840429,"roughness":0.06,"ior":1.333,"transparent":true,"opacity":0.72,"depthWrite":false}]"#,
                "lite",
            ),
            spray: vec![],
            visible_drops: 0,
            bucket_group: group(world),
            bucket_nodes: vec![],
            water_source: load_water(level),
            surfaces: vec![],
            wood,
            green: mat(0x396a5a, 0.03, 0.58),
            red: mat(0xd84c38, 0.16, 0.36),
            ivory: mat(0xffeac0, 0.05, 0.42),
            shadow: mat(0x284841, 0.06, 0.57),
            brass: mat(0xd9a35f, 0.74, 0.29),
            rail: mat(0xf49641, 0.19, 0.33),
            grass: mat(0x537e39, 0., 1.),
            sand: mat(0xd9ac64, 0., 0.94),
            rinse: mat(0x4aa8d8, 0.1, 0.2),
            flame: mat(0xff7a1a, 0., 0.8),
            steel: mat(0x6c747a, 0.8, 0.35),
            level,
            track_geo: vec![],
            track_nodes: vec![],
            still: vec![],
            flights: vec![],
            pulleys: vec![],
            flywheels: vec![],
            drums: vec![],
            levers: vec![],
            batch: vec![],
            sky_warmup: SKY_WARMUP,
            socket: H::NONE,
            portal_fx: if crate::quality::lite() && !crate::dev::on("sparkle") {
                H::NONE
            } else {
                let sparkle = new(
                    "PointsMaterial",
                    r#"[{"size":0.42,"sizeAttenuation":true,"transparent":true,"depthWrite":false,"blending":2}]"#,
                );
                let fx = new(
                    "ParticleEmitter",
                    &format!(
                        r#"[{{"material":{},"capacity":768,"rate":0,"space":"world","shape":"ring","extent":[1.5,0,1.5],"velocityMode":"radial","speed":[1.2,3.2],"gravity":[0,4.5,0],"drag":1.6,"life":[0.6,1.0],"size":[1,0.7,0],"opacity":[1,0.8,0],"color":16777215}}]"#,
                        href(sparkle)
                    ),
                );
                sparkle.release();
                H::SCENE.add(fx);
                fx
            },
            sun,

            stage: group(H::SCENE),

            center: [0.; 3],
            radius: 12.,
        };
        s.optics();
        s.scenery();
        s
    }
    fn shape(&self, p: H, g: H, m: H, xyz: [f32; 3], scale: [f32; 3]) -> H {
        let h = mesh(p, g, m);
        h.set_trs(xyz, [0., 0., 0., 1.], scale);
        h
    }
    /// A stunt arch over a straight piece: a hoop, a flame arch or a photo gantry.
    fn arch(&mut self, r: &Segment) {
        let m = r.at(0.5);
        let at = |side: f32, y: f32| {
            [
                m.x - m.a.sin() * side,
                m.y + y,
                m.z + m.a.cos() * side,
            ]
        };
        let (steel, brass, shadow, ivory) =
            (self.steel, self.brass, self.shadow, self.ivory);
        let post_material = if r.arch == crate::physics::FLAME { self.brass } else { self.steel };
        for side in [-1.18, 1.18] {
            let h = self.shape(self.track, self.cylinder, post_material, at(side, 0.8), [0.09, 1.6, 0.09]);
            self.still(h, post_material, None);
        }
        let beam = |this: &mut Self, material: H, y: f32, size: [f32; 3], side: f32| {
            let h = this.shape(this.track, this.cube, material, at(side, y), size);
            h.set_trs(at(side, y), yaw(-m.a), size);
            this.still(h, material, None);
        };
        match r.arch {
            crate::physics::HOOP => {
                let ring = new("TorusGeometry", "[1,0.07,10,32]");
                self.track_geo.push(ring);
                let h = mesh(self.track, ring, self.red);
                h.set_trs(at(0., 0.95), yaw(std::f32::consts::FRAC_PI_2 - m.a), [0.95, 0.95, 1.]);
                self.still(h, self.red, Some(ring));
                beam(self, steel, 1.62, [0.12, 0.12, 2.5], 0.);
            }
            crate::physics::FLAME => {
                beam(self, brass, 1.62, [0.2, 0.14, 2.6], 0.);
                for side in [-1.18, 1.18] {
                    let cone = new("CylinderGeometry", "[0.01,1,1,10]");
                    self.track_geo.push(cone);
                    let h = mesh(self.track, cone, self.flame);
                    h.set_trs(at(side, 1.95), [0., 0., 0., 1.], [0.2, 0.7, 0.2]);
                    self.still(h, self.flame, Some(cone));
                    let flame = new("CylinderGeometry", "[0.01,1,1,10]");
                    self.track_geo.push(flame);
                    let h = mesh(self.track, flame, self.flame);
                    h.set_trs(at(side * 0.5, 1.9), [0., 0., 0., 1.], [0.16, 0.5, 0.16]);
                    self.still(h, self.flame, Some(flame));
                }
            }
            _ => {
                beam(self, steel, 1.62, [0.2, 0.14, 2.6], 0.);
                // The camera on the beam, its lens facing down the lane, and a flash lamp.
                beam(self, shadow, 1.86, [0.42, 0.3, 0.34], 0.);
                beam(self, ivory, 1.95, [0.2, 0.08, 0.2], 0.55);
                let lens = self.shape(self.track, self.cylinder, self.steel, at(0., 1.86), [0.1, 0.5, 0.1]);
                lens.set_trs(at(0., 1.86), yaw(-m.a), [0.1, 0.5, 0.1]);
                self.still(lens, self.steel, None);
            }
        }
    }
    /// A fixed track mesh: lite merges it with the others of its material once the track is built.
    fn still(&mut self, h: H, material: H, owned: Option<H>) {
        self.still.push((h, material, owned));
    }
    /// Lite: the fixed track meshes become one mesh per material, their world transforms baked
    /// in (the track is rebuilt and merged again whenever an edit commits). Saves draw calls on
    /// weak GPUs. Other levels, and `nomerge`, keep them as they are.
    fn settle(&mut self) {
        let parts = std::mem::take(&mut self.still);
        if !crate::quality::lite() || crate::dev::on("nomerge") || parts.is_empty() {
            self.track_nodes.extend(parts.iter().map(|p| p.0));
            return;
        }
        self.track.call("updateMatrixWorld", "[true]");
        let mut materials: Vec<(H, Vec<usize>)> = vec![];
        for (i, &(_, m, _)) in parts.iter().enumerate() {
            match materials.iter_mut().find(|(k, _)| *k == m) {
                Some((_, list)) => list.push(i),
                None => materials.push((m, vec![i])),
            }
        }
        let mut merged = 0;
        for (material, list) in &materials {
            // Same attributes for all: the built-in shapes are indexed and carry uvs, the track's
            // own geometries do not (the textured wood parts are all built-in shapes).
            let drop_uv = list.iter().any(|&i| parts[i].2.is_some());
            let geometries: Vec<H> = list
                .iter()
                .map(|&i| {
                    let h = parts[i].0;
                    let g = h.call_handle("geometry.toNonIndexed", "");
                    if drop_uv {
                        g.call("deleteAttribute", r#"["uv"]"#);
                    }
                    let world = h.get_handle("matrixWorld");
                    g.call("applyMatrix4", &Json::args().handle(world).finish());
                    world.release();
                    g
                })
                .collect();
            let args = geometries
                .iter()
                .fold(Json::args().array(), |l, &g| l.handle(g));
            let out = starhermit_guest::module_call("starhermit:scene", "mergeGeometries", &args.finish())
                .handle();
            for g in geometries {
                g.call("dispose", "");
                g.release();
            }
            if out == H::NONE {
                starhermit_guest::log(
                    starhermit_guest::Level::Warn,
                    &format!("track: material {} not merged", material.0),
                );
                self.track_nodes.extend(list.iter().map(|&i| parts[i].0));
                continue;
            }
            self.track_geo.push(out);
            self.track_nodes.push(mesh(self.track, out, *material));
            merged += 1;
            for &i in list {
                let (h, _, owned) = parts[i];
                if let Some(g) = owned {
                    self.track_geo.retain(|&x| x != g);
                    g.call("dispose", "");
                    g.release();
                }
                h.call("removeFromParent", "");
                h.release();
            }
        }
        starhermit_guest::log(
            starhermit_guest::Level::Debug,
            &format!("track: {} meshes merged into {merged}", parts.len()),
        );
    }
    fn scenery(&self) {
        self.shape(
            self.world,
            self.cube,
            self.wood,
            [0., -0.7, 0.],
            [500., 1.4, 500.],
        );
        self.shape(
            self.stage,
            self.cube,
            self.wood,
            [0., -0.55, 0.],
            [160., 0.18, 160.],
        );
        self.shape(
            self.stage,
            self.cylinder,
            self.shadow,
            [0., -0.26, 0.],
            [3.8, 0.40, 3.8],
        );
        self.shape(
            self.stage,
            self.cylinder,
            self.brass,
            [0., -0.062, 0.],
            [3.78, 0.025, 3.78],
        );
        self.shape(
            self.stage,
            self.cylinder,
            self.wood,
            [0., -0.038, 0.],
            [3.75, 0.048, 3.75],
        );
        self.stage.set_visible(false);
    }
    // The engine's water shading (starhermit:water WaterMaterial): refraction of the scene
    // behind through renderer.sceneColor/sceneDepth, Beer–Lambert absorption, Fresnel sky
    // reflection and the sun's glint. The baked bucket waves supply the surface itself.
    fn engine_water(&self) -> H {
        let material = starhermit_guest::module_new(
            "starhermit:water",
            "WaterMaterial",
            r#"[{"ripples":false,"roughness":0.03,"absorption":[0.10,0.040,0.021],"scattering":[0.010,0.030,0.032],"skyZenith":10466493,"skyHorizon":13220771}]"#,
        );
        let sun = new("Vector3", "[-13,24,12]");
        sun.call("normalize", "");
        material.call("setSun", &format!("[{}]", href(sun)));
        sun.release();
        material
    }
    pub fn buckets(&mut self, items: &[Bucket]) {
        self.world.remove(self.bucket_group);
        for h in self.bucket_nodes.drain(..) {
            h.release()
        }
        self.bucket_group.release();
        self.bucket_group = group(self.world);
        for surface in self.surfaces.drain(..) {
            surface.geometry.call("dispose", "");
            surface.geometry.release();
        }
        for material in self.bucket_optics.drain(..) {
            material.call("dispose", "");
            material.release();
        }
        let screen_effects = H::RENDERER.get("capabilities.screenEffects");
        // 1.57: false where the scene colour stays blank (e.g. a WebGL 2 fallback without float targets).
        let scene_color = H::RENDERER.get("capabilities.sceneColor");
        let refraction = screen_effects.as_str() == Some("full")
            && scene_color.as_bool() != Some(false)
            && !crate::quality::lite()
            && !crate::dev::on("nowaterfx")
            && !crate::dev::on("unlit");
        let walls = !crate::dev::on("nobuckets");
        let water = !crate::dev::on("nowater");
        // Lite water is the surface alone, without the second translucent layer down the sides.
        let sides = water && !crate::quality::lite();
        for b in items {
            let (top_water, side_water) = if refraction {
                let material = self.engine_water();
                self.bucket_optics.push(material);
                (material, material)
            } else {
                (self.water, self.water_side)
            };
            let count = 32;
            let mut vs = vec![];
            let mut ix = vec![];
            for i in 0..=count {
                let a = std::f32::consts::TAU * i as f32 / count as f32;
                for (j, (r, y)) in [
                    (b.radius + 0.055, 0.),
                    (b.radius + 0.055, b.rim()),
                    (b.radius - 0.055, b.rim()),
                    (b.radius - 0.055, 0.),
                ]
                .into_iter()
                .enumerate()
                {
                    vs.extend([b.x + r * a.sin(), y, b.z + r * a.cos()]);
                    if i < count {
                        let v = (4 * i + j) as u16;
                        let n = (4 * i + (j + 1) % 4) as u16;
                        ix.extend([v, n, v + 4, n, n + 4, v + 4]);
                    }
                }
            }
            let g = geom(&vs, &ix);
            if walls {
                let wall = mesh(self.bucket_group, g, self.glass);
                wall.set("castShadow", "false");
                wall.set_f64("renderOrder", 3.);
                self.bucket_nodes.push(wall);
            }
            if sides {
                let side = self.shape(
                    self.bucket_group,
                    self.open_cylinder,
                    side_water,
                    [b.x, b.surface() * 0.5, b.z],
                    [b.radius - 0.06, b.surface(), b.radius - 0.06],
                );
                side.set("castShadow", "false");
                side.set_f64("renderOrder", 2.);
                self.bucket_nodes.push(side);
            }
            g.release();
            if walls {
                let floor = self.shape(
                    self.bucket_group,
                    self.cylinder,
                    self.basin,
                    [b.x, 0.04, b.z],
                    [b.radius - 0.05, 0.07, b.radius - 0.05],
                );
                // The clear floor must not shadow the table under it, or a sunk car's shadow is lost.
                floor.set("castShadow", "false");
                self.bucket_nodes.push(floor);
                // The moulded ribs on the basin floor make refraction visible through still water.
                for (fraction, y) in [(0.52, 0.081), (0.88, 0.081), (1., b.rim()), (1., 0.09)] {
                    let r = b.radius * fraction;
                    let ring = self.shape(
                        self.bucket_group,
                        self.floor_ring,
                        if fraction == 1. && self.rim_glass != H::NONE {
                            self.rim_glass
                        } else if fraction == 1. {
                            self.glass
                        } else {
                            self.basin
                        },
                        [b.x, y, b.z],
                        [r, r, r],
                    );
                    ring.set("castShadow", "false");
                    if fraction == 1. {
                        ring.set_f64("renderOrder", 4.);
                    }
                    ring.set_f64("rotation.x", std::f64::consts::FRAC_PI_2);
                    self.bucket_nodes.push(ring);
                }
            }
            if !water {
                continue;
            }
            if let Some(w) = &self.water_source {
                let mut positions: Vec<f32> = w.positions.iter().flatten().copied().collect();
                meniscus(&mut positions);
                let geometry = geom(&positions, &w.indices);
                let h = self.shape(
                    self.bucket_group,
                    geometry,
                    top_water,
                    [b.x, b.surface(), b.z],
                    [b.radius - 0.055, 1., b.radius - 0.055],
                );
                h.set("castShadow", "false");
                self.bucket_nodes.push(h);
                self.surfaces.push(WaterSurface {
                    geometry,
                    positions,
                    stamp: vec![],
                });
            } else {
                self.bucket_nodes.push(self.shape(
                    self.bucket_group,
                    self.cylinder,
                    top_water,
                    [b.x, b.surface(), b.z],
                    [b.radius - 0.055, 0.02, b.radius - 0.055],
                ));
            }
        }
        self.water_motion(items);
    }
    pub fn water_motion(&mut self, items: &[Bucket]) {
        self.splash_drops(items);
        let mut used = 0;
        for b in items
            .iter()
            .flat_map(|bucket| &bucket.bubbles)
            .take(24 + self.level as usize * 12)
        {
            if used == self.bubble_nodes.len() {
                let node = mesh(self.world, self.bead, self.bubble_finish);
                node.set("castShadow", "false");
                self.bubble_nodes.push(node);
            }
            let node = self.bubble_nodes[used];
            let t = Transform::new(node, b.position, [0., 0., 0., 1.], [b.radius; 3]);
            self.batch.push(if used >= self.visible_bubbles {
                t.with_visible(true)
            } else {
                t
            });
            used += 1;
        }
        for node in self
            .bubble_nodes
            .iter()
            .take(self.visible_bubbles)
            .skip(used)
        {
            node.set_visible(false);
        }
        self.visible_bubbles = used;
        let Some(w) = &mut self.water_source else {
            return;
        };
        for (surface, b) in self.surfaces.iter_mut().zip(items) {
            let stamp = w.stamp(&b.impacts);
            if stamp == surface.stamp {
                continue;
            }
            surface.stamp = stamp;
            match w.compose(&b.impacts, &mut surface.positions) {
                Ok(()) => {
                    meniscus(&mut surface.positions);
                    surface
                        .geometry
                        .update_attribute("position", 3, &surface.positions, 0);
                    surface.geometry.call("computeVertexNormals", "");
                }
                Err(e) => starhermit_guest::log(starhermit_guest::Level::Error, &e),
            }
        }
    }
    fn splash_drops(&mut self, items: &[Bucket]) {
        let mut used = 0;
        'buckets: for b in items {
            for hit in b
                .impacts
                .iter()
                .filter(|h| h.age < 0.8 && h.strength > 0.48)
            {
                let count = 4 + self.level.min(8);
                for i in 0..count {
                    if used >= 128 {
                        break 'buckets;
                    }
                    // Each droplet has its own launch angle and speed, fixed for this impact.
                    let seed = hit
                        .id
                        .wrapping_mul(2654435761)
                        .wrapping_add(i.wrapping_mul(2246822519));
                    let jitter = (seed >> 16) as f32 / 65535.;
                    let t = hit.age;
                    let angle = hit.angle
                        + (i as f32 + 0.65 * jitter) * std::f32::consts::TAU / count as f32;
                    let up = (1.7 + 1.4 * jitter) * hit.strength.sqrt();
                    let y = t * (up - 4.905 * t);
                    if y <= 0.012 {
                        continue;
                    }
                    let radius = 0.13 + t * (0.65 + 0.95 * jitter) * hit.strength;
                    let x = hit.x * b.radius + radius * angle.cos();
                    let z = hit.z * b.radius + radius * angle.sin();
                    if x.hypot(z) > b.radius - 0.07 && b.surface() + y < b.rim() {
                        continue;
                    }
                    if used == self.spray.len() {
                        let drop = mesh(self.world, self.bead, self.bead_finish);
                        drop.set("castShadow", "false");
                        self.spray.push(drop);
                    }
                    let drop = self.spray[used];
                    let r = (0.027 + 0.025 * jitter) * hit.strength.sqrt();
                    let t = Transform::new(
                        drop,
                        [b.x + x, b.surface() + y, b.z + z],
                        [0., 0., 0., 1.],
                        [r, r * (1. + 0.16 * (up - 9.81 * t).abs()), r],
                    );
                    self.batch.push(if used >= self.visible_drops {
                        t.with_visible(true)
                    } else {
                        t
                    });
                    used += 1;
                }
            }
        }
        for drop in self.spray.iter().take(self.visible_drops).skip(used) {
            drop.set_visible(false);
        }
        self.visible_drops = used;
    }
    fn lift(&mut self, r: &Segment) {
        let mount = group(self.track);
        self.track_nodes.push(mount);
        mount.set_position(r.p.x, r.p.y + LIFT_FLIGHT_HEIGHT, r.p.z);
        mount.set_f64("rotation.y", -f64::from(r.p.a));
        let frame = group(mount);
        self.track_nodes.push(frame);
        frame.set_f64("rotation.z", f64::from(r.rise.atan2(r.len)));
        let span = r.len.hypot(r.rise);
        let radius = LIFT_PULLEY_RADIUS;

        // Twin endless belts carry the ends of each free-pivoting pusher bar.
        // Both pulleys share a through-shaft, so the two sides run in step.
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let steps = 8 + self.level as usize;
        for side in [-1., 1.] {
            let z = side * 0.79;
            let first = vertices.len() / 3;
            for end in 0..2 {
                let hub = if end == 0 {
                    span - LIFT_INSET
                } else {
                    LIFT_INSET
                };
                for i in 0..=steps {
                    let angle = std::f32::consts::PI * (end as f32 + i as f32 / steps as f32);
                    for (offset, dz) in [
                        (-0.03, -0.056),
                        (0.03, -0.056),
                        (0.03, 0.056),
                        (-0.03, 0.056),
                    ] {
                        vertices.extend([
                            hub + (radius + offset) * angle.sin(),
                            (radius + offset) * angle.cos() - radius,
                            z + dz,
                        ]);
                    }
                }
            }
            let sections = 2 * (steps + 1);
            for i in 0..sections {
                for j in 0..4 {
                    let at = |i: usize, j: usize| (first + 4 * (i % sections) + j % 4) as u16;
                    indices.extend([
                        at(i, j),
                        at(i + 1, j),
                        at(i, j + 1),
                        at(i, j + 1),
                        at(i + 1, j),
                        at(i + 1, j + 1),
                    ]);
                }
            }
            let rail = self.shape(
                frame,
                self.cube,
                self.green,
                [span * 0.5, -radius, side * 0.98],
                [span, 0.18, 0.14],
            );
            self.still(rail, self.green, None);
        }
        let belt = geom(&vertices, &indices);
        self.track_geo.push(belt);
        self.still(mesh(frame, belt, self.shadow), self.shadow, Some(belt));

        for x in [LIFT_INSET, span - LIFT_INSET] {
            let hub = group(frame);
            hub.set_position(x, -radius, 0.);
            self.track_nodes.push(hub);
            self.pulleys.push((hub, [x, -radius, 0.]));
            let axle = self.shape(
                hub,
                self.cylinder,
                self.brass,
                [0.; 3],
                [0.085, 2.18, 0.085],
            );
            axle.set_f64("rotation.x", std::f64::consts::FRAC_PI_2);
            self.track_nodes.push(axle);
            for side in [-1., 1.] {
                let wheel = self.shape(
                    hub,
                    self.cylinder,
                    self.brass,
                    [0., 0., side * 0.79],
                    [radius - 0.025, 0.16, radius - 0.025],
                );
                wheel.set_f64("rotation.x", std::f64::consts::FRAC_PI_2);
                self.track_nodes.push(wheel);
                for j in 0..3 {
                    let spoke = self.shape(
                        hub,
                        self.cube,
                        self.shadow,
                        [0., 0., side * 0.879],
                        [0.56, 0.043, 0.02],
                    );
                    spoke.set_f64("rotation.z", f64::from(j) * std::f64::consts::PI / 3.);
                    self.track_nodes.push(spoke);
                }
            }
        }
        let drive = self.shape(
            frame,
            self.cylinder,
            self.green,
            [span - LIFT_INSET, -radius, 1.22],
            [0.25, 0.46, 0.25],
        );
        drive.set_f64("rotation.x", std::f64::consts::FRAC_PI_2);
        self.still(drive, self.green, None);

        for i in 0..CLEATS {
            let p = cleat(r, i, 0.);
            let flight = group(self.track);
            flight.set_position(p.x, p.y, p.z);
            flight.set_f64("rotation.y", -f64::from(p.a));
            self.track_nodes.push(flight);
            self.flights.push((flight, *r, i, yaw(-p.a)));
            let pin = self.shape(
                flight,
                self.cylinder,
                self.brass,
                [0.; 3],
                [0.075, 1.76, 0.075],
            );
            pin.set_f64("rotation.x", std::f64::consts::FRAC_PI_2);
            self.track_nodes.push(pin);
            let shoe = self.shape(flight, self.cube, self.shadow, [0.; 3], [0.22, 0.44, 1.48]);
            self.track_nodes.push(shoe);
            let edge = self.shape(
                flight,
                self.cube,
                self.brass,
                [0., -0.17, 0.],
                [0.225, 0.075, 1.48],
            );
            self.track_nodes.push(edge);
        }
    }
    pub fn road(&mut self, road: &[Segment], buckets: &[Bucket]) {
        self.world.remove(self.track);
        for h in self.track_nodes.drain(..) {
            h.release()
        }
        for g in self.track_geo.drain(..) {
            g.call("dispose", "");
            g.release()
        }
        self.track.release();
        self.track = group(self.world);
        self.flights.clear();
        self.pulleys.clear();
        self.flywheels.clear();
        self.drums.clear();
        self.levers.clear();
        let mut motor_index = 0;
        let mut highest = 0.0_f32;
        let (mut xmin, mut xmax, mut zmin, mut zmax) = (0f32, 0f32, 0f32, 0f32);
        for r in road {
            let n = 10 + self.level as usize * 2;
            let mut verts = vec![];
            let mut ix = vec![];

            for i in 0..=n {
                let p = r.at(i as f32 / n as f32);
                highest = highest.max(p.y);
                xmin = xmin.min(p.x);
                xmax = xmax.max(p.x);
                zmin = zmin.min(p.z);
                zmax = zmax.max(p.z);
                for j in 0..8 {
                    verts.extend(r.vertex(i as f32 / n as f32, j));
                    if i < n {
                        let a = (i * 8 + j) as u16;
                        let b = (i * 8 + (j + 1) % 8) as u16;
                        ix.extend([a, b, a + 8, b, b + 8, a + 8]);
                    }
                }
            }
            let g = geom(&verts, &ix);
            self.track_geo.push(g);
            let deck = match r.kind {
                4 => self.green,
                5 => self.red,
                6 | 8 => self.green,
                7 => self.brass,
                _ => match r.surface {
                    Surface::Plastic => self.rail,
                    Surface::Grass => self.grass,
                    Surface::Sand => self.sand,
                    Surface::Rinse => self.rinse,
                },
            };
            self.still(mesh(self.track, g, deck), deck, Some(g));
            let p = r.at(0.05);
            for side in [-0.75, 0.75] {
                self.still(
                    self.shape(
                    self.track,
                    self.cylinder,
                    self.wood,
                    [
                        p.x - p.a.sin() * side,
                        p.y / 2. - 0.06,
                        p.z + p.a.cos() * side,
                    ],
                    [0.23, p.y - 0.1, 0.23],
                    ),
                    self.wood,
                    None,
                );
            }
            let joint = r.at(0.015);
            for side in [-0.99, 0.99] {
                let h = self.shape(
                    self.track,
                    self.cube,
                    self.brass,
                    [
                        joint.x - side * joint.a.sin(),
                        joint.y + 0.15,
                        joint.z + side * joint.a.cos(),
                    ],
                    [0.24, 0.046, 0.16],
                );
                h.set_f64("rotation.y", -joint.a as f64);
                self.still(h, self.brass, None);
            }
            if r.arch != 0 {
                self.arch(r);
            }
            if r.kind == 6 {
                let hinge = r.lever(0., 0.);
                let arm = group(self.track);
                arm.set_position(hinge.x, hinge.y, hinge.z);
                arm.set_f64(
                    "rotation.y",
                    -(hinge.a + if r.launch { -0.41 } else { 0.41 }) as f64,
                );
                self.track_nodes.push(arm);
                self.levers.push((arm, *r, [hinge.x, hinge.y, hinge.z]));
                for (geo, material, xyz, size) in [
                    (self.cube, self.brass, [-1.38, 0., 0.], [2.75, 0.56, 0.12]),
                    (
                        self.cube,
                        self.ivory,
                        [-1.38, 0.294, 0.],
                        [2.75, 0.035, 0.14],
                    ),
                    (
                        self.cylinder,
                        self.shadow,
                        [0., 0.17, 0.],
                        [0.28, 0.32, 0.28],
                    ),
                    (self.cube, self.brass, [0.37, 0.40, 0.], [0.85, 0.11, 0.13]),
                    (
                        self.cylinder,
                        self.red,
                        [0.79, 0.58, 0.],
                        [0.19, 0.32, 0.19],
                    ),
                ] {
                    self.track_nodes
                        .push(self.shape(arm, geo, material, xyz, size));
                }
            }
            if r.kind == 5 {
                let q = r.at(0.65);
                if r.high_rails {
                    for side in [-1., 1.] {
                        let mount = group(self.track);
                        self.track_nodes.push(mount);
                        mount.set_position(
                            q.x + side * q.a.cos() * 0.48,
                            q.y - 0.245,
                            q.z + side * q.a.sin() * 0.48,
                        );
                        mount.set_f64("rotation.y", -q.a as f64);
                        let drum = group(mount);
                        self.track_nodes.push(drum);
                        self.drums.push((drum, motor_index, 0.));
                        let tyre = self.shape(
                            drum,
                            self.cylinder,
                            self.shadow,
                            [0., 0., 0.],
                            [0.28, 1.70, 0.28],
                        );
                        tyre.set_f64("rotation.x", 1.570796);
                        self.track_nodes.push(tyre);
                        for j in 0..6 {
                            let a = j as f32 * std::f32::consts::TAU / 6.;
                            let stripe = self.shape(
                                drum,
                                self.cube,
                                self.ivory,
                                [a.sin() * 0.283, a.cos() * 0.283, 0.],
                                [0.052, 0.014, 1.64],
                            );
                            stripe.set_f64("rotation.z", -a as f64);
                            self.track_nodes.push(stripe);
                        }
                        for z in [-1.06, 1.06] {
                            let block = self.shape(
                                mount,
                                self.cube,
                                self.red,
                                [0., 0.05, z],
                                [0.76, 0.48, 0.34],
                            );
                            self.still(block, self.red, None);
                        }
                    }
                } else {
                    for side in [-1., 1.] {
                        let x = q.x - side * q.a.sin() * 1.03;
                        let z = q.z + side * q.a.cos() * 1.03;
                        let part = self.shape(
                            self.track,
                            self.cylinder,
                            self.red,
                            [x, q.y + 0.04, z],
                            [0.57, 0.22, 0.57],
                        );
                        self.still(part, self.red, None);
                        let part = self.shape(
                            self.track,
                            self.cylinder,
                            self.shadow,
                            [x, q.y + 0.31, z],
                            [0.46, 0.31, 0.46],
                        );
                        self.still(part, self.shadow, None);
                        let part = self.shape(
                            self.track,
                            self.cylinder,
                            self.brass,
                            [x, q.y + 0.49, z],
                            [0.30, 0.065, 0.30],
                        );
                        self.still(part, self.brass, None);
                        let spoke = self.shape(
                            self.track,
                            self.cube,
                            self.ivory,
                            [x, q.y + 0.533, z],
                            [0.54, 0.024, 0.074],
                        );
                        self.track_nodes.push(spoke);
                        self.flywheels.push((spoke, side, motor_index, [x, q.y + 0.533, z], 0.));
                    }
                }
                motor_index += 1;
            }
            if r.kind == 4 {
                self.lift(r);
            }
        }
        let end = road.last().unwrap().at(1.);
        self.socket = self.shape(
            self.track,
            self.cylinder,
            self.ivory,
            [end.x, end.y + 0.05, end.z],
            [0.40, 0.10, 0.40],
        );
        self.track_nodes.push(self.socket);
        self.socket.set_visible(false);
        let p = road[0].p;
        for side in [-1.22, 1.22] {
            let post = self.shape(
                self.track,
                self.cylinder,
                self.brass,
                [p.x, p.y + 1., p.z + side],
                [0.085, 2., 0.085],
            );
            self.still(post, self.brass, None);
        }
        for i in 0..8 {
            for j in 0..2 {
                let check = if (i + j) % 2 == 0 {
                    self.ivory
                } else {
                    self.shadow
                };
                let square = self.shape(
                    self.track,
                    self.cube,
                    check,
                    [
                        p.x,
                        p.y + 1.84 + j as f32 * 0.30,
                        p.z - 1.06 + i as f32 * 0.30,
                    ],
                    [0.11, 0.30, 0.31],
                );
                self.still(square, check, None);
            }
        }
        self.settle();
        for b in buckets {
            xmin = xmin.min(b.x - b.radius);
            xmax = xmax.max(b.x + b.radius);
            zmin = zmin.min(b.z - b.radius);
            zmax = zmax.max(b.z + b.radius);
        }
        self.center = [
            (xmin + xmax) / 2.,
            0.9 + (highest - 3.6).max(0.) * 0.55,
            (zmin + zmax) / 2.,
        ];
        self.radius = ((xmax - xmin) * 0.5 + 2.).max((zmax - zmin) * 0.5 + 2.);
    }
    pub fn car(&mut self, model: u8, paint: u8, parts: u8, sticker: u8) -> Model {
        let tier = match self.level {
            0..=2 => 0,
            3..=5 => 1,
            6..=7 => 2,
            _ => 3,
        };
        let chunks = self
            .car_assets
            .entry((model, tier))
            .or_insert_with(|| load_car(model, tier));
        let chunks = &*chunks;
        let root = group(H::SCENE);
        // Cars always move: keep them out of the renderer's cached static shadow casters.
        root.set("movable", "true");
        let nodes = std::array::from_fn(|_| group(root));
        let finish = finish(
            &format!(
                r#"[{{"color":{},"metalness":{},"roughness":0.24,"clearcoat":1,"clearcoatRoughness":0.12,"side":"double"}}]"#,
                PAINT[paint as usize],
                // Lite paint has no environment to reflect: less metal keeps its colour.
                if crate::quality::lite() { 0.2 } else { 0.54 }
            ),
            "nopaint",
        );
        let mut extras = vec![];
        let mut owned = vec![];
        let black = self.mats[1];
        if parts & crate::physics::SPOILER != 0 {
            let [tx, ty] = TAIL[model as usize];
            let bar = |p: [f32; 3], h: [f32; 3]| {
                let m = mesh(nodes[1], self.cube, black);
                m.set_position(p[0], p[1], p[2]);
                m.set_scale(h[0] * 2., h[1] * 2., h[2] * 2.);
                m
            };
            let w = if model == 3 { 0.34 } else { 0.5 };
            extras.push(bar([tx, ty, 0.], [0.16, 0.018, w]));
            for z in [-w * 0.6, w * 0.6] {
                extras.push(bar([tx, ty - 0.07, z], [0.025, 0.07, 0.02]));
            }
        }
        if let Some((pos, ix)) = sticker_shape(sticker, HOOD[model as usize]) {
            let color = [0, 0xf6efe0, 0xffd23f, 0xf6efe0, 0xff7a1a][sticker as usize % 5];
            let material = mat(color, 0., 0.45);
            let geo = geom(&pos, &ix);
            let m = mesh(nodes[1], geo, material);
            m.set("position.y", "0.012");
            extras.push(m);
            owned.extend([geo, material]);
        }
        let mut arm = None;
        if parts & crate::physics::RIDER != 0 {
            let [px, py] = PERCH[model as usize];
            let head = new("SphereGeometry", "[1,12,8]");
            owned.push(head);
            let shirt = self.mats[8];
            let fur = self.mats[5];
            let part = |g: H, m: H, p: [f32; 3], sc: [f32; 3], parent: H| {
                let mm = mesh(parent, g, m);
                mm.set_position(p[0], p[1], p[2]);
                mm.set_scale(sc[0], sc[1], sc[2]);
                mm
            };
            extras.push(part(self.cube, shirt, [px, py + 0.13, 0.], [0.2, 0.26, 0.2], nodes[3]));
            extras.push(part(head, fur, [px, py + 0.4, 0.], [0.14, 0.14, 0.14], nodes[3]));
            for z in [-0.1, 0.1] {
                extras.push(part(head, fur, [px - 0.02, py + 0.55, z], [0.05, 0.06, 0.04], nodes[3]));
                extras.push(part(head, black, [px + 0.11, py + 0.43, z * 0.6], [0.03, 0.03, 0.03], nodes[3]));
            }
            let pivot = [px, py + 0.24, 0.13];
            let a = group(nodes[3]);
            extras.push(part(self.cube, fur, [0., -0.1, 0.], [0.07, 0.22, 0.07], a));
            arm = Some((a, pivot));
        }
        let mut groups = vec![];
        for &(g, m, geo) in chunks.iter() {
            groups.push(mesh(
                nodes[g],
                geo,
                if m == 0 { finish } else { self.mats[m] },
            ))
        }
        Model {
            root,
            nodes,
            groups,
            finish,
            model,
            wheel_scale: crate::physics::Spec::of(model).wheel
                * if parts & crate::physics::BIG_WHEELS != 0 {
                    crate::physics::BIG_WHEEL_SCALE
                } else {
                    1.
                },
            shake: std::cell::Cell::new(0.),
            arm,
            extras,
            owned,
        }
    }
}
fn load_car(model: u8, tier: u32) -> Vec<(usize, usize, H)> {
    let bytes = read_file(&format!("assets/car-{model}-{tier}.mesh")).unwrap();
    let mut at = 0;
    let word = |at: &mut usize| {
        let v = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
        *at += 4;
        v as usize
    };
    let count = word(&mut at);
    let mut out = Vec::new();
    for _ in 0..count {
        let gr = word(&mut at);
        let m = word(&mut at);
        let nv = word(&mut at);
        let ni = word(&mut at);
        let mut pos = Vec::with_capacity(nv * 3);
        let mut normals = Vec::with_capacity(nv * 3);
        let center = wheel_center(model, gr);
        for _ in 0..nv {
            for axis in 0..6 {
                let v = f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                at += 4;
                if axis < 3 {
                    pos.push(v - center[axis])
                } else {
                    normals.push(v)
                }
            }
        }
        let ix: Vec<u16> = bytes[at..at + 2 * ni]
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        at += 2 * ni;
        let g = new("BufferGeometry", "");
        g.set_attribute("position", 3, &pos, false);
        g.set_attribute("normal", 3, &normals, false);
        g.set_index(&ix);
        out.push((gr, m, g));
    }
    out
}
fn wheel_center(model: u8, g: usize) -> [f32; 3] {
    if g < 4 {
        [0.; 3]
    } else {
        crate::physics::Spec::of(model).axles[g - 4]
    }
}
impl Model {
    pub fn pose(&self, batch: &mut Vec<Transform>, c: &Car, inspect: bool, explode: f32, angle: f32) {
        let waving = inspect || c.air > 0.12;
        self.pose_at(batch, c.p, c.rotation, c.spin, inspect, explode, angle, waving)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn pose_at(
        &self,
        batch: &mut Vec<Transform>,
        p: crate::physics::Pose,
        rotation: [f32; 4],
        spins: [f32; 4],
        inspect: bool,
        explode: f32,
        angle: f32,
        waving: bool,
    ) {
        let q = if inspect {
            [0., (angle / 2.).sin(), 0., (angle / 2.).cos()]
        } else {
            rotation
        };
        batch.push(Transform::new(
            self.root,
            if inspect { [0.; 3] } else { [p.x, p.y, p.z] },
            q,
            [1.; 3],
        ));
        for (g, h) in self.nodes.iter().enumerate() {
            let mut v = wheel_center(self.model, g);
            let mut spin = 0.;
            let mut scale = [1.; 3];

            match g {
                1 => v[1] += explode * 1.36,
                2 => v[1] += explode * 2.12,
                3 => v[1] += explode * 0.60,
                4..=7 => {
                    v[2] *= 1. + explode * 2.2;
                    spin = spins[g - 4];
                    scale = [self.wheel_scale, self.wheel_scale, 1.];
                }
                _ => (),
            }
            batch.push(Transform::new(
                *h,
                v,
                [0., 0., (spin * 0.5).sin(), (spin * 0.5).cos()],
                scale,
            ));
        }
        if let Some((arm, pivot)) = self.arm {
            // Down at rest; raised and shaking while the wheels are off the deck.
            self.shake.set(self.shake.get() + 1. / 60.);
            let swing = if waving {
                2.5 + 0.35 * (self.shake.get() * 14.).sin()
            } else {
                0.25
            };
            batch.push(Transform::new(
                arm,
                pivot,
                [(swing * 0.5).sin(), 0., 0., (swing * 0.5).cos()],
                [1.; 3],
            ));
        }
    }
    pub fn discard(self) {
        H::SCENE.remove(self.root);
        for h in self
            .groups
            .into_iter()
            .chain(self.nodes)
            .chain(self.extras)
            .chain(self.arm.map(|a| a.0))
        {
            h.release()
        }
        for h in self.owned {
            h.call("dispose", "");
            h.release()
        }
        self.root.release();
        self.finish.call("dispose", "");
        self.finish.release()
    }
}
impl Studio {
    pub fn sky_frame(&mut self, dt: f64) {
        // Lite keeps the sky off and its clock still (no time scale, no light it drives): once
        // it has settled hidden, further updates change nothing.
        if crate::quality::lite() {
            if self.sky_warmup == 0 {
                return;
            }
            self.sky_warmup -= 1;
        }
        let args = format!("[{}]", dt.clamp(0., 0.1));
        self.sky.call("update", &args);
        if let Some((weather, clouds, inputs)) = &self.clouds {
            weather.call("advance", &args);
            clouds.call("update", inputs);
        }
    }
    fn optics(&self) {
        let lite = crate::quality::lite();
        self.sky.set(
            "requestedTier",
            match self.level {
                _ if lite || crate::dev::on("nosky") => r#""off""#,
                0 => r#""minimal""#,
                1..=2 => r#""reduced""#,
                _ => r#""full""#,
            },
        );
        // The screen-space shader handles capable devices. On reduced hardware
        // keep the cars visible through a translucent surface and glass.
        if !lite {
            if !crate::dev::on("unlit") {
                self.water.set_f64("transmission", 0.);
            }
            self.water.set_f64("opacity", 0.24);
            self.water.set("transparent", "true");
            self.water.set("depthWrite", "false");
        }
        let aa = match self.level {
            _ if lite || crate::dev::on("noaa") => r#""off""#,
            0 => r#""off""#,
            1..=3 => r#""fxaa""#,
            4..=6 => r#""smaa""#,
            _ => r#""msaa""#,
        };
        H::RENDERER.set("antialias", aa);
        if !lite && self.level >= 4 {
            // 1.58: contact-hardening sun shadows (PCSS); taps scale with the graphics level.
            self.sun
                .set("shadow.penumbra", r#"{"angle":0.8,"maxRadius":0.75}"#);
        } else {
            self.sun.set("shadow.penumbra", "null");
        }
        if self.level >= 6 {
            H::RENDERER.set(
                "contactShadows",
                &format!(
                    r#"{{"light":{},"length":0.28,"thickness":0.16,"intensity":0.42,"steps":12}}"#,
                    href(self.sun)
                ),
            );
        } else {
            H::RENDERER.set("contactShadows", "null")
        }
    }
    /// Spins the roller drums and flywheels by one fixed step (drawn by `motion`).
    pub fn motors(&mut self, sim: &World, dt: f32) {
        use std::f32::consts::TAU;
        for (_, i, angle) in &mut self.drums {
            *angle = (*angle - sim.roller_speed(*i) * dt / 0.28).rem_euclid(TAU);
        }
        for (_, side, i, _, angle) in &mut self.flywheels {
            *angle = (*angle - *side * sim.roller_speed(*i) * dt / 0.46).rem_euclid(TAU);
        }
    }
    /// The moving track parts' transforms for this frame, into the batch.
    pub fn motion(&mut self, sim: &World) {
        for (h, r, p) in &self.levers {
            if let Some((_, angle)) = sim.gate_state(r.owner) {
                self.batch.push(Transform::new(*h, *p, yaw(-(r.p.a + angle)), [1.; 3]));
            }
        }
        for (h, _, angle) in &self.drums {
            self.batch.push(Transform::new(*h, [0.; 3], roll(*angle), [1.; 3]));
        }
        for (h, _, _, p, angle) in &self.flywheels {
            self.batch.push(Transform::new(*h, *p, yaw(*angle), SPOKE));
        }
        let pulley = roll(-sim.time * LIFT_SPEED / LIFT_PULLEY_RADIUS);
        for (h, p) in &self.pulleys {
            self.batch.push(Transform::new(*h, *p, pulley, [1.; 3]));
        }
        for (h, r, i, q) in &self.flights {
            let p = cleat(r, *i, sim.time);
            self.batch.push(Transform::new(*h, [p.x, p.y, p.z], *q, [1.; 3]));
        }
    }
    /// Queues a transform for this frame's `flush`.
    pub fn place(&mut self, t: Transform) {
        self.batch.push(t);
    }
    pub fn batch(&mut self) -> &mut Vec<Transform> {
        &mut self.batch
    }
    /// Sends the frame's queued transforms to the engine in one call.
    pub fn flush(&mut self) {
        if !self.batch.is_empty() {
            starhermit_guest::transforms(&self.batch);
            self.batch.clear();
        }
    }
    pub fn change_level(&mut self, level: u32) {
        self.sky_warmup = SKY_WARMUP;
        self.water_source = load_water(level);
        self.level = level.min(9);
        self.optics();

        H::RENDERER.set(
            "shadowMap.enabled",
            if level >= 2 { "true" } else { "false" },
        );
        self.sun
            .set("castShadow", if level >= 2 { "true" } else { "false" });
        let res = if level < 4 {
            512
        } else if level < 8 {
            1024
        } else {
            2048
        };
        self.sun
            .call("shadow.mapSize.set", &format!("[{res},{res}]"));
        let loader = new("TextureLoader", "");
        let tex = loader.call_handle("load", &format!(r#"["assets/maple-{}.jpg"]"#, self.level));
        tex.set("colorSpace", r#""srgb""#);
        tex.set("wrapS", r#""repeat""#);
        tex.set("wrapT", r#""repeat""#);
        tex.call("repeat.set", "[3,3]");
        let prior = self.wood.get_handle("map");
        self.wood.set_handle("map", tex);
        prior.call("dispose", "");
        prior.release();
        loader.release();
    }
}
