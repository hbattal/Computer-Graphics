struct input {
    @location(0) pos: vec3f,
    @location(1) uv: vec2f,
};

struct output {
    @builtin(position) clip: vec4f, //since this is also the input to the fragment its converted to framebuffer space
    @location(0) vUv: vec2f,        //the location here is what needs to match the vertex output location, in this case its both the output and input so it matches itself
};

//vertex attributes can only send vec4 at most
struct instance {
    @location(5) model_0: vec4f,
    @location(6) model_1: vec4f,
    @location(7) model_2: vec4f,
    @location(8) model_3: vec4f,
}

struct CameraUniform { //cant this just be mat4x4f, it can. so only the data layout matters (?)
    view_proj: mat4x4f,
};

@group(1) @binding(0)
var<uniform> camera: CameraUniform;

@vertex
fn main(model: input, inst: instance) -> output {
    var out: output;
    let mat = mat4x4f(
        inst.model_0,
        inst.model_1,
        inst.model_2,
        inst.model_3,
    );

    out.vUv = model.uv;
    out.clip = camera.view_proj * mat * vec4f(model.pos, 1.0);

    return out;
}

@group(0) @binding(0)
var tex: texture_2d<f32>;
@group(0) @binding(1)
var sampl: sampler;

@fragment
fn fs_main(in: output) -> @location(0) vec4f {
    if(fract(in.clip.x) == 0.5 && fract(in.clip.y) == 0.5) {
        return textureSample(tex, sampl, in.vUv);
    } else {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
}