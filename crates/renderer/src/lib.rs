//! Native GPU viewport renderer built on wgpu with the Direct3D 12 backend
//! (Vulkan as optional fallback). Owns its own swapchain surface attached to a
//! Win32 child window, or renders to offscreen textures for screenshots.

use bytemuck::{Pod, Zeroable};
use ca_geometry::{Mat4, Vec3};
use ca_viewport::Camera;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WindowsDisplayHandle};
use std::num::NonZeroIsize;
use wgpu::util::DeviceExt;

const SHADOW_SIZE: u32 = 2048;

#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub wireframe: bool,
    pub hidden_line: bool,
    pub xray: bool,
    pub shadows: bool,
    pub section: Option<[f32; 4]>,
    pub show_grid: bool,
    pub background: [f32; 3],
    pub ground: [f32; 3],
    pub grid_color: [f32; 3],
    pub grid_major: [f32; 3],
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            wireframe: false,
            hidden_line: false,
            xray: false,
            shadows: true,
            section: None,
            show_grid: true,
            background: [0.118, 0.125, 0.137],
            ground: [0.153, 0.161, 0.176],
            grid_color: [0.24, 0.255, 0.28],
            grid_major: [0.33, 0.35, 0.39],
        }
    }
}

impl RenderOptions {
    pub fn apply_theme(&mut self, light: bool) {
        if self.hidden_line {
            self.background = [0.92, 0.915, 0.90];
            self.ground = [0.88, 0.875, 0.86];
            self.grid_color = [0.80, 0.79, 0.77];
            self.grid_major = [0.68, 0.67, 0.65];
        } else if light {
            self.background = [0.86, 0.875, 0.89];
            self.ground = [0.80, 0.815, 0.83];
            self.grid_color = [0.72, 0.735, 0.75];
            self.grid_major = [0.60, 0.615, 0.64];
        } else {
            self.background = [0.118, 0.125, 0.137];
            self.ground = [0.153, 0.161, 0.176];
            self.grid_color = [0.24, 0.255, 0.28];
            self.grid_major = [0.33, 0.35, 0.39];
        }
    }
}

pub struct DrawItem {
    pub id: u32,
    /// Interleaved position + normal (6 floats per vertex).
    pub vertices: Vec<f32>,
    pub indices: Vec<u32>,
    /// Flat line vertex data: position (3) + color (4) per vertex.
    pub edge_positions: Vec<[f32; 3]>,
    pub model: Mat4,
    pub color: [f32; 4],
    pub selected: bool,
    pub visible: bool,
    pub is_ground: bool,
    pub bounds: Option<(Vec3, Vec3)>,
}

pub struct SceneFrame {
    pub items: Vec<DrawItem>,
    pub camera: Camera,
    pub options: RenderOptions,
}

#[derive(Clone, Debug, Default)]
pub struct RenderStats {
    pub drawn: usize,
    pub culled: usize,
    pub triangles: usize,
}

#[derive(Clone, Debug)]
pub struct GpuInfo {
    pub adapter_name: String,
    pub backend: String,
    pub driver: String,
    pub color_format: String,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshVertex {
    pos: [f32; 3],
    normal: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    light_dir: [f32; 4],
    section: [f32; 4],
    flags: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjectU {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    params: [f32; 4],
}

const SHADER: &str = r#"
struct Globals {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    section: vec4<f32>,
    flags: vec4<f32>,
    params: vec4<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_smp: sampler_comparison;

struct Obj {
    model: mat4x4<f32>,
    color: vec4<f32>,
    params: vec4<f32>,
};
@group(1) @binding(0) var<uniform> obj: Obj;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

@vertex
fn vs_main(v: VIn) -> VOut {
    var out: VOut;
    let world = obj.model * vec4<f32>(v.pos, 1.0);
    out.world = world.xyz;
    out.normal = normalize((obj.model * vec4<f32>(v.normal, 0.0)).xyz);
    out.clip = g.view_proj * world;
    return out;
}

@vertex
fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return g.light_vp * obj.model * vec4<f32>(v.pos, 1.0);
}

fn shadow_factor(world: vec3<f32>) -> f32 {
    let p = g.light_vp * vec4<f32>(world, 1.0);
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let texel = g.params.x;
    var sum = 0.0;
    for (var y = -1; y <= 1; y = y + 1) {
        for (var x = -1; x <= 1; x = x + 1) {
            let o = vec2<f32>(f32(x), f32(y)) * texel * 1.3;
            sum = sum + textureSampleCompare(shadow_tex, shadow_smp, uv + o, ndc.z - 0.0012);
        }
    }
    return sum / 9.0;
}

@fragment
fn fs_main(v: VOut) -> @location(0) vec4<f32> {
    if (g.flags.x > 0.5 && dot(v.world, g.section.xyz) - g.section.w > 0.0) {
        discard;
    }
    var base = obj.color.rgb;
    let hidden = g.flags.w > 0.5 && g.flags.w < 1.5;
    if (hidden) {
        base = vec3<f32>(0.94, 0.94, 0.93);
    }
    let n = normalize(v.normal);
    let l = normalize(g.light_dir.xyz);
    let ndl = max(dot(n, l), 0.0);
    let sky = 0.5 + 0.5 * n.y;
    var shade = 0.34 + 0.14 * sky + 0.62 * ndl;
    if (hidden) {
        shade = 0.80 + 0.20 * ndl;
    }
    var lit = base * shade;
    if (g.flags.z > 0.5 && obj.params.z < 0.5) {
        let sf = shadow_factor(v.world);
        lit = lit * mix(0.52, 1.0, sf);
    } else if (g.flags.z > 0.5) {
        let sf = shadow_factor(v.world);
        lit = lit * mix(0.62, 1.0, sf);
    }
    if (obj.params.x > 0.5) {
        lit = mix(lit, vec3<f32>(1.0, 0.56, 0.16), 0.45);
    }
    var alpha = obj.color.a;
    if (obj.params.y > 0.0) {
        alpha = obj.params.y;
    }
    return vec4<f32>(lit, alpha);
}

struct LIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_line(v: LIn) -> LOut {
    var out: LOut;
    let world = obj.model * vec4<f32>(v.pos, 1.0);
    out.world = world.xyz;
    out.clip = g.view_proj * world;
    out.color = v.color;
    return out;
}

@fragment
fn fs_line(v: LOut) -> @location(0) vec4<f32> {
    if (g.flags.x > 0.5 && dot(v.world, g.section.xyz) - g.section.w > 0.0) {
        discard;
    }
    return v.color;
}
"#;

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    color_format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    globals_layout: wgpu::BindGroupLayout,
    shadow_globals_layout: wgpu::BindGroupLayout,
    obj_layout: wgpu::BindGroupLayout,
    main_pipeline: wgpu::RenderPipeline,
    xray_pipeline: wgpu::RenderPipeline,
    wire_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    depth: Option<(u32, u32, wgpu::TextureView)>,
    gpu: GpuInfo,
    pub stats: RenderStats,
}

fn mat_to_cols(m: &Mat4) -> [[f32; 4]; 4] {
    [
        [m.m[0], m.m[1], m.m[2], m.m[3]],
        [m.m[4], m.m[5], m.m[6], m.m[7]],
        [m.m[8], m.m[9], m.m[10], m.m[11]],
        [m.m[12], m.m[13], m.m[14], m.m[15]],
    ]
}

impl Renderer {
    pub fn new(hwnd: Option<isize>, width: u32, height: u32) -> Result<Renderer, String> {
        let width = width.max(1);
        let height = height.max(1);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: Default::default(),
            backend_options: Default::default(),
            display: None,
        });

        let surface = if let Some(hwnd) = hwnd {
            let nz = NonZeroIsize::new(hwnd).ok_or("invalid window handle")?;
            let handle = raw_window_handle::Win32WindowHandle::new(nz);
            let target = wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
                raw_window_handle: RawWindowHandle::Win32(handle),
            };
            // Safety: the HWND belongs to the application's live window, which
            // outlives the surface held by this renderer.
            Some(
                unsafe { instance.create_surface_unsafe(target) }
                    .map_err(|e| format!("could not create GPU surface: {e}"))?,
            )
        } else {
            None
        };

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface.as_ref(),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("no compatible GPU adapter found: {e}"))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("SketchCraft 3D device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| format!("could not create GPU device: {e}"))?;

        let info = adapter.get_info();
        let backend = format!("{:?}", info.backend);

        let color_format = if surface.is_some() {
            let caps = surface.as_ref().unwrap().get_capabilities(&adapter);
            let pick = [
                wgpu::TextureFormat::Bgra8Unorm,
                wgpu::TextureFormat::Rgba8Unorm,
            ]
            .into_iter()
            .find(|f| caps.formats.contains(f))
            .unwrap_or(caps.formats[0]);
            let mut cfg = surface
                .as_ref()
                .unwrap()
                .get_default_config(&adapter, width, height)
                .ok_or("surface is not supported by the selected adapter")?;
            cfg.format = pick;
            cfg.present_mode = wgpu::PresentMode::AutoVsync;
            cfg.width = width;
            cfg.height = height;
            surface.as_ref().unwrap().configure(&device, &cfg);
            let format_name = format!("{:?}", pick);
            let mut renderer = Self::build(
                device, queue, Some(surface.unwrap()), Some(cfg), pick, width, height, instance,
            );
            renderer.gpu = GpuInfo {
                adapter_name: info.name.clone(),
                backend,
                driver: info.driver.clone(),
                color_format: format_name,
            };
            return Ok(renderer);
        } else {
            wgpu::TextureFormat::Bgra8Unorm
        };

        let mut renderer = Self::build(
            device, queue, None, None, color_format, width, height, instance,
        );
        renderer.gpu = GpuInfo {
            adapter_name: info.name.clone(),
            backend,
            driver: info.driver.clone(),
            color_format: format!("{:?}", color_format),
        };
        Ok(renderer)
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        device: wgpu::Device,
        queue: wgpu::Queue,
        surface: Option<wgpu::Surface<'static>>,
        config: Option<wgpu::SurfaceConfiguration>,
        color_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        _instance: wgpu::Instance,
    ) -> Renderer {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("SketchCraft 3D shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let obj_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("object layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewport pipeline layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&obj_layout)],
            immediate_size: 0,
        });
        // The shadow pass must not sample the shadow map it is rendering into,
        // so it uses a globals layout without the texture/sampler bindings.
        let shadow_globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow globals layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let shadow_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow pipeline layout"),
            bind_group_layouts: &[Some(&shadow_globals_layout), Some(&obj_layout)],
            immediate_size: 0,
        });

        let mesh_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<MeshVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
            ],
        };
        let line_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 12,
                    shader_location: 1,
                },
            ],
        };
        let mesh_target = [Some(wgpu::ColorTargetState {
            format: color_format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let blend_target = [Some(wgpu::ColorTargetState {
            format: color_format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];

        let make_pipeline = |label: &str,
                             vs: &str,
                             fs: Option<&str>,
                             buffers: Vec<Option<wgpu::VertexBufferLayout>>,
                             target: &[Option<wgpu::ColorTargetState>],
                             topology: wgpu::PrimitiveTopology,
                             depth_write: bool,
                             bias: wgpu::DepthBiasState,
                             layout: &wgpu::PipelineLayout| {
            let fragment = fs.map(|entry| wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: target,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias,
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment,
                multiview_mask: None,
                cache: None,
            })
        };

        let no_bias = wgpu::DepthBiasState::default();
        let line_bias = wgpu::DepthBiasState {
            constant: -2,
            slope_scale: -1.0,
            clamp: 0.0,
        };
        let main_pipeline = make_pipeline(
            "mesh opaque",
            "vs_main",
            Some("fs_main"),
            vec![Some(mesh_layout.clone())],
            &mesh_target,
            wgpu::PrimitiveTopology::TriangleList,
            true,
            no_bias,
            &pipeline_layout,
        );
        let xray_pipeline = make_pipeline(
            "mesh xray",
            "vs_main",
            Some("fs_main"),
            vec![Some(mesh_layout.clone())],
            &blend_target,
            wgpu::PrimitiveTopology::TriangleList,
            false,
            no_bias,
            &pipeline_layout,
        );
        let wire_pipeline = make_pipeline(
            "mesh wireframe",
            "vs_line",
            Some("fs_line"),
            vec![Some(line_layout.clone())],
            &mesh_target,
            wgpu::PrimitiveTopology::LineList,
            true,
            no_bias,
            &pipeline_layout,
        );
        let line_pipeline = make_pipeline(
            "lines",
            "vs_line",
            Some("fs_line"),
            vec![Some(line_layout.clone())],
            &mesh_target,
            wgpu::PrimitiveTopology::LineList,
            false,
            no_bias,
            &pipeline_layout,
        );
        let shadow_pipeline = make_pipeline(
            "shadow",
            "vs_shadow",
            None,
            vec![Some(mesh_layout.clone())],
            &[],
            wgpu::PrimitiveTopology::TriangleList,
            true,
            no_bias,
            &shadow_pipeline_layout,
        );

        // Shadow map resources.
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d {
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::Less),
            ..Default::default()
        });

        Renderer {
            device,
            queue,
            surface,
            config,
            color_format,
            width,
            height,
            globals_layout,
            shadow_globals_layout,
            obj_layout,
            main_pipeline,
            xray_pipeline,
            wire_pipeline,
            line_pipeline,
            shadow_pipeline,
            shadow_view,
            shadow_sampler,
            depth: None,
            gpu: GpuInfo {
                adapter_name: String::new(),
                backend: String::new(),
                driver: String::new(),
                color_format: String::new(),
            },
            stats: RenderStats::default(),
        }
    }

    pub fn gpu_info(&self) -> &GpuInfo {
        &self.gpu
    }

    pub fn has_surface(&self) -> bool {
        self.surface.is_some()
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.width && height == self.height {
            return;
        }
        self.width = width;
        self.height = height;
        if let (Some(surface), Some(cfg)) = (self.surface.as_ref(), self.config.as_mut()) {
            cfg.width = width;
            cfg.height = height;
            surface.configure(&self.device, cfg);
        }
    }

    fn ensure_depth(&mut self, width: u32, height: u32) -> wgpu::TextureView {
        if let Some((w, h, view)) = &self.depth {
            if *w == width && *h == height {
                return view.clone();
            }
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.depth = Some((width, height, view.clone()));
        view
    }

    /// Render one frame to the on-screen swapchain surface.
    pub fn render_surface(&mut self, frame: &SceneFrame) -> Result<(), String> {
        let output = {
            let surface = self.surface.as_ref().ok_or("renderer has no window surface")?;
            let mut got = surface.get_current_texture();
            match got {
                wgpu::CurrentSurfaceTexture::Success(o)
                | wgpu::CurrentSurfaceTexture::Suboptimal(o) => o,
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    if let Some(cfg) = self.config.as_ref() {
                        surface.configure(&self.device, cfg);
                    }
                    got = surface.get_current_texture();
                    match got {
                        wgpu::CurrentSurfaceTexture::Success(o)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(o) => o,
                        _ => return Err("GPU surface is not ready yet".to_string()),
                    }
                }
                _ => return Err("GPU surface is occluded or not ready".to_string()),
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.render_to_view(frame, &view, self.width, self.height);
        self.queue.present(output);
        Ok(())
    }

    /// Render to an offscreen texture and return BGRA8 pixels (top-down rows).
    pub fn render_offscreen(
        &mut self,
        frame: &SceneFrame,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let width = width.max(1);
        let height = height.max(1);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.render_to_view(frame, &view, width, height);

        let unpadded = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = ((unpadded + align - 1) / align) * align;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded as u64) * (height as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|e| format!("GPU readback channel closed: {e}"))?
            .map_err(|e| format!("GPU readback failed: {e}"))?;
        let data = slice
            .get_mapped_range()
            .map_err(|e| format!("GPU readback map failed: {e}"))?;
        let mut out = Vec::with_capacity((unpadded * height) as usize);
        for row in 0..height {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        buffer.unmap();
        // The selected format is Bgra8Unorm, so pixels are already BGRA.
        // If the surface format is RGBA, swap channels for the GDI DIB.
        if self.color_format == wgpu::TextureFormat::Rgba8Unorm
            || self.color_format == wgpu::TextureFormat::Rgba8UnormSrgb
        {
            for px in out.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
        }
        Ok(out)
    }

    fn render_to_view(
        &mut self,
        frame: &SceneFrame,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let aspect = width as f32 / height.max(1) as f32;
        let view_proj = frame.camera.view_proj(aspect);
        let eye = frame.camera.eye();

        // Directional light from the upper front-left.
        let light_to_scene = Vec3::new(0.42, -0.82, 0.38).normalized();
        let light_dir = -light_to_scene;
        let light_center = Vec3::new(0.0, 2.0, 0.0);
        let light_vp = Mat4::ortho_rh_zo(-26.0, 26.0, -26.0, 26.0, 0.1, 120.0).mul(
            Mat4::look_at_rh(light_center - light_to_scene * 45.0, light_center, Vec3::Y),
        );

        let opts = &frame.options;
        let mode = if opts.wireframe {
            2.0
        } else if opts.hidden_line {
            1.0
        } else {
            0.0
        };
        let flags = [
            if opts.section.is_some() { 1.0 } else { 0.0 },
            if opts.xray { 1.0 } else { 0.0 },
            if opts.shadows { 1.0 } else { 0.0 },
            mode,
        ];
        let section = opts.section.unwrap_or([0.0, 1.0, 0.0, 0.0]);
        let globals = Globals {
            view_proj: mat_to_cols(&view_proj),
            light_vp: mat_to_cols(&light_vp),
            camera_pos: [eye.x, eye.y, eye.z, 1.0],
            light_dir: [light_dir.x, light_dir.y, light_dir.z, 0.0],
            section,
            flags,
            params: [1.0 / SHADOW_SIZE as f32, width as f32, height as f32, 0.0],
        };
        let globals_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("globals"),
                contents: bytemuck::bytes_of(&globals),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let shadow_globals_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow globals bind group"),
            layout: &self.shadow_globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            }],
        });
        let globals_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bind group"),
            layout: &self.globals_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                },
            ],
        });

        let depth_view = self.ensure_depth(width, height);

        // Per-item GPU buffers and bind groups.
        struct Prepared<'a> {
            item: &'a DrawItem,
            vbuf: wgpu::Buffer,
            ibuf: wgpu::Buffer,
            lbuf: Option<wgpu::Buffer>,
            line_count: u32,
            _wire_vbuf: Option<wgpu::Buffer>,
            wire_count: u32,
            obj_bg: wgpu::BindGroup,
            visible: bool,
            xray: bool,
            tri_count: u32,
        }
        let mut prepared: Vec<Prepared> = Vec::new();
        let mut culled = 0usize;
        let mut drawn = 0usize;
        let mut triangles = 0usize;
        let mode_wire = opts.wireframe;

        for item in &frame.items {
            if !item.visible || item.vertices.is_empty() || item.indices.is_empty() {
                continue;
            }
            if !item.is_ground && !in_frustum(&view_proj, item.bounds, &item.model) {
                culled += 1;
                continue;
            }
            let mesh_verts: Vec<MeshVertex> = item
                .vertices
                .chunks_exact(6)
                .map(|c| MeshVertex {
                    pos: [c[0], c[1], c[2]],
                    normal: [c[3], c[4], c[5]],
                })
                .collect();
            let vbuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("mesh vertices"),
                    contents: bytemuck::cast_slice(&mesh_verts),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let ibuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("mesh indices"),
                    contents: bytemuck::cast_slice(&item.indices),
                    usage: wgpu::BufferUsages::INDEX,
                });

            let force_xray = opts.xray && !item.is_ground;
            let alpha = if force_xray { 0.34 } else { item.color[3] };
            let item_xray = alpha < 0.985 && !item.is_ground;
            let wire_edge_color: [f32; 4] = if item.selected {
                [1.0, 0.63, 0.22, 1.0]
            } else if mode_wire {
                [
                    (item.color[0] * 1.15).min(1.0),
                    (item.color[1] * 1.15).min(1.0),
                    (item.color[2] * 1.15).min(1.0),
                    1.0,
                ]
            } else if opts.hidden_line {
                [0.10, 0.10, 0.11, 1.0]
            } else {
                [0.07, 0.08, 0.10, 1.0]
            };

            // Wireframe line list built from triangle edges (deduplicated by
            // using polygon edges from the source is not available here, so use
            // the triangle edges; visually identical for the mesh kernel).
            let mut wire_colors: Vec<[f32; 4]> = Vec::new();
            let edge_count = item.edge_positions.len();
            let mut wire_vert_data: Vec<LineVertex> = Vec::with_capacity(edge_count + edge_count * 2);
            if item.selected && !item.edge_positions.is_empty() {
                // Selected objects draw all polygon edges in the accent colour.
                for p in &item.edge_positions {
                    if wire_colors.is_empty() {
                        wire_colors.push(wire_edge_color);
                    }
                    wire_vert_data.push(LineVertex {
                        pos: *p,
                        color: wire_edge_color,
                    });
                }
            } else if !item.edge_positions.is_empty() {
                for p in &item.edge_positions {
                    wire_vert_data.push(LineVertex {
                        pos: *p,
                        color: wire_edge_color,
                    });
                }
            }
            let line_count = wire_vert_data.len() as u32;
            let lbuf = if line_count > 0 {
                Some(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("line vertices"),
                    contents: bytemuck::cast_slice(&wire_vert_data),
                    usage: wgpu::BufferUsages::VERTEX,
                }))
            } else {
                None
            };

            // Wireframe mode draws triangle-edge lines with object colour.
            let mut wire_tri_data: Vec<LineVertex> = Vec::new();
            if mode_wire {
                let edge_color = wire_edge_color;
                for tri in item.indices.chunks_exact(3) {
                    for &(a, b) in &[(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                        for idx in [a, b] {
                            let base = idx as usize * 6;
                            if base + 2 < item.vertices.len() {
                                wire_tri_data.push(LineVertex {
                                    pos: [
                                        item.vertices[base],
                                        item.vertices[base + 1],
                                        item.vertices[base + 2],
                                    ],
                                    color: edge_color,
                                });
                            }
                        }
                    }
                }
            }
            let wire_count = wire_tri_data.len() as u32;
            let wire_vbuf = if wire_count > 0 {
                Some(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("wire vertices"),
                    contents: bytemuck::cast_slice(&wire_tri_data),
                    usage: wgpu::BufferUsages::VERTEX,
                }))
            } else {
                None
            };

            let obj_u = ObjectU {
                model: mat_to_cols(&item.model),
                color: item.color,
                params: [
                    if item.selected { 1.0 } else { 0.0 },
                    if force_xray { alpha } else { 0.0 },
                    if item.is_ground { 1.0 } else { 0.0 },
                    0.0,
                ],
            };
            let obuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("object uniform"),
                    contents: bytemuck::bytes_of(&obj_u),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let obj_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("object bind group"),
                layout: &self.obj_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: obuf.as_entire_binding(),
                }],
            });

            let tri_count = if mode_wire { 0 } else { item.indices.len() as u32 };
            if !mode_wire {
                drawn += 1;
                triangles += item.indices.len() / 3;
            }
            prepared.push(Prepared {
                item,
                vbuf,
                ibuf,
                lbuf,
                line_count,
                _wire_vbuf: wire_vbuf,
                wire_count,
                obj_bg,
                visible: !mode_wire || item.selected || item.is_ground,
                xray: item_xray || force_xray,
                tri_count,
            });
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame encoder"),
            });

        let shadows_on = opts.shadows;
        // Pass 1: shadow depth map.
        if shadows_on {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &shadow_globals_bg, &[]);
            for p in &prepared {
                if p.item.is_ground || p.tri_count == 0 || p.xray {
                    continue;
                }
                pass.set_bind_group(1, &p.obj_bg, &[]);
                pass.set_vertex_buffer(0, p.vbuf.slice(..));
                pass.set_index_buffer(p.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..p.tri_count, 0, 0..1);
            }
        }

        // Pass 2: main colour pass.
        {
            let bg = opts.background;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg[0] as f64,
                            g: bg[1] as f64,
                            b: bg[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &globals_bg, &[]);

            // Opaque triangles.
            if !mode_wire {
                pass.set_pipeline(&self.main_pipeline);
                for p in &prepared {
                    if p.tri_count == 0 || p.xray {
                        continue;
                    }
                    pass.set_bind_group(1, &p.obj_bg, &[]);
                    pass.set_vertex_buffer(0, p.vbuf.slice(..));
                    pass.set_index_buffer(p.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..p.tri_count, 0, 0..1);
                }
                // Transparent / x-ray geometry.
                if prepared.iter().any(|p| p.tri_count > 0 && p.xray) {
                    pass.set_pipeline(&self.xray_pipeline);
                    for p in &prepared {
                        if p.tri_count == 0 || !p.xray {
                            continue;
                        }
                        pass.set_bind_group(1, &p.obj_bg, &[]);
                        pass.set_vertex_buffer(0, p.vbuf.slice(..));
                        pass.set_index_buffer(p.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..p.tri_count, 0, 0..1);
                    }
                }
                // Polygon edge overlay.
                if !opts.hidden_line || true {
                    pass.set_pipeline(&self.line_pipeline);
                    for p in &prepared {
                        if p.line_count == 0 || p.xray {
                            continue;
                        }
                        pass.set_bind_group(1, &p.obj_bg, &[]);
                        pass.set_vertex_buffer(0, p.lbuf.as_ref().unwrap().slice(..));
                        pass.draw(0..p.line_count, 0..1);
                    }
                }
            } else {
                // Wireframe-only mode.
                pass.set_pipeline(&self.wire_pipeline);
                for p in &prepared {
                    if p.wire_count == 0 {
                        continue;
                    }
                    pass.set_bind_group(1, &p.obj_bg, &[]);
                    pass.set_vertex_buffer(0, p._wire_vbuf.as_ref().unwrap().slice(..));
                    pass.draw(0..p.wire_count, 0..1);
                }
            }

            // Grid and world axes: drawn with identity transform.
            if opts.show_grid && !opts.hidden_line {
                let grid = build_grid(opts);
                if !grid.is_empty() {
                    let gbuf = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("grid"),
                            contents: bytemuck::cast_slice(&grid),
                            usage: wgpu::BufferUsages::VERTEX,
                        });
                    let ident = ObjectU {
                        model: mat_to_cols(&Mat4::IDENTITY),
                        color: [1.0, 1.0, 1.0, 1.0],
                        params: [0.0, 0.0, 0.0, 0.0],
                    };
                    let ibuf = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("identity uniform"),
                            contents: bytemuck::bytes_of(&ident),
                            usage: wgpu::BufferUsages::UNIFORM,
                        });
                    let ibg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("identity bind group"),
                        layout: &self.obj_layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: ibuf.as_entire_binding(),
                        }],
                    });
                    pass.set_pipeline(&self.line_pipeline);
                    pass.set_bind_group(1, &ibg, &[]);
                    pass.set_vertex_buffer(0, gbuf.slice(..));
                    pass.draw(0..grid.len() as u32, 0..1);
                }
            }
        }

        self.queue.submit(Some(encoder.finish()));
        self.stats = RenderStats {
            drawn,
            culled,
            triangles,
        };
    }
}

fn build_grid(opts: &RenderOptions) -> Vec<LineVertex> {
    let mut v = Vec::new();
    let half = 24i32;
    for i in -half..=half {
        let f = i as f32;
        let is_major = i % 5 == 0;
        let c = if is_major { opts.grid_major } else { opts.grid_color };
        if i != 0 {
            let col = [c[0], c[1], c[2], 0.85];
            v.push(LineVertex {
                pos: [f, 0.0, -half as f32],
                color: col,
            });
            v.push(LineVertex {
                pos: [f, 0.0, half as f32],
                color: col,
            });
            v.push(LineVertex {
                pos: [-half as f32, 0.0, f],
                color: col,
            });
            v.push(LineVertex {
                pos: [half as f32, 0.0, f],
                color: col,
            });
        }
    }
    // World axes: X red, Y green, Z blue.
    let axes = [
        ([-half as f32, 0.004, 0.0], [half as f32, 0.004, 0.0], [0.86, 0.28, 0.25, 1.0]),
        ([0.0, 0.0, -half as f32], [0.0, 0.0, half as f32], [0.28, 0.62, 0.92, 1.0]),
        ([0.0, 0.0, 0.0], [0.0, 4.0, 0.0], [0.36, 0.76, 0.40, 1.0]),
    ];
    for (a, b, col) in axes {
        v.push(LineVertex { pos: a, color: col });
        v.push(LineVertex { pos: b, color: col });
    }
    v
}

fn in_frustum(vp: &Mat4, bounds: Option<(Vec3, Vec3)>, model: &Mat4) -> bool {
    let (lo, hi) = match bounds {
        Some(b) => b,
        None => return true,
    };
    let mut wlo = Vec3::splat(f32::MAX);
    let mut whi = Vec3::splat(f32::MIN);
    for &x in &[lo.x, hi.x] {
        for &y in &[lo.y, hi.y] {
            for &z in &[lo.z, hi.z] {
                let p = model.transform_point(Vec3::new(x, y, z));
                wlo = wlo.min(p);
                whi = whi.max(p);
            }
        }
    }
    let corners = [
        Vec3::new(wlo.x, wlo.y, wlo.z),
        Vec3::new(whi.x, wlo.y, wlo.z),
        Vec3::new(wlo.x, whi.y, wlo.z),
        Vec3::new(whi.x, whi.y, wlo.z),
        Vec3::new(wlo.x, wlo.y, whi.z),
        Vec3::new(whi.x, wlo.y, whi.z),
        Vec3::new(wlo.x, whi.y, whi.z),
        Vec3::new(whi.x, whi.y, whi.z),
    ];
    // Clip-space frustum test (works for any affine view-projection).
    let planes = [
        [vp.m[3] + vp.m[0], vp.m[7] + vp.m[4], vp.m[11] + vp.m[8], vp.m[15] + vp.m[12]],
        [vp.m[3] - vp.m[0], vp.m[7] - vp.m[4], vp.m[11] - vp.m[8], vp.m[15] - vp.m[12]],
        [vp.m[3] + vp.m[1], vp.m[7] + vp.m[5], vp.m[11] + vp.m[9], vp.m[15] + vp.m[13]],
        [vp.m[3] - vp.m[1], vp.m[7] - vp.m[5], vp.m[11] - vp.m[9], vp.m[15] - vp.m[13]],
    ];
    for pl in planes {
        let mut outside = 0;
        for c in corners {
            let d = pl[0] * c.x + pl[1] * c.y + pl[2] * c.z + pl[3];
            if d < 0.0 {
                outside += 1;
            }
        }
        if outside == 8 {
            return false;
        }
    }
    true
}
