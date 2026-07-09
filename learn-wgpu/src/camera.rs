use winit::keyboard::KeyCode;

pub struct Camera {
    pos: glam::Vec3,
    front: glam::Vec3,
    up: glam::Vec3,

    yaw: f32,
    pitch: f32,

    forward: f32,
    left: f32,
    right: f32,
    back: f32,

    rh: f32,
    rv: f32,
}

//fly camera adapted from learnopengl

impl Camera {
    pub fn new() -> Self {
        Self {
            pos: glam::vec3(0.0, 0.0, 3.0),
            front: glam::vec3(0.0, 0.0, -1.0),
            up: glam::Vec3::Y,

            yaw: -90.0_f32.to_radians(),
            pitch: 0.0_f32.to_radians(),

            forward: 0.0,
            left: 0.0,
            right: 0.0,
            back: 0.0,
            rh: 0.0,
            rv: 0.0,
        }
    }

    pub fn matrix(&self) -> glam::Mat4 {
        glam::Mat4::look_at_rh(self.pos, self.pos + self.front, self.up)
    }

    //handle_key makes sense as I assume it might fire more times than the frame?
    pub fn handle_key(&mut self, key: KeyCode, press: bool) {
        let amount = if press { 1.0 } else { 0.0 };

        match key {
            KeyCode::KeyW | KeyCode::ArrowUp => self.forward = amount,

            KeyCode::KeyS | KeyCode::ArrowDown => {
                self.back = amount;
            }

            KeyCode::KeyA | KeyCode::ArrowLeft => {
                self.left = amount;
            }
            KeyCode::KeyD | KeyCode::ArrowRight => {
                self.right = amount;
            }
            _ => {}
        }
    }

    pub fn handle_dir(&mut self, dx: f64, dy: f64) {
        self.rh = dx as f32;
        self.rv = dy as f32;
    }

    pub fn update(&mut self, delta: f32) {
        let speed = 4.0 * delta; //needs time
        self.pos += speed * self.front * self.forward;
        self.pos -= speed * self.front * self.back;
        self.pos -=
            speed * glam::Vec3::normalize(glam::Vec3::cross(self.front, self.up)) * self.left;
        self.pos +=
            speed * glam::Vec3::normalize(glam::Vec3::cross(self.front, self.up)) * self.right;
        //pos and rotation

        let sens = 0.002;

        self.yaw += sens * self.rh;
        self.pitch -= sens * self.rv;

        let mx = 89.0_f32.to_radians();

        if self.pitch > mx {
            self.pitch = mx;
        }
        if self.pitch < -mx {
            self.pitch = -mx;
        }

        //spherical coordinates
        let dir = glam::vec3(
            self.yaw.cos() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.sin() * self.pitch.cos(),
        );

        self.front = glam::Vec3::normalize(dir);

        self.rh = 0.0;
        self.rv = 0.0;
    }
}

pub struct Projection {
    aspect: f32,
    fovy: f32,
    near: f32,
    far: f32,
}

impl Projection {
    pub fn new(width: u32, height: u32, fovy: f32, near: f32, far: f32) -> Self {
        Self {
            aspect: width as f32 / height as f32,
            fovy: fovy.to_radians(),
            near,
            far,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.aspect = width as f32 / height as f32;
    }

    pub fn matrix(&self) -> glam::Mat4 {
        glam::Mat4::perspective_rh(self.fovy, self.aspect, self.near, self.far)
    }
}
