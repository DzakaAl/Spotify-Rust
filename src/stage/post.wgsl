// Efek satu bingkai penuh: irisan, sapuan kamera, guncangan, vinyet, kertas, dan butiran film.

struct Effects {
    size: vec2<f32>,
    shake: vec2<f32>,
    whip: vec2<f32>,
    grain: f32,
    frame: f32,
    vignette: f32,
    paper: f32,
    slice_amount: f32,
    slice_count: f32,
    slice_seed: f32,
    origin_x: f32,
    origin_y: f32,
    invert: f32,
}

@group(0) @binding(0) var<uniform> effects: Effects;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.x, p.y, p.x) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(cell), hash(cell + vec2(1.0, 0.0)), s.x),
        mix(hash(cell + vec2(0.0, 1.0)), hash(cell + vec2(1.0, 1.0)), s.x),
        s.y,
    );
}

fn look(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(scene, smooth_sampler, clamp(uv, vec2(0.0), vec2(1.0)), 0.0).rgb;
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = position.xy - vec2(effects.origin_x, effects.origin_y);
    var uv = (pixel + effects.shake) / effects.size;
    if effects.slice_amount > 0.5 {
        let band = floor(uv.y * effects.slice_count);
        let random = hash(vec2(band, effects.slice_seed));
        if random > 0.45 {
            uv.x += (hash(vec2(band, effects.slice_seed + 7.0)) - 0.5) * 2.0 * effects.slice_amount / effects.size.x;
        }
    }
    var color: vec3<f32>;
    let whip = effects.whip / effects.size;
    if dot(effects.whip, effects.whip) > 1.0 {
        var sum = vec3(0.0);
        for (var i = 0; i < 16; i++) {
            sum += look(uv + whip * (f32(i) / 15.0 - 0.5));
        }
        color = sum / 16.0;
    } else {
        color = look(uv);
    }
    // Ukuran butir mengikuti tinggi layar, bukan pikselnya.
    let unit = max(min(effects.size.x, effects.size.y) / 1080.0, 0.5);
    if effects.paper > 0.0 {
        let p = pixel / unit;
        let fibre = noise(p * 0.55) * 0.55 + noise(vec2(p.x * 0.09, p.y * 0.5)) * 0.45 - 0.5;
        color *= 1.0 + fibre * effects.paper * 1.6;
    }
    if effects.vignette > 0.0 {
        let from_middle = (pixel / effects.size - 0.5) * vec2(1.0, 0.9);
        color *= 1.0 - effects.vignette * smoothstep(0.32, 0.78, length(from_middle));
    }
    if effects.invert > 0.5 {
        color = vec3(0.94, 0.93, 0.9) - color * 0.92;
    }
    if effects.grain > 0.0 {
        let grain = hash(floor(pixel / (unit * 1.5)) + effects.frame * 17.31) - 0.5;
        color += vec3(grain * effects.grain);
    }
    return vec4(color, 1.0);
}
