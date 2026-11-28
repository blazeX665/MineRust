use crate::world::hash;
use glam::Mat4;
use std::ffi::CString;

pub const ATLAS_TILES: u32 = 4; // атлас 4x4 тайла
pub const TILE_PX: u32 = 16;

pub unsafe fn compile(kind: u32, src: &str) -> u32 {
    let s = gl::CreateShader(kind);
    let c = CString::new(src).unwrap();
    gl::ShaderSource(s, 1, &c.as_ptr(), std::ptr::null());
    gl::CompileShader(s);
    let mut ok = 0;
    gl::GetShaderiv(s, gl::COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut len = 0;
        gl::GetShaderiv(s, gl::INFO_LOG_LENGTH, &mut len);
        let mut buf = vec![0u8; len.max(1) as usize];
        gl::GetShaderInfoLog(s, len, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _);
        panic!("Ошибка шейдера: {}", String::from_utf8_lossy(&buf));
    }
    s
}

pub unsafe fn program(vs: &str, fs: &str) -> u32 {
    let v = compile(gl::VERTEX_SHADER, vs);
    let f = compile(gl::FRAGMENT_SHADER, fs);
    let p = gl::CreateProgram();
    gl::AttachShader(p, v);
    gl::AttachShader(p, f);
    gl::LinkProgram(p);
    let mut ok = 0;
    gl::GetProgramiv(p, gl::LINK_STATUS, &mut ok);
    if ok == 0 {
        let mut len = 0;
        gl::GetProgramiv(p, gl::INFO_LOG_LENGTH, &mut len);
        let mut buf = vec![0u8; len.max(1) as usize];
        gl::GetProgramInfoLog(p, len, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _);
        panic!("Ошибка линковки: {}", String::from_utf8_lossy(&buf));
    }
    gl::DeleteShader(v);
    gl::DeleteShader(f);
    p
}

pub unsafe fn uniform(p: u32, name: &str) -> i32 {
    let c = CString::new(name).unwrap();
    gl::GetUniformLocation(p, c.as_ptr())
}

pub const WORLD_VS: &str = r#"#version 330 core
layout(location = 0) in vec3 pos;
layout(location = 1) in vec2 uv;
layout(location = 2) in float shade;
uniform mat4 mvp;
out vec2 v_uv;
out float v_shade;
out float v_dist;
void main() {
    gl_Position = mvp * vec4(pos, 1.0);
    v_uv = uv;
    v_shade = shade;
    v_dist = gl_Position.w;
}
"#;

pub const WORLD_FS: &str = r#"#version 330 core
in vec2 v_uv;
in float v_shade;
in float v_dist;
uniform sampler2D tex;
uniform vec3 sky;
uniform float fog_end;
out vec4 color;
void main() {
    vec3 c = texture(tex, v_uv).rgb * v_shade;
    float f = clamp((v_dist - fog_end * 0.6) / (fog_end * 0.4), 0.0, 1.0);
    color = vec4(mix(c, sky, f), 1.0);
}
"#;

const LINE_VS: &str = r#"#version 330 core
layout(location = 0) in vec3 p;
uniform mat4 mvp;
void main() { gl_Position = mvp * vec4(p, 1.0); }
"#;

const LINE_FS: &str = r#"#version 330 core
uniform vec4 col;
out vec4 o;
void main() { o = col; }
"#;

/// Рисование линий: рамка выбранного блока и прицел.
pub struct Lines {
    prog: u32,
    vao: u32,
    vbo: u32,
    mvp: i32,
    col: i32,
}

impl Lines {
    pub unsafe fn new() -> Lines {
        let prog = program(LINE_VS, LINE_FS);
        let (mut vao, mut vbo) = (0, 0);
        gl::GenVertexArrays(1, &mut vao);
        gl::GenBuffers(1, &mut vbo);
        gl::BindVertexArray(vao);
        gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
        gl::VertexAttribPointer(0, 3, gl::FLOAT, gl::FALSE, 12, std::ptr::null());
        gl::EnableVertexAttribArray(0);
        Lines { prog, vao, vbo, mvp: uniform(prog, "mvp"), col: uniform(prog, "col") }
    }

    pub unsafe fn draw(&self, verts: &[f32], mvp: &Mat4, color: [f32; 4]) {
        gl::UseProgram(self.prog);
        gl::UniformMatrix4fv(self.mvp, 1, gl::FALSE, mvp.to_cols_array().as_ptr());
        gl::Uniform4f(self.col, color[0], color[1], color[2], color[3]);
        gl::BindVertexArray(self.vao);
        gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo);
        gl::BufferData(
            gl::ARRAY_BUFFER,
            (verts.len() * 4) as isize,
            verts.as_ptr() as *const _,
            gl::STREAM_DRAW,
        );
        gl::DrawArrays(gl::LINES, 0, (verts.len() / 3) as i32);
    }
}

fn tile_pixel(tile: u32, x: u32, y: u32) -> [u8; 3] {
    let n = hash((x + tile * 16) as i32, y as i32, 77);
    let v = 0.85 + 0.3 * n;
    let (r, g, b): (f32, f32, f32) = match tile {
        0 => (95.0, 159.0, 53.0),
        1 => {
            if y < 4 { (95.0, 159.0, 53.0) } else { (134.0, 96.0, 67.0) }
        }
        2 => (134.0, 96.0, 67.0),
        3 => (125.0, 125.0, 125.0),
        4 => (219.0, 207.0, 163.0),
        5 => {
            if x % 4 == 0 { (80.0, 60.0, 35.0) } else { (102.0, 81.0, 51.0) }
        }
        6 => {
            let dx = (x as f32 - 7.5).abs();
            let dy = (y as f32 - 7.5).abs();
            if (dx.max(dy) as u32) % 3 == 0 { (160.0, 130.0, 80.0) } else { (185.0, 152.0, 98.0) }
        }
        7 => (56.0, 120.0, 40.0),
        8 => {
            if y % 4 == 3 { (120.0, 92.0, 50.0) } else { (180.0, 144.0, 90.0) }
        }
        _ => (200.0, 0.0, 200.0),
    };
    [
        (r * v).min(255.0) as u8,
        (g * v).min(255.0) as u8,
        (b * v).min(255.0) as u8,
    ]
}

/// Текстурный атлас рисуется кодом, внешние файлы не нужны.
pub unsafe fn make_atlas() -> u32 {
    let side = ATLAS_TILES * TILE_PX;
    let mut px = vec![255u8; (side * side * 4) as usize];
    for ty in 0..ATLAS_TILES {
        for tx in 0..ATLAS_TILES {
            let tile = ty * ATLAS_TILES + tx;
            for y in 0..TILE_PX {
                for x in 0..TILE_PX {
                    let c = tile_pixel(tile, x, y);
                    let i = (((ty * TILE_PX + y) * side + tx * TILE_PX + x) * 4) as usize;
                    px[i] = c[0];
                    px[i + 1] = c[1];
                    px[i + 2] = c[2];
                    px[i + 3] = 255;
                }
            }
        }
    }
    let mut tex = 0;
    gl::GenTextures(1, &mut tex);
    gl::BindTexture(gl::TEXTURE_2D, tex);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
    gl::TexImage2D(
        gl::TEXTURE_2D,
        0,
        gl::RGBA8 as i32,
        side as i32,
        side as i32,
        0,
        gl::RGBA,
        gl::UNSIGNED_BYTE,
        px.as_ptr() as *const _,
    );
    tex
}
