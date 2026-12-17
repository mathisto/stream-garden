//! Sharpening after TAA with a strength per pixel: lighter on the river, harder elsewhere.
//!
//! Bevy's `ContrastAdaptiveSharpening` runs AMD's robust CAS at one strength over the whole frame.
//! Under TAA the river is reactive (`river_mv.rs`): each wet pixel shows its own frame whole, so
//! sharpening there adds single-pixel crawl that no history averages, and the river measured best
//! near 0.3. The sakura and the grass go through TAA's blend and wanted about 0.9 to keep SMAA's
//! detail (`docs/research/2026-12-16-margin.md`). This pass is a copy of Bevy 0.20.1's CAS node and
//! shader (`bevy_anti_alias/src/contrast_adaptive_sharpening/`) that also reads the motion vector
//! prepass: the river's prepass copy writes a motion of 4 screen widths there, which nothing else
//! does, so the river's pixels are known without a mask pass of their own. Each pixel blends the
//! two strengths by the river's share of its five-pixel cross (`assets/shaders/river_cas_rcas.wesl`).
//!
//! It runs only on the main camera under `--aa taa` (`aa.rs` inserts `RiverCas` in place of
//! Bevy's component); DLSS keeps Bevy's CAS, and SMAA sharpens nothing. `--cas-mask` tints the
//! mask red, to check it. See `docs/research/2026-12-16-rcas.md`.

use std::collections::HashMap;

use bevy::{
    anti_alias::{contrast_adaptive_sharpening::cas, fxaa::fxaa, smaa::smaa},
    core_pipeline::{Core3d, Core3dSystems, FullscreenShader, prepass::ViewPrepassTextures},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{sampler, texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::{ExtractedView, ViewTarget},
    },
};

/// The sharpening's strengths, 0 to 1, on the camera that wants it. Also the shader's uniform.
#[derive(Component, Clone, Copy, Default, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
pub struct RiverCas {
    /// On the river's pixels.
    pub river: f32,
    /// Everywhere else.
    pub rest: f32,
    /// 1 tints the river's mask red.
    pub debug: f32,
    pub pad: f32,
}

pub struct RiverCasPlugin;

impl Plugin for RiverCasPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<RiverCas>::default(),
            UniformComponentPlugin::<RiverCas>::default(),
        ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(Render, prepare_pipelines.in_set(RenderSystems::Prepare))
            // Where Bevy's CAS runs: after tonemapping and the one-frame anti-aliasing.
            .add_systems(
                Core3d,
                river_cas
                    .after(fxaa)
                    .after(smaa)
                    .after(cas)
                    .in_set(Core3dSystems::PostProcess),
            );
    }
}

#[derive(Resource)]
struct RiverCasPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    shader: Handle<bevy::shader::Shader>,
    vertex: VertexState,
    /// One pipeline per target format.
    ids: HashMap<TextureFormat, CachedRenderPipelineId>,
}

/// The view's pipeline, for its target format.
#[derive(Component)]
struct ViewRiverCasPipeline(CachedRenderPipelineId);

fn init_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    fullscreen_shader: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "river_cas_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<RiverCas>(true),
                // The motion vectors, read with `textureLoad`.
                texture_2d(TextureSampleType::Float { filterable: false }),
            ),
        ),
    );
    commands.insert_resource(RiverCasPipeline {
        layout,
        sampler: render_device.create_sampler(&SamplerDescriptor::default()),
        shader: asset_server.load("shaders/river_cas_rcas.wesl"),
        vertex: fullscreen_shader.to_vertex_state(),
        ids: HashMap::new(),
    });
}

fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipeline: ResMut<RiverCasPipeline>,
    views: Query<(Entity, &ExtractedView), With<RiverCas>>,
) {
    for (entity, view) in &views {
        let format = view.target_format;
        let p = &mut *pipeline;
        let id = *p.ids.entry(format).or_insert_with(|| {
            pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some("river_cas".into()),
                layout: vec![p.layout.clone()],
                vertex: p.vertex.clone(),
                fragment: Some(FragmentState {
                    shader: p.shader.clone(),
                    targets: vec![Some(ColorTargetState {
                        format,
                        blend: None,
                        write_mask: ColorWrites::ALL,
                    })],
                    ..default()
                }),
                ..default()
            })
        });
        commands.entity(entity).insert(ViewRiverCasPipeline(id));
    }
}

fn river_cas(
    view: ViewQuery<
        (
            &ViewTarget,
            &ViewRiverCasPipeline,
            &DynamicUniformIndex<RiverCas>,
            &ViewPrepassTextures,
        ),
        With<ExtractedView>,
    >,
    pipeline: Res<RiverCasPipeline>,
    pipeline_cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<RiverCas>>,
    mut ctx: RenderContext,
) {
    let (target, view_pipeline, uniform_index, prepass) = view.into_inner();
    let Some(uniforms_binding) = uniforms.binding() else {
        return;
    };
    let Some(motion) = prepass.motion_vectors_view() else {
        return;
    };
    let Some(render_pipeline) = pipeline_cache.get_render_pipeline(view_pipeline.0) else {
        return;
    };
    let post = target.post_process_write();
    // Made each frame: the source flips between the view's two main textures, and the prepass
    // textures come from Bevy's texture cache.
    let bind_group = ctx.render_device().create_bind_group(
        "river_cas_bind_group",
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((post.source, &pipeline.sampler, uniforms_binding, motion)),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "river_cas");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("river_cas"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: post.destination,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        let pass_span = diagnostics.pass_span(&mut pass, "river_cas");
        pass.set_pipeline(render_pipeline);
        pass.set_bind_group(0, &bind_group, &[uniform_index.index()]);
        pass.draw(0..3, 0..1);
        pass_span.end(&mut pass);
    }
    time_span.end(ctx.command_encoder());
}
