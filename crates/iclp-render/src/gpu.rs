// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{RectInstance, Scene};

/// Where the camera is: what the canvas shows and how big it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewParams {
    /// World position (database units) at the centre of the canvas.
    pub center: [f64; 2],
    /// Logical pixels (points) per database unit.
    pub points_per_dbu: f64,
    /// Canvas size in physical pixels.
    pub size_px: [f32; 2],
    /// Physical pixels per logical point (2 on a typical HiDPI screen).
    pub pixels_per_point: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ViewUniform {
    offset: [f32; 2],
    viewport: [f32; 2],
    scale: f32,
    ppp: f32,
    linear_output: u32,
    _pad: u32,
}

/// Draws a [`Scene`] with one instanced draw call.
#[derive(Debug)]
pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instances: Option<wgpu::Buffer>,
    count: u32,
    origin: [i64; 2],
    linear_output: bool,
}

impl Renderer {
    /// Builds the pipeline for render targets of `format` with `samples`
    /// samples per pixel (1 without multisampling).
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("iclp layout shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("layout.wgsl").into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("iclp view"),
            size: std::mem::size_of::<ViewUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("iclp view layout"),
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("iclp view bind group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("iclp layout pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32,
                offset: 16,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32,
                offset: 20,
                shader_location: 2,
            },
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("iclp layout pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<RectInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: samples.max(1),
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Renderer {
            pipeline,
            uniform,
            bind_group,
            instances: None,
            count: 0,
            origin: [0, 0],
            linear_output: format.is_srgb(),
        }
    }

    /// Uploads a scene, replacing the previous one.
    pub fn set_scene(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) {
        let bytes: &[u8] = bytemuck::cast_slice(scene.instances());
        self.origin = scene.origin();
        self.count = scene.len() as u32;
        if bytes.is_empty() {
            return;
        }
        let fits = self
            .instances
            .as_ref()
            .is_some_and(|b| b.size() >= bytes.len() as u64);
        if !fits {
            // Grow with headroom so small additions don't reallocate.
            let size = (bytes.len() as u64 * 3 / 2).max(4096).next_multiple_of(4);
            self.instances = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("iclp rectangles"),
                size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(self.instances.as_ref().expect("just created"), 0, bytes);
    }

    /// Updates the camera. Cheap: call it every frame.
    pub fn set_view(&self, queue: &wgpu::Queue, view: &ViewParams) {
        let scale = view.points_per_dbu * f64::from(view.pixels_per_point);
        let u = ViewUniform {
            // Computed in f64 so a far-away view centre loses no precision.
            offset: [
                ((self.origin[0] as f64 - view.center[0]) * scale) as f32,
                ((self.origin[1] as f64 - view.center[1]) * scale) as f32,
            ],
            viewport: view.size_px,
            scale: scale as f32,
            ppp: view.pixels_per_point,
            linear_output: u32::from(self.linear_output),
            _pad: 0,
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
    }

    /// Records the draw call into a render pass.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(buffer) = &self.instances else {
            return;
        };
        if self.count == 0 {
            return;
        }
        let used = u64::from(self.count) * std::mem::size_of::<RectInstance>() as u64;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..used));
        pass.draw(0..6, 0..self.count);
    }

    /// Number of rectangles currently uploaded.
    pub fn len(&self) -> u32 {
        self.count
    }

    /// True if nothing is uploaded.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}
