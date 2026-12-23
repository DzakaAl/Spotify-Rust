// Satu shader untuk semua bentuk, huruf, dan sampul. Jaraknya dalam piksel bingkai.

struct Canvas {
    size: vec2<f32>,
    // Letak panel di layar; potongan dan pola tetap memakai koordinat panel.
    offset: vec2<f32>,
    // Regangan panel dan bentuk yang membatasinya, untuk peralihan tata letak.
    scale: vec2<f32>,
    pivot: vec2<f32>,
    mask: vec4<f32>,
    mask_mode: vec4<f32>,
}

@group(0) @binding(0) var<uniform> canvas: Canvas;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var smooth_sampler: sampler;

struct Instance {
    @location(0) place: vec4<f32>,
    @location(1) axes: vec4<f32>,
    @location(2) uv: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) second: vec4<f32>,
    @location(5) clip: vec4<f32>,
    @location(6) reveal: vec4<f32>,
    @location(7) effects: vec4<f32>,
    @location(8) mode: vec4<f32>,
    @location(9) params: vec4<f32>,
}

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) frame: vec2<f32>,
    @location(2) @interpolate(flat) half: vec2<f32>,
    @location(3) @interpolate(flat) uv: vec4<f32>,
    @location(4) @interpolate(flat) color: vec4<f32>,
    @location(5) @interpolate(flat) second: vec4<f32>,
    @location(6) @interpolate(flat) clip: vec4<f32>,
    @location(7) @interpolate(flat) reveal: vec4<f32>,
    @location(8) @interpolate(flat) effects: vec4<f32>,
    @location(9) @interpolate(flat) mode: vec4<f32>,
    @location(10) @interpolate(flat) params: vec4<f32>,
    @location(11) screen: vec2<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32, item: Instance) -> Vertex {
    var corners = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
    );
    let corner = corners[index];
    let ax = item.axes.xy;
    let ay = item.axes.zw;
    var det = ax.x * ay.y - ay.x * ax.y;
    if abs(det) < 0.0001 {
        det = 0.0001;
    }
    // Kabur gerak diberikan dalam arah bingkai, lalu dipindah ke arah bentuknya.
    let blur = item.effects.xy;
    let smear = vec2(ay.y * blur.x - ay.x * blur.y, ax.x * blur.y - ax.y * blur.x) / det;
    let pad = item.effects.w + item.effects.z * 1.5 + abs(smear) * 0.5 + vec2(2.0);
    let local = corner * (item.place.zw + pad);
    let frame = item.place.xy + ax * local.x + ay * local.y;
    var out: Vertex;
    let at = (frame + canvas.offset - canvas.pivot) * canvas.scale + canvas.pivot;
    out.screen = at;
    out.position = vec4(at.x / canvas.size.x * 2.0 - 1.0, 1.0 - at.y / canvas.size.y * 2.0, 0.0, 1.0);
    out.local = local;
    out.frame = frame;
    out.half = item.place.zw;
    out.uv = item.uv;
    out.color = item.color;
    out.second = item.second;
    out.clip = item.clip;
    out.reveal = item.reveal;
    out.effects = vec4(smear, item.effects.z, item.effects.w);
    out.mode = item.mode;
    out.params = item.params;
    return out;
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

fn box_distance(p: vec2<f32>, half: vec2<f32>) -> f32 {
    let q = abs(p) - half;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
}

/// Jarak ke tepi bentuk; negatif berarti di dalam.
fn distance_to(p: vec2<f32>, in: Vertex) -> f32 {
    let half = in.half;
    let shape = i32(in.mode.x + 0.5);
    let small = max(min(half.x, half.y), 0.001);
    switch shape {
        case 1: {
            let d = (length(p / max(half, vec2(0.001))) - 1.0) * small;
            let thick = in.params.x;
            if thick > 0.0 {
                return abs(d + thick * 0.5) - thick * 0.5;
            }
            return d;
        }
        case 2: {
            let normal = normalize(vec2(2.0 * half.y, -half.x));
            let edge = dot(vec2(abs(p.x), p.y + half.y), normal);
            return max(p.y - half.y, edge);
        }
        case 5: {
            let wavelength = max(in.params.x, 1.0);
            let thick = in.params.y;
            let height = max(half.y - thick * 0.5, 0.0);
            let turn = p.x / wavelength + in.params.z;
            var y: f32;
            var slope: f32;
            if in.params.w > 0.5 {
                y = (abs(fract(turn) - 0.5) * 4.0 - 1.0) * height;
                slope = 4.0 * height / wavelength;
            } else {
                y = sin(turn * 6.28318) * height;
                slope = cos(turn * 6.28318) * height * 6.28318 / wavelength;
            }
            let d = abs(p.y - y) / sqrt(1.0 + slope * slope) - thick * 0.5;
            return max(d, abs(p.x) - half.x);
        }
        case 6: {
            let rough = in.params.x;
            let seed = in.params.y;
            let jag = noise(p / max(rough, 1.0) * 0.55 + seed) + 0.22 * noise(p / max(rough, 1.0) * 2.0 + seed);
            return box_distance(p, half - vec2(rough)) - jag * rough * 0.8;
        }
        case 7: {
            let points = max(in.params.x, 3.0);
            let turn = fract(atan2(p.y, p.x) / 6.28318 * points);
            let radius = mix(in.params.y, 1.0, abs(turn - 0.5) * 2.0) * half.x;
            return (length(p) - radius) * 0.8;
        }
        case 8: {
            let d = (length((p - vec2(-half.x, half.y)) / max(half * 2.0, vec2(0.001))) - 1.0) * small * 2.0;
            return max(d, box_distance(p, half));
        }
        case 9: {
            let d = (length((p - vec2(0.0, half.y)) / max(vec2(half.x, half.y * 2.0), vec2(0.001))) - 1.0) * small;
            return max(d, box_distance(p, half));
        }
        default: {
            let radius = min(in.params.x, small);
            return box_distance(p, half - vec2(radius)) - radius;
        }
    }
}

fn texel(p: vec2<f32>, in: Vertex, lod: f32) -> vec4<f32> {
    let at = (p + in.half) / max(in.half * 2.0, vec2(0.001));
    let inside = step(vec2(-0.002), at) * step(at, vec2(1.002));
    let uv = mix(in.uv.xy, in.uv.zw, clamp(at, vec2(0.0), vec2(1.0)));
    let found = textureSampleLevel(image, smooth_sampler, uv, lod);
    return found * inside.x * inside.y;
}

/// Cakupan huruf; `params.x` perbesaran rasternya, `params.y` piksel raster per piksel bingkai.
fn glyph(p: vec2<f32>, in: Vertex, grow: f32) -> f32 {
    let soft = in.effects.z;
    let magnify = max(in.params.x, 0.001);
    let ratio = 1.0 / magnify;
    var found: f32;
    if soft > 0.5 {
        let lod = max(log2(soft * ratio * 0.5), 0.0);
        var sum = texel(p, in, lod).r;
        for (var i = 0; i < 8; i++) {
            let angle = f32(i) * 0.785398;
            sum += texel(p + vec2(cos(angle), sin(angle)) * soft * 0.6, in, lod).r;
        }
        return sum / 9.0;
    }
    let lod = max(log2(ratio) - 0.5, 0.0);
    found = texel(p, in, lod).r;
    // Di dalam huruf pelebarannya tidak mengubah apa-apa, jadi tidak perlu dihitung.
    if grow > 0.0 && found < 0.999 {
        for (var i = 0; i < 16; i++) {
            let angle = f32(i) * 0.392699;
            found = max(found, texel(p + vec2(cos(angle), sin(angle)) * grow, in, lod).r);
        }
        for (var i = 0; i < 8; i++) {
            let angle = f32(i) * 0.785398;
            found = max(found, texel(p + vec2(cos(angle), sin(angle)) * grow * 0.5, in, lod).r);
        }
    }
    // Saat diperbesar, tepinya dipertajam lagi supaya tidak buram.
    return clamp((found - 0.5) * max(magnify, 1.0) + 0.5, 0.0, 1.0);
}

fn shape_cover(p: vec2<f32>, in: Vertex, pixel: f32, grow: f32) -> f32 {
    let shape = i32(in.mode.x + 0.5);
    if shape == 3 {
        return glyph(p, in, grow);
    }
    let d = distance_to(p, in) - grow;
    let soft = in.effects.z;
    if soft > 0.5 {
        return 1.0 - smoothstep(-soft, soft, d);
    }
    return clamp(0.5 - d / pixel, 0.0, 1.0);
}

fn covered(p: vec2<f32>, in: Vertex, pixel: f32, grow: f32) -> f32 {
    let smear = in.effects.xy;
    if dot(smear, smear) < 1.0 {
        return shape_cover(p, in, pixel, grow);
    }
    // Garis luar huruf mahal per titik, jadi kaburnya memakai titik lebih sedikit.
    let taps = select(20, 8, grow > 0.0);
    var sum = 0.0;
    for (var i = 0; i < taps; i++) {
        sum += shape_cover(p - smear * (f32(i) / f32(taps - 1) - 0.5), in, pixel, grow);
    }
    return sum / f32(taps);
}

fn strips(data: vec4<f32>, at: vec2<f32>) -> f32 {
    let band = floor(at.y / data.w * data.y);
    // Bilah tengah sedikit mendahului supaya tidak serempak.
    let own = clamp(data.x * 1.35 - 0.35 * hash(vec2(band, 3.0)), 0.0, 1.0);
    if i32(band) % 2 == 0 {
        return clamp(own * data.z - at.x + 0.5, 0.0, 1.0);
    }
    return clamp(at.x - (1.0 - own) * data.z + 0.5, 0.0, 1.0);
}

fn visible(mode: f32, data: vec4<f32>, at: vec2<f32>) -> f32 {
    switch i32(mode + 0.5) {
        case 1: {
            let q = min(at - data.xy, data.zw - at);
            return clamp(min(q.x, q.y) + 0.5, 0.0, 1.0);
        }
        case 2: {
            return clamp(data.z - length(at - data.xy) + 0.5, 0.0, 1.0);
        }
        case 3: {
            return clamp(length(at - data.xy) - data.z + 0.5, 0.0, 1.0);
        }
        case 4: {
            return clamp(data.z - dot(at, data.xy) + 0.5, 0.0, 1.0);
        }
        case 5: {
            return strips(data, at);
        }
        case 6: {
            let cell = max(data.y, 1.0);
            let id = floor(at / cell);
            let middle = (id + 0.5) * cell;
            let delay = (id.x + id.y) * 0.045;
            let own = clamp(data.x * 1.6 - delay, 0.0, 1.0);
            return clamp(own * cell * 0.75 - length(at - middle) + 0.5, 0.0, 1.0);
        }
        case 7: {
            let jag = (noise(vec2(at.y / max(data.y, 1.0), 1.7)) - 0.5) * data.y * 2.0
                + (noise(vec2(at.y / max(data.y, 1.0) * 5.0, 4.2)) - 0.5) * data.y * 0.6;
            return clamp((data.x + jag - at.x) * data.z + 0.5, 0.0, 1.0);
        }
        case 8: {
            let p = at - data.xy;
            let edge = max(p.y, max(dot(p, vec2(-0.866, -0.5)), dot(p, vec2(0.866, -0.5))));
            return clamp(data.z * 0.5 - edge + 0.5, 0.0, 1.0);
        }
        default: {
            return 1.0;
        }
    }
}

/// Banyaknya warna kedua di titik ini.
fn pattern_at(in: Vertex) -> f32 {
    let kind = i32(in.mode.y + 0.5);
    let scale = max(in.params.z, 1.0);
    let amount = in.params.w;
    switch kind {
        case 1: {
            let turned = vec2(in.frame.x + in.frame.y, in.frame.y - in.frame.x) * 0.70711;
            let d = length(fract(turned / scale) - 0.5) * scale;
            return clamp(amount * scale - d + 0.5, 0.0, 1.0);
        }
        case 2: {
            let t = fract((in.frame.x + in.frame.y) / scale);
            return clamp((amount * 0.5 - abs(t - 0.5)) * scale * 0.7 + 0.5, 0.0, 1.0);
        }
        case 3: {
            let t = fract(in.frame / scale) * scale;
            return clamp(amount * scale - min(t.x, t.y) + 0.5, 0.0, 1.0);
        }
        default: {
            return 0.0;
        }
    }
}

@fragment
fn fragment(in: Vertex) -> @location(0) vec4<f32> {
    let size = fwidth(in.local);
    let pixel = max(max(size.x, size.y), 0.0001);
    let mask = visible(in.mode.z, in.clip, in.frame) * visible(in.mode.w, in.reveal, in.frame)
        * visible(canvas.mask_mode.x, canvas.mask, in.screen);
    if mask <= 0.0 {
        discard;
    }
    var color = in.color;
    let fill = covered(in.local, in, pixel, 0.0);
    if i32(in.mode.y + 0.5) != 0 {
        let mix_in = pattern_at(in);
        let a = mix(color.a, in.second.a, mix_in);
        let premultiplied = mix(color.rgb * color.a, in.second.rgb * in.second.a, mix_in);
        color = vec4(premultiplied / max(a, 0.0001), a);
    }
    var alpha = fill * color.a;
    let width = in.effects.w;
    if width > 0.0 && fill < 0.999 {
        let around = covered(in.local, in, pixel, width);
        let edge = max(around - fill, 0.0) * in.second.a * in.color.a;
        let total = alpha + edge * (1.0 - alpha);
        color = vec4((color.rgb * alpha + in.second.rgb * edge * (1.0 - alpha)) / max(total, 0.0001), total);
        alpha = total;
    }
    alpha *= mask;
    if alpha <= 0.001 {
        discard;
    }
    return vec4(color.rgb, alpha);
}
