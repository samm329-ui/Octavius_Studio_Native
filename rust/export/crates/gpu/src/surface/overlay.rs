use super::GpuDevice;

/// Geometry in project-canvas coordinates. Colors are straight sRGB.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OverlayShape {
    Line {
        points: [f32; 4],
        width: f32,
        color: [f32; 4],
        dash: Option<[f32; 2]>,
    },
    Rect {
        rect: [f32; 4],
        color: [f32; 4],
    },
    Circle {
        center: [f32; 2],
        radius: f32,
        color: [f32; 4],
    },
    Ring {
        center: [f32; 2],
        radius: f32,
        width: f32,
        color: [f32; 4],
    },
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct SurfaceOverlay {
    pub canvas: [f32; 2],
    pub shapes: Vec<OverlayShape>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 2],
    color: [f32; 4],
}

pub(super) struct OverlayRenderer {
    pipeline: wgpu::RenderPipeline,
    buffer: Option<wgpu::Buffer>,
    count: u32,
}

impl OverlayRenderer {
    pub(super) fn new(device: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        let shader = device
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("preview overlay"),
                source: wgpu::ShaderSource::Wgsl(
                    r#"
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};
@vertex fn vs(@location(0) position: vec2<f32>, @location(1) color: vec4<f32>) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(position, 0.0, 1.0);
    out.color = color;
    return out;
}
@fragment fn fs(in: VertexOut) -> @location(0) vec4<f32> { return in.color; }
"#
                    .into(),
                ),
            });
        let layout = device
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("preview overlay layout"),
                bind_group_layouts: &[],
                push_constant_ranges: &[],
            });
        let pipeline = device
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("preview overlay pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs",
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: "fs",
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            });
        Self {
            pipeline,
            buffer: None,
            count: 0,
        }
    }

    pub(super) fn update(
        &mut self,
        device: &GpuDevice,
        overlay: Option<&SurfaceOverlay>,
        size: (u32, u32),
        format: wgpu::TextureFormat,
    ) {
        use wgpu::util::DeviceExt;
        let vertices = overlay
            .map(|o| vertices(o, size, format.is_srgb()))
            .unwrap_or_default();
        self.count = vertices.len() as u32;
        self.buffer = if vertices.is_empty() {
            None
        } else {
            Some(
                device
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("preview overlay vertices"),
                        contents: bytemuck::cast_slice(&vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            )
        };
    }

    pub(super) fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if let Some(buffer) = &self.buffer {
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..self.count, 0..1);
        }
    }
}

fn vertices(overlay: &SurfaceOverlay, size: (u32, u32), srgb: bool) -> Vec<Vertex> {
    let [w, h] = overlay.canvas;
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return vec![];
    }
    let sx = size.0.max(1) as f32 / w;
    let sy = size.1.max(1) as f32 / h;
    let mut out = Vec::new();
    let mut triangle = |points: [[f32; 2]; 3], color: [f32; 4]| {
        let mut c = color.map(|v| v.clamp(0.0, 1.0));
        if srgb {
            for v in &mut c[..3] {
                *v = if *v <= 0.04045 {
                    *v / 12.92
                } else {
                    ((*v + 0.055) / 1.055).powf(2.4)
                };
            }
        }
        for [x, y] in points {
            out.push(Vertex {
                position: [
                    2.0 * x / size.0.max(1) as f32 - 1.0,
                    1.0 - 2.0 * y / size.1.max(1) as f32,
                ],
                color: c,
            });
        }
    };
    let mut quad = |p: [[f32; 2]; 4], c| {
        triangle([p[0], p[1], p[2]], c);
        triangle([p[0], p[2], p[3]], c);
    };
    for shape in overlay.shapes.iter().take(2048) {
        match *shape {
            OverlayShape::Rect {
                rect: [x, y, w, h],
                color,
            } => {
                if ![x, y, w, h].iter().all(|v| v.is_finite()) || w <= 0.0 || h <= 0.0 {
                    continue;
                }
                let (x, y, w, h) = (x * sx, y * sy, w * sx, h * sy);
                quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], color);
            }
            OverlayShape::Line {
                points: [x1, y1, x2, y2],
                width,
                color,
                dash,
            } => {
                if ![x1, y1, x2, y2, width].iter().all(|v| v.is_finite()) || width <= 0.0 {
                    continue;
                }
                let (x, y, dx, dy) = (x1 * sx, y1 * sy, (x2 - x1) * sx, (y2 - y1) * sy);
                let len = dx.hypot(dy);
                if len < 0.001 {
                    continue;
                }
                let half = width * sx.min(sy) * 0.5;
                let (nx, ny) = (-dy / len * half, dx / len * half);
                let dash_px = dash
                    .filter(|d| d[0].is_finite() && d[1].is_finite() && d[0] > 0.0 && d[1] > 0.0);
                let mut start = 0.0;
                for _ in 0..4096 {
                    let end = dash_px.map_or(len, |d| (start + d[0] * sx.min(sy)).min(len));
                    let (ax, ay, bx, by) = (
                        x + dx * start / len,
                        y + dy * start / len,
                        x + dx * end / len,
                        y + dy * end / len,
                    );
                    quad(
                        [
                            [ax + nx, ay + ny],
                            [bx + nx, by + ny],
                            [bx - nx, by - ny],
                            [ax - nx, ay - ny],
                        ],
                        color,
                    );
                    let Some(d) = dash_px else { break };
                    start = end + d[1] * sx.min(sy);
                    if start >= len {
                        break;
                    }
                }
            }
            OverlayShape::Circle {
                center: [x, y],
                radius,
                color,
            } => {
                if ![x, y, radius].iter().all(|v| v.is_finite()) || radius <= 0.0 {
                    continue;
                }
                let (x, y) = (x * sx, y * sy);
                for i in 0..32 {
                    let a = i as f32 * std::f32::consts::TAU / 32.0;
                    let b = (i + 1) as f32 * std::f32::consts::TAU / 32.0;
                    quad(
                        [
                            [x, y],
                            [x + a.cos() * radius * sx, y + a.sin() * radius * sy],
                            [x + b.cos() * radius * sx, y + b.sin() * radius * sy],
                            [x, y],
                        ],
                        color,
                    );
                }
            }
            OverlayShape::Ring { center: [x, y], radius, width, color } => {
                if ![x, y, radius, width].iter().all(|v| v.is_finite()) || radius <= 0.0 || width <= 0.0 {
                    continue;
                }
                let inner = (radius - width * 0.5).max(0.0);
                let outer = radius + width * 0.5;
                let p = |angle: f32, r: f32| [(x + angle.cos() * r) * sx, (y + angle.sin() * r) * sy];
                for i in 0..32 {
                    let a = i as f32 * std::f32::consts::TAU / 32.0;
                    let b = (i + 1) as f32 * std::f32::consts::TAU / 32.0;
                    quad([p(a, inner), p(a, outer), p(b, outer), p(b, inner)], color);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_map_to_target_pixels_at_different_sizes() {
        let overlay = SurfaceOverlay {
            canvas: [1920.0, 1080.0],
            shapes: vec![OverlayShape::Line {
                points: [960.0, 0.0, 960.0, 1080.0],
                width: 2.0,
                color: [1.0, 1.0, 1.0, 0.5],
                dash: None,
            }],
        };
        let full = vertices(&overlay, (1920, 1080), false);
        let half = vertices(&overlay, (960, 540), false);
        assert_eq!(full.len(), 6);
        assert_eq!(half.len(), 6);
        assert!((full[0].position[0] - half[0].position[0]).abs() < 0.0001);
        assert_eq!(full[0].color[3], 0.5);
    }

    #[test]
    fn invalid_canvas_is_empty_and_dashes_are_bounded() {
        let mut overlay = SurfaceOverlay {
            canvas: [0.0, 100.0],
            shapes: vec![OverlayShape::Line {
                points: [0.0, 0.0, 100.0, 0.0],
                width: 1.0,
                color: [1.0; 4],
                dash: Some([1.0, 1.0]),
            }],
        };
        assert!(vertices(&overlay, (100, 100), false).is_empty());
        overlay.canvas[0] = 100.0;
        assert_eq!(vertices(&overlay, (100, 100), false).len(), 50 * 6);
    }

    #[tokio::test]
    async fn overlay_draws_into_presentation_target_only() {
        let Ok(Some(device)) = GpuDevice::new().await else {
            eprintln!("SKIP overlay GPU test: no adapter");
            return;
        };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let target = device.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("overlay test target"),
            size: wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut renderer = OverlayRenderer::new(&device, format);
        let overlay = SurfaceOverlay {
            canvas: [64.0, 64.0],
            shapes: vec![OverlayShape::Rect {
                rect: [0.0, 0.0, 32.0, 64.0],
                color: [1.0, 0.0, 0.0, 1.0],
            }],
        };
        renderer.update(&device, Some(&overlay), (64, 64), format);
        let buffer = device.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("overlay test readback"),
            size: 256 * 64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let view = target.create_view(&wgpu::TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("overlay test pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            renderer.draw(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: Some(64),
                },
            },
            wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
        );
        device.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        device.device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        let bytes = buffer.slice(..).get_mapped_range();
        assert_eq!(&bytes[4 * 8..4 * 8 + 4], &[255, 0, 0, 255]);
        assert_eq!(&bytes[4 * 48..4 * 48 + 4], &[0, 0, 0, 255]);
        drop(bytes);
        buffer.unmap();
    }
}
