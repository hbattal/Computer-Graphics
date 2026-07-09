use std::sync::Arc;
//I'm not fully sure as to why Arc is required, I assume it has to do with Wasm / multiple threads(?) as if you use Rc, it complains about "WasmNotSendSync"
//https://doc.rust-lang.org/book/ch16-04-extensible-concurrency-sync-and-send.html

use std::default::Default;
use std::iter::once;

use web_time::Instant;
use wgpu::util::DeviceExt;

//these crates can't resolve when the target is native, thus the directive
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
use winit::platform::web::EventLoopExtWebSys;

mod camera;
mod texture;

//a very high level understanding of bytemuck is that it handles the reinterpretation of data in another format
//afaik pod means that the struct doesn't have any complex types. Like f32 and simple primitives are already pod so this struct is pod, requires repr(C)
//zeroable, can't find an explanation
//repr(C) means represent this data the way C does
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 3],
    uv: [f32; 2],
}

const VERT2: &[Vertex] = &[
    Vertex {
        pos: [-0.0868241, 0.49240386, 0.0],
        uv: [0.4131759, 0.00759614],
    }, // A
    Vertex {
        pos: [-0.49513406, 0.06958647, 0.0],
        uv: [0.0048659444, 0.43041354],
    }, // B
    Vertex {
        pos: [-0.21918549, -0.44939706, 0.0],
        uv: [0.28081453, 0.949397],
    }, // C
    Vertex {
        pos: [0.35966998, -0.3473291, 0.0],
        uv: [0.85967, 0.84732914],
    }, // D
    Vertex {
        pos: [0.44147372, 0.2347359, 0.0],
        uv: [0.9414737, 0.2652641],
    }, // E
];

impl Vertex {
    const ATTR: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2];

    //similar to glVertexAttribPointer from opengl
    //not the actual data, but the shape of the data
    //this vertexbufferlayout has static lifetime because the attributes field references the ATTR const
    fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress, //how much a singular vertex struct takes space
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTR,
        }
    }
}

const INDICES: &[u16] = &[0, 1, 4, 1, 2, 4, 2, 3, 4];

struct Instance {
    pos: glam::Vec3,
    rot: glam::Quat, //look at this later
}

//btw these uniforms have memory layout rules, meaning you might need paddings. here there was no need
//https://sotrh.github.io/learn-wgpu/showcase/alignment/#alignment-of-vertex-and-index-buffers
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct InstanceRaw {
    model: [[f32; 4]; 4],
}

impl Instance {
    fn raw(&self) -> InstanceRaw {
        InstanceRaw {
            model: (glam::Mat4::from_rotation_translation(self.rot, self.pos).to_cols_array_2d()),
        }
    }
}

impl InstanceRaw {
    //wgpu::VertexFormat doesn't have mat4, so instead we pass the instance matrices as 4 vec4s
    //don't know why this is the case
    fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceRaw>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 4]>() as wgpu::BufferAddress,
                    shader_location: 6,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 8]>() as wgpu::BufferAddress,
                    shader_location: 7,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 12]>() as wgpu::BufferAddress,
                    shader_location: 8,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct CameraUniform {
    mat: [[f32; 4]; 4],
    //why not just use glam::mat4? I think there is no guarantee that a non primitive type like glam::Mat4 has pod reqs (which pretty sure it does in this case as glam has the bytemuck flag)
}

impl CameraUniform {
    fn new() -> Self {
        Self {
            mat: glam::Mat4::IDENTITY.to_cols_array_2d(),
        }
    }

    fn update(&mut self, camera: &camera::Camera, proj: &camera::Projection) {
        self.mat = (proj.matrix() * camera.matrix()).to_cols_array_2d();
    }
}

pub struct State {
    window: Arc<winit::window::Window>, //winit window

    surface: wgpu::Surface<'static>, //the window again, but gives you access to drawing and to present (?)
    device: wgpu::Device,            //connection to the gpu, this is how you create things
    queue: wgpu::Queue,              //related to sending commands to the gpu
    config: wgpu::SurfaceConfiguration, //configuration of the surface/window
    is_config: bool,
    pipeline: wgpu::RenderPipeline, //the shader, vertex buffers, index buffer, layouts, depth, face. How to run the program.

    //vertex buffers
    vertex_buffer: wgpu::Buffer,
    instances: Vec<Instance>,
    instance_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,

    //texture
    depth_tex: texture::Texture,
    tex_bind_group: wgpu::BindGroup,

    //cam
    camera: camera::Camera,
    projection: camera::Projection,

    camera_uniform: CameraUniform,
    camera_bind_group: wgpu::BindGroup,
    camera_buffer: wgpu::Buffer,

    last: Instant,
}

impl State {
    //ok so anything that implements the error trait from the std is handled by anyhow (? returns error, unwrap panics)
    //anyhow::Result<Self> is the same thing as Result<T, anyhow::Error> as per docs
    //there can be multiple errors and handling all different type becomes easier (? is this the main reason)
    pub async fn new(window: Arc<winit::window::Window>) -> anyhow::Result<Self> {
        let size = window.inner_size();

        //discovers the graphics adapters according to the rules below, this is not the gpu, it finds them (?)
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            #[cfg(not(target_arch = "wasm32"))]
            backends: wgpu::Backends::PRIMARY,
            #[cfg(target_arch = "wasm32")]
            backends: wgpu::Backends::GL, //if webgpu, its PRIMARY
            flags: Default::default(),
            memory_budget_thresholds: Default::default(), //given implementation of it
            backend_options: Default::default(),
            display: None,
        });

        let surface = instance.create_surface(Arc::clone(&window)).unwrap();

        //chosen gpu by instance
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await?; //actually async here!!!

        //connection to the chosen adapter and the queue for it
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: None,
                required_features: wgpu::Features::empty(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(), //switch to webgpu
                required_limits: if cfg!(target_arch = "wasm32") {
                    wgpu::Limits::downlevel_webgl2_defaults()
                } else {
                    wgpu::Limits::defaults()
                },
                memory_hints: Default::default(),
                trace: wgpu::Trace::Off,
            })
            .await?;

        let surface_caps = surface.get_capabilities(&adapter);

        //this seems to work differently with webgpu as there is a srgb mismatch
        let format = surface_caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .copied()
            .unwrap_or(surface_caps.formats[0]); //srgb mentioned

        //https://github.com/gfx-rs/wgpu/issues/3976
        //if the backend is webgpu, srgb handling is different (?)
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: format,
            width: size.width,
            height: size.height,
            present_mode: wgpu::PresentMode::Fifo, //capped fps (AKA vsync on)
            alpha_mode: surface_caps.alpha_modes[0], //even the author doesn't know
            view_formats: vec![],
            desired_maximum_frame_latency: 2, //further research, seems to be important
        };

        //you have to handle depth yourself
        let depth_tex = texture::Texture::depth_tex(&device, &config, Some("depth"));

        //tex starts
        let bytes = include_bytes!("h.png");
        let tex = texture::Texture::from_image(&device, &queue, bytes, Some("h")).unwrap();

        //shape of the below bind group, the learnwgpu tutorial suggests that as long as the layout is the same you can swap bind groups on the fly
        let tex_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],

                label: Some("tex_layout"),
            });

        //https://gpuweb.github.io/gpuweb/#gpubindgroup
        //"set of resources to be bound together in a group and how the resources are used in shader stages"
        //why in a group? why not in a style like glsl uniforms where nothing is in a group?
        let tex_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &tex_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0, //this is the number that it needs to match on the shader
                    resource: wgpu::BindingResource::TextureView(&tex.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&tex.sampler),
                },
            ],

            label: Some("tex_group"),
        });

        //tex ends

        //camera starts

        let camera = camera::Camera::new();
        let projection = camera::Projection::new(config.width, config.height, 45.0, 0.1, 100.0);

        let mut camera_uniform = CameraUniform::new();
        camera_uniform.update(&camera, &projection);

        //Unsure if this is the moment where buffers are uploaded to the gpu
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cam"),
            contents: bytemuck::cast_slice(&[camera_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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

                label: Some("cam_layout"),
            });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],

            label: Some("cam_group"),
        });

        //camera ends

        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));

        //similar to bind_groups, the pipeline also has a layout that includes the bind group layouts
        //i see why its called the pipeline.
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("layout"),
            bind_group_layouts: &[
                Some(&tex_bind_group_layout),
                Some(&camera_bind_group_layout),
            ],
            immediate_size: 0,
        });

        //a pipeline is a shader + bind layouts (see above) + the vertex buffer layouts
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("main"),
                buffers: &[Vertex::desc(), InstanceRaw::desc()],
                compilation_options: wgpu::PipelineCompilationOptions::default(), //gotta know exactly what default does
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),

            //how to interpret
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },

            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less), //discarded if less than
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },

            multiview_mask: None,
            cache: None,
        });

        //this is similar to VBO
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertices"),
            contents: bytemuck::cast_slice(VERT2), //contents HAS to be &u8 and essentially that's what byte muck does, the conversion
            usage: wgpu::BufferUsages::VERTEX,
        });

        //this is similar to EBO, and is only given to the render pass
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indices"),
            contents: bytemuck::cast_slice(INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });

        //instance start
        let instances = (0..10)
            .flat_map(|z| {
                (0..10).map(move |x| {
                    let x = 1.0 * (x as f32 - 10 as f32 / 2.0);
                    let z = 1.0 * (z as f32 - 10 as f32 / 2.0);

                    let pos = glam::Vec3 { x, y: 0.0, z };

                    let rot = if pos == glam::Vec3::ZERO {
                        glam::Quat::from_axis_angle(glam::Vec3::Z, 0.0_f32.to_radians())
                    } else {
                        glam::Quat::from_axis_angle(pos.normalize(), 45.0_f32.to_radians())
                    };

                    Instance { pos, rot }
                })
            })
            .collect::<Vec<_>>();

        let instance_data = instances.iter().map(Instance::raw).collect::<Vec<_>>();
        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instance"),
            contents: bytemuck::cast_slice(&instance_data),
            usage: wgpu::BufferUsages::VERTEX,
        });

        //instance end

        Ok(Self {
            window,
            surface,
            device,
            queue,
            config,
            is_config: false,
            pipeline,

            vertex_buffer,
            instances,
            instance_buffer,
            index_buffer,

            depth_tex,
            tex_bind_group,

            camera,
            projection,

            camera_uniform,
            camera_bind_group,
            camera_buffer,

            last: Instant::now(),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.is_config = true;

            self.projection.resize(width, height);
            //cleanup? how do we cleanup gpu resources?
            //as per a reddit thread, they are cleaned automatically by wgpu itself when they go out of scope
            self.depth_tex = texture::Texture::depth_tex(&self.device, &self.config, Some("depth"));
        }
    }

    pub fn render(&mut self) -> anyhow::Result<()> {
        self.window.request_redraw();

        if !self.is_config {
            //resize fires at the beginning
            return Ok(());
        }

        //https://github.com/gfx-rs/wgpu/issues/3283 whoa this is crazy info
        let output = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(surface_texture) => surface_texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(surface_texture) => {
                self.surface.configure(&self.device, &self.config);
                surface_texture
            }

            //this skips
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                return Ok(());
            }

            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }

            wgpu::CurrentSurfaceTexture::Lost => {
                anyhow::bail!("lost");
            }
        };

        //ok so texture is not something you can readily read. You need to create a view on it to interpret it in some way (?)
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        //in my mind this is just like a recording of the commands that will be sent
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("encoder"),
            });

        //set the state of the rendering via set_() and draw via draw_()
        //from the docs: "A render pass may contain any number of drawing commands, and before/between each command the render state may be updated however you wish;
        //each drawing command will be executed using the render state that has been set when the draw_*() function is called"
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Render Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        //clear at the 'start' of the render pass
                        r: 0.1,
                        g: 0.2,
                        b: 0.3,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_tex.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });

        //every frame you can update which shader to run -> that's what set pipeline does
        //and what gets passed to the shader -> set bind group, set vertex buffer, set index buffer
        render_pass.set_pipeline(&self.pipeline);

        //index matches the position in layout + the group number on the shader
        render_pass.set_bind_group(0, &self.tex_bind_group, &[]);
        render_pass.set_bind_group(1, &self.camera_bind_group, &[]);

        //slot matches the position in the pipeline layout
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..)); //similar to glBind
        render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        render_pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
        render_pass.draw_indexed(0..9, 0, 0..self.instances.len() as _);

        drop(render_pass);
        self.queue.submit(once(encoder.finish()));
        output.present();

        Ok(())
    }

    fn update(&mut self) {
        let cur = Instant::now();
        let delta = cur - self.last;
        self.last = cur;
        self.camera.update(delta.as_secs_f32());
        self.camera_uniform.update(&self.camera, &self.projection);
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::cast_slice(&[self.camera_uniform]),
        );
    }

    fn handle_key(
        &mut self,
        _event_loop: &winit::event_loop::ActiveEventLoop,
        code: winit::keyboard::KeyCode,
        press: bool,
    ) {
        match (code, press) {
            (winit::keyboard::KeyCode::Escape, true) => {
                self.window.set_cursor_visible(true); //event_loop.exit(),
                self.window
                    .set_cursor_grab(winit::window::CursorGrabMode::None)
                    .unwrap();
            }
            _ => self.camera.handle_key(code, press),
        }
    }
}

pub struct App {
    #[cfg(target_arch = "wasm32")]
    proxy: Option<winit::event_loop::EventLoopProxy<State>>, //big mystery
    state: Option<State>,
}

//the proxy event loop is only for web because it needs to send the state to winit from an async task (?)
//ok very basic understanding is web -> async but winit is different (?) so we need a way of hooking web (async) -> winit which is what proxy is (I think)
impl App {
    pub fn new(
        #[cfg(target_arch = "wasm32")] event_loop: &winit::event_loop::EventLoop<State>,
    ) -> Self {
        #[cfg(target_arch = "wasm32")]
        let proxy = Some(event_loop.create_proxy());
        Self {
            state: None,
            #[cfg(target_arch = "wasm32")]
            proxy,
        }
    }
}

impl winit::application::ApplicationHandler<State> for App {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        #[allow(unused_mut)]
        let mut wa = winit::window::Window::default_attributes();

        #[cfg(target_arch = "wasm32")]
        {
            use web_sys::{HtmlCanvasElement, window};
            use winit::platform::web::WindowAttributesExtWebSys;

            let window = window().unwrap_throw(); //throws a js exception, window is a web element
            let document = window.document().unwrap_throw();
            let canvas = document.get_element_by_id("canvas").unwrap_throw();
            let element: HtmlCanvasElement = canvas.unchecked_into(); //js type casting (?)
            wa = wa.with_canvas(Some(element));
        }

        let window = Arc::new(event_loop.create_window(wa).unwrap());

        #[cfg(not(target_arch = "wasm32"))]
        {
            self.state = Some(pollster::block_on(State::new(window)).unwrap()); //if we are on native, there is no conflicting async process (web vs gpu) so we just wait
        }

        #[cfg(target_arch = "wasm32")]
        {
            //so unwrap takes val from some, take() moves option
            if let Some(proxy) = self.proxy.take() {
                //this has to do something with the js event loop microtask, so code is offloaded somewhere else (?)
                wasm_bindgen_futures::spawn_local(async move {
                    assert!(
                        proxy
                            .send_event(State::new(window).await.expect("ggs")) //same logic here as js async await gives control back and I assume the async process (gpu adapter) is handled somewhere else in another thread
                            .is_ok()
                    )
                });
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn user_event(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop, mut event: State) {
        event.window.request_redraw();
        let size = event.window.inner_size();
        event.resize(size.width, size.height);
        self.state = Some(event);
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        //this is needed because there can be a window event before state is Some
        let state = match &mut self.state {
            Some(canvas) => canvas,
            None => return,
        };

        use winit::event::WindowEvent::*;

        match event {
            CloseRequested => event_loop.exit(),
            Resized(size) => state.resize(size.width, size.height),
            RedrawRequested => {
                state.update();

                match state.render() {
                    Ok(_) => {}
                    Err(e) => {
                        log::error!("{e}");
                        event_loop.exit();
                    }
                }
            }

            KeyboardInput {
                event:
                    winit::event::KeyEvent {
                        physical_key: winit::keyboard::PhysicalKey::Code(code),
                        state: key_state,
                        ..
                    },
                ..
            } => state.handle_key(event_loop, code, key_state.is_pressed()),

            MouseInput { .. } => {
                state
                    .window
                    .set_cursor_grab(winit::window::CursorGrabMode::Locked)
                    .unwrap();
                state.window.set_cursor_visible(false);
            }

            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &winit::event_loop::ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        let state = match &mut self.state {
            Some(canvas) => canvas,
            None => return,
        };

        match event {
            winit::event::DeviceEvent::MouseMotion { delta } => {
                state.camera.handle_dir(delta.0, delta.1)
            }
            _ => {}
        }
    }
}

pub fn run() -> anyhow::Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        env_logger::init();
    }

    #[cfg(target_arch = "wasm32")]
    {
        console_log::init_with_level(log::Level::Info).unwrap_throw();
    }

    let event_loop = winit::event_loop::EventLoop::with_user_event().build()?;

    //if native we don't need proxy so event loop isn't sent to app
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut app = App::new();
        event_loop.run_app(&mut app)?;
    }

    //if we need proxy
    #[cfg(target_arch = "wasm32")]
    {
        let app = App::new(&event_loop);
        event_loop.spawn_app(app);
    }

    Ok(())
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn run_web() -> Result<(), wasm_bindgen::JsValue> {
    console_error_panic_hook::set_once();
    run().unwrap_throw();

    Ok(())
}
