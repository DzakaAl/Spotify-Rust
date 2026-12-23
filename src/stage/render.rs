//! Menggambar daftar gambar dengan wgpu: satu shader untuk semua bentuk, lalu satu
//! lintasan efek. Huruf disimpan sebagai tekstur.
use super::{
    draw::{Frame, Item, PANES, Pane, Rect, Tex},
    text::Fonts,
};
use std::{collections::HashMap, time::Instant};
use wgpu::util::DeviceExt as _;

/// Format bidang gambar antara; warnanya dicampur apa adanya seperti alat desain.
const SCENE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const FLOATS: usize = 40;
/// Batas memori tekstur huruf sebelum dibuang semua.
const GLYPHS: usize = 96 * 1024 * 1024;
/// Jarak antar data panel di penyangga seragam; batas terbesar yang diminta perangkat.
const PANE: u64 = 256;
/// Bidang antara yang disimpan, satu per ukuran layar.
const TARGETS: usize = 4;

struct Image {
    bind: wgpu::BindGroup,
    width: f32,
    height: f32,
    left: f32,
    top: f32,
}

struct Target {
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
    size: (u32, u32),
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    items: wgpu::RenderPipeline,
    post: wgpu::RenderPipeline,
    canvas: wgpu::Buffer,
    canvas_bind: wgpu::BindGroup,
    effects: wgpu::Buffer,
    images: wgpu::BindGroupLayout,
    effects_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    glyphs: HashMap<Tex, Option<Image>>,
    bytes: usize,
    blank: wgpu::BindGroup,
    instances: Option<wgpu::Buffer>,
    targets: Vec<Target>,
}

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    }
}

const UNIFORM: wgpu::BindingType = wgpu::BindingType::Buffer {
    ty: wgpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};
const TEXTURE: wgpu::BindingType = wgpu::BindingType::Texture {
    sample_type: wgpu::TextureSampleType::Float { filterable: true },
    view_dimension: wgpu::TextureViewDimension::D2,
    multisampled: false,
};
const SAMPLER: wgpu::BindingType = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);

fn pipeline(
    device: &wgpu::Device,
    source: &str,
    layouts: &[Option<&wgpu::BindGroupLayout>],
    buffers: &[Option<wgpu::VertexBufferLayout>],
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: layouts,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Mengecilkan setengah dengan rata-rata, untuk mip.
fn halve(data: &[u8], width: u32, height: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = vec![0; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let at = |x: u32, y: u32| {
                let (x, y) = (x.min(width - 1), y.min(height - 1));
                u32::from(data[(y * width + x) as usize])
            };
            let sum = at(2 * x, 2 * y)
                + at(2 * x + 1, 2 * y)
                + at(2 * x, 2 * y + 1)
                + at(2 * x + 1, 2 * y + 1);
            out[(y * w + x) as usize] = ((sum + 2) / 4) as u8;
        }
    }
    (out, w, h)
}

/// Adaptor GPU hemat daya; `None` kalau tidak ada yang bisa dipakai.
pub fn adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface>,
) -> Option<wgpu::Adapter> {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: surface,
        ..Default::default()
    }))
    .ok()
}

impl Renderer {
    pub fn new(adapter: &wgpu::Adapter, output: wgpu::TextureFormat) -> Option<Self> {
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            // Blok memori besar: blok kecil membuat driver berhenti belasan milidetik tiap kali
            // meminta blok baru, sedangkan pemakaian RAM-nya sama.
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        }))
        .ok()?;
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries })
        };
        let moving = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: true,
            min_binding_size: None,
        };
        let canvas_layout = layout(&[entry(0, moving)]);
        let images = layout(&[entry(0, TEXTURE), entry(1, SAMPLER)]);
        let effects_layout = layout(&[entry(0, UNIFORM), entry(1, TEXTURE), entry(2, SAMPLER)]);
        let attributes: [wgpu::VertexAttribute; 10] =
            std::array::from_fn(|i| wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: i as u64 * 16,
                shader_location: i as u32,
            });
        let items = pipeline(
            &device,
            include_str!("shader.wgsl"),
            &[Some(&canvas_layout), Some(&images)],
            &[Some(wgpu::VertexBufferLayout {
                array_stride: (FLOATS * 4) as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            })],
            SCENE,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let post = pipeline(
            &device,
            include_str!("post.wgsl"),
            &[Some(&effects_layout)],
            &[],
            output,
            None,
        );
        let uniform = |size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let canvas = uniform(PANE * PANES as u64);
        let effects = uniform(64);
        let canvas_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &canvas_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &canvas,
                    offset: 0,
                    size: wgpu::BufferSize::new(64),
                }),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let blank = upload(&device, &queue, &images, &sampler, &[0], (1, 1));
        Some(Self {
            device,
            queue,
            items,
            post,
            canvas,
            canvas_bind,
            effects,
            images,
            effects_layout,
            sampler,
            glyphs: HashMap::new(),
            bytes: 0,
            blank,
            instances: None,
            targets: Vec::new(),
        })
    }

    fn glyph(&mut self, tex: Tex, fonts: &mut Fonts) {
        let Tex::Glyph(font, id, size) = tex else { return };
        if self.glyphs.contains_key(&tex) {
            return;
        }
        let image = fonts.raster(font, id, size).map(|raster| {
            self.bytes += raster.coverage.len() * 4 / 3;
            let size = (raster.width, raster.height);
            Image {
                bind: upload(
                    &self.device,
                    &self.queue,
                    &self.images,
                    &self.sampler,
                    &raster.coverage,
                    size,
                ),
                width: raster.width as f32,
                height: raster.height as f32,
                left: raster.left,
                top: raster.top,
            }
        });
        self.glyphs.insert(tex, image);
    }

    /// Data satu benda untuk shader. `None` kalau tidak ada yang digambar.
    fn instance(
        &self,
        item: &Item,
        fonts_ink: Option<[f32; 4]>,
        scale: f32,
    ) -> Option<[f32; FLOATS]> {
        let mut uv = item.uv;
        let mut params = item.params;
        if let Tex::Glyph(_, _, raster) = item.tex {
            let image = self.glyphs.get(&item.tex)?.as_ref()?;
            let ink = fonts_ink?;
            // Kotak benda dalam piksel raster, terhadap titik asal huruf.
            let pad = super::text::pad(raster) as f32;
            let r = f32::from(raster);
            let (x0, x1) = (ink[0] * r - pad, ink[2] * r + pad);
            let (y0, y1) = (-ink[3] * r - pad, -ink[1] * r + pad);
            uv = [
                (x0 - image.left) / image.width,
                (y0 - image.top) / image.height,
                (x1 - image.left) / image.width,
                (y1 - image.top) / image.height,
            ];
            params[0] = item.half[0] * 2.0 * scale / (x1 - x0).max(1.0);
        }
        let (clip_mode, clip) = item.clip.encode();
        let (reveal_mode, reveal) = item.reveal.encode();
        let mut out = [0.0; FLOATS];
        let groups = [
            [item.center[0], item.center[1], item.half[0], item.half[1]],
            item.axes,
            uv,
            item.color,
            item.color2,
            clip,
            reveal,
            [item.blur[0], item.blur[1], item.soft, item.outline],
            [f32::from(item.kind), f32::from(item.pattern), clip_mode, reveal_mode],
            params,
        ];
        for (chunk, group) in out.as_chunks_mut::<4>().0.iter_mut().zip(groups) {
            chunk.copy_from_slice(&group);
        }
        out.iter().all(|v| v.is_finite()).then_some(out)
    }

    /// Menyiapkan tekstur huruf untuk bingkai yang akan datang sampai `until`, supaya tidak
    /// membebani satu bingkai; sekali panggil paling sedikit satu huruf selesai. Benar
    /// kalau semuanya sudah siap.
    pub fn prepare(&mut self, frame: &Frame, fonts: &mut Fonts, until: Instant) -> bool {
        let mut made = false;
        for item in &frame.items {
            if item.tex == Tex::None || self.glyphs.contains_key(&item.tex) {
                continue;
            }
            if made && Instant::now() >= until {
                return false;
            }
            self.glyph(item.tex, fonts);
            made = true;
        }
        true
    }

    /// Nomor bidang antara berukuran `size`. Layar yang ukurannya berbeda punya bidang
    /// sendiri, supaya tidak dibuat ulang tiap bingkai.
    fn target(&mut self, size: (u32, u32)) -> usize {
        if let Some(found) = self.targets.iter().position(|t| t.size == size) {
            return found;
        }
        if self.targets.len() >= TARGETS {
            self.targets.remove(0);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SCENE,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.effects_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.effects.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.targets.push(Target { view, bind, size });
        self.targets.len() - 1
    }

    /// Menggambar satu bingkai berukuran `canvas` ke persegi `area` di `output`.
    /// `quality` mengecilkan bidang gambar antara kalau GPU kewalahan.
    pub fn render(
        &mut self,
        frame: &Frame,
        fonts: &mut Fonts,
        canvas: (f32, f32),
        output: &wgpu::TextureView,
        area: (u32, u32, u32, u32),
        quality: f32,
    ) {
        let size = (
            ((area.2 as f32 * quality) as u32).clamp(1, 4096),
            ((area.3 as f32 * quality) as u32).clamp(1, 4096),
        );
        let target = self.target(size);
        if self.bytes > GLYPHS {
            self.glyphs.clear();
            self.bytes = 0;
        }
        let scale = size.0 as f32 / canvas.0.max(1.0);
        let mut data: Vec<f32> = Vec::with_capacity(frame.items.len() * FLOATS);
        let mut batches: Vec<(Tex, u8, u32)> = Vec::new();
        for item in &frame.items {
            if item.color[3] <= 0.002 && item.pattern == 0 {
                continue;
            }
            self.glyph(item.tex, fonts);
            let ink = match item.tex {
                Tex::Glyph(font, id, _) => Some(fonts.ink_box(font, id)),
                _ => None,
            };
            let Some(instance) = self.instance(item, ink, scale) else { continue };
            data.extend_from_slice(&instance);
            match batches.last_mut() {
                Some((tex, pane, count)) if *tex == item.tex && *pane == item.pane => *count += 1,
                _ => batches.push((item.tex, item.pane, 1)),
            }
        }
        let bytes: &[u8] = bytemuck::cast_slice(&data);
        if !bytes.is_empty() {
            if self.instances.as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
                self.instances = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: (bytes.len() as u64).next_power_of_two(),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            if let Some(buffer) = &self.instances {
                self.queue.write_buffer(buffer, 0, bytes);
            }
        }
        let whole = Pane::plain((0.0, 0.0), Rect::new(0.0, 0.0, canvas.0, canvas.1));
        let panes =
            if frame.panes.is_empty() { std::slice::from_ref(&whole) } else { &frame.panes };
        // Potongan tiap panel dalam piksel bidang antara; yang di luar layar dilewati.
        let scissors: Vec<Option<[u32; 4]>> = panes
            .iter()
            .enumerate()
            .map(|(i, pane)| {
                let (mode, mask) = pane.mask.encode();
                let ((dx, dy), (sx, sy), (px, py)) = (pane.offset, pane.scale, pane.pivot);
                let data: [f32; 16] = [
                    canvas.0, canvas.1, dx, dy, sx, sy, px, py, mask[0], mask[1], mask[2], mask[3],
                    mode, 0.0, 0.0, 0.0,
                ];
                self.queue.write_buffer(&self.canvas, i as u64 * PANE, bytemuck::cast_slice(&data));
                let x = |v: f32| (v * scale).round().clamp(0.0, size.0 as f32) as u32;
                let y = |v: f32| (v * scale).round().clamp(0.0, size.1 as f32) as u32;
                let (x0, x1) = (x(pane.clip.x), x(pane.clip.right()));
                let (y0, y1) = (y(pane.clip.y), y(pane.clip.bottom()));
                (x1 > x0 && y1 > y0).then(|| [x0, y0, x1 - x0, y1 - y0])
            })
            .collect();
        let post = &frame.post;
        // Semua jarak efek diubah ke piksel keluaran.
        let out = area.2 as f32 / canvas.0.max(1.0);
        let effects: [f32; 16] = [
            area.2 as f32,
            area.3 as f32,
            post.shake[0] * out,
            post.shake[1] * out,
            post.whip[0] * out,
            post.whip[1] * out,
            post.grain,
            post.grain_frame,
            post.vignette,
            post.paper,
            post.slice[0] * out,
            post.slice[1],
            post.slice[2],
            area.0 as f32,
            area.1 as f32,
            post.invert,
        ];
        self.queue.write_buffer(&self.effects, 0, bytemuck::cast_slice(&effects));

        let Some(target) = self.targets.get(target) else { return };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = begin(&mut encoder, &target.view);
            if let Some(buffer) = self.instances.as_ref().filter(|_| !batches.is_empty()) {
                pass.set_pipeline(&self.items);
                pass.set_vertex_buffer(0, buffer.slice(..));
                let mut first = 0;
                for (tex, pane, count) in batches {
                    let bind = match tex {
                        Tex::None => Some(&self.blank),
                        Tex::Glyph(..) => {
                            self.glyphs.get(&tex).and_then(|i| i.as_ref()).map(|i| &i.bind)
                        }
                    };
                    let scissor = scissors.get(usize::from(pane)).copied().flatten();
                    if let (Some(bind), Some([x, y, w, h])) = (bind, scissor) {
                        pass.set_bind_group(0, &self.canvas_bind, &[u32::from(pane) * PANE as u32]);
                        pass.set_scissor_rect(x, y, w, h);
                        pass.set_bind_group(1, bind, &[]);
                        pass.draw(0..6, first..first + count);
                    }
                    first += count;
                }
            }
        }
        {
            let mut pass = begin(&mut encoder, output);
            pass.set_viewport(area.0 as f32, area.1 as f32, area.2 as f32, area.3 as f32, 0.0, 1.0);
            pass.set_pipeline(&self.post);
            pass.set_bind_group(0, &target.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Menggambar satu bingkai tanpa jendela dan mengembalikan pikselnya (RGBA).
    #[cfg(any(debug_assertions, test))]
    pub fn picture(
        &mut self,
        frame: &Frame,
        fonts: &mut Fonts,
        (w, h): (u32, u32),
    ) -> Option<Vec<u8>> {
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SCENE,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        self.render(frame, fonts, (w as f32, h as f32), &view, (0, 0, w, h), 1.0);
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        let data = slice.get_mapped_range().ok()?;
        Some(data.chunks(row as usize).flat_map(|line| line[..w as usize * 4].to_vec()).collect())
    }

    /// Menunggu GPU selesai, untuk mengukur lama satu bingkai.
    #[cfg(debug_assertions)]
    pub fn wait(&self) {
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Mengunggah tekstur beserta mipnya.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    data: &[u8],
    (width, height): (u32, u32),
) -> wgpu::BindGroup {
    let levels = (32 - width.max(height).leading_zeros()).clamp(1, 7);
    let mut mips = data.to_vec();
    let (mut level, mut w, mut h) = (data.to_vec(), width, height);
    for _ in 1..levels {
        (level, w, h) = halve(&level, w, h);
        mips.extend_from_slice(&level);
    }
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &mips,
    );
    let view = texture.create_view(&Default::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn shader_sah() {
        for source in [include_str!("shader.wgsl"), include_str!("post.wgsl")] {
            let module = naga::front::wgsl::parse_str(source).unwrap();
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap();
        }
    }
}
