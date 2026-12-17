import bevy_pbr::render::{
    pbr_types,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
};

struct RippleFade {
    flat_glow: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ripple_fade: RippleFade;

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    // Portable WGSL (WebKit's compiler is stricter than Tint and naga): no
    // `in` as a name, the tangent touched only where the mesh has one, and
    // no texture sampled under non-uniform control flow (select only).
    var frag = vertex_output;

    // WATERSURF.md 3: s = clamp(30/d - 0.15, 0, 1), d = |eye - P|. The
    // tangent's length is the tilt (mikktspace TBN is not normalised).
    let d = max(length(view.world_position - frag.world_position.xyz), 0.001);
    // flat_glow.w scales the distance (the ripple_fade tuning, for A/B): 1 is the
    // engine's, 0 switches the fade off.
    let k = ripple_fade.flat_glow.w;
    let fade = select(1.0, clamp(30.0 / max(d * k, 0.001) - 0.15, 0.0, 1.0), k > 0.0);
    @if(VERTEX_TANGENTS) {
        frag.world_tangent = vec4<f32>(frag.world_tangent.xyz * fade, frag.world_tangent.w);
    }

    var pbr_input = pbr_input_from_standard_material(frag, is_front);
    // The glow follows the tilt: toward its flat value as the tilt fades.
    let glow = pbr_input.material.emissive;
    pbr_input.material.emissive = vec4<f32>(
        mix(ripple_fade.flat_glow.rgb, glow.rgb, fade), glow.a);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
