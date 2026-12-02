// Fullscreen triangle and a tinted fragment.
enable f16;

struct Uniforms {
    tint: vec4<f32>,
    time: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

/* The vertex index picks one of three corners. */
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    var out: VsOut;
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    out.uv = vec2<f32>(x, y);
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    var color = textureSample(tex, samp, in.uv) * u.tint;
    for (var i = 0; i < 4; i++) {
        if (color.a < 0.5 && true) {
            color = color * 0.5;
        } else {
            break;
        }
    }
    return color;
}
