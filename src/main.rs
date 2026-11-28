mod gfx;
mod mesh;
mod world;

use glam::{Mat4, Vec3};
use glutin::dpi::LogicalSize;
use glutin::event::{DeviceEvent, ElementState, Event, MouseButton, VirtualKeyCode, WindowEvent};
use glutin::event_loop::{ControlFlow, EventLoop};
use glutin::window::{CursorGrabMode, Window, WindowBuilder};
use glutin::{Api, ContextBuilder, GlProfile, GlRequest};
use mesh::Mesh;
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use world::*;

type Meshes = HashMap<(i32, i32), Option<Mesh>>;

const GEN_BUDGET: usize = 2; // чанков генерации за кадр
const MESH_BUDGET: usize = 3; // мешей за кадр
const SKY: [f32; 3] = [0.53, 0.81, 0.92];
const HOTBAR: [u8; 7] = [GRASS, DIRT, STONE, SAND, LOG, LEAVES, PLANKS];
const HOTBAR_NAMES: [&str; 7] = ["Трава", "Земля", "Камень", "Песок", "Бревно", "Листва", "Доски"];

struct Player {
    pos: Vec3, // ноги
    vel: Vec3,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
    fly: bool,
}

impl Player {
    fn eye(&self) -> Vec3 {
        self.pos + Vec3::new(0.0, 1.62, 0.0)
    }
    fn dir(&self) -> Vec3 {
        Vec3::new(
            self.pitch.cos() * self.yaw.cos(),
            self.pitch.sin(),
            self.pitch.cos() * self.yaw.sin(),
        )
    }
}

fn collides(w: &World, p: Vec3) -> bool {
    let x0 = (p.x - 0.3).floor() as i32;
    let x1 = (p.x + 0.3 - 1e-4).floor() as i32;
    let y0 = p.y.floor() as i32;
    let y1 = (p.y + 1.8 - 1e-4).floor() as i32;
    let z0 = (p.z - 0.3).floor() as i32;
    let z1 = (p.z + 0.3 - 1e-4).floor() as i32;
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                if w.is_solid(x, y, z) {
                    return true;
                }
            }
        }
    }
    false
}

/// Двигает по одной оси маленькими шагами. true — упёрлись в блок.
fn move_axis(w: &World, pos: &mut Vec3, axis: usize, delta: f32) -> bool {
    let steps = (delta.abs() / 0.05).ceil().max(1.0) as i32;
    let step = delta / steps as f32;
    for _ in 0..steps {
        pos[axis] += step;
        if collides(w, *pos) {
            pos[axis] -= step;
            if axis == 1 && delta < 0.0 {
                pos.y = pos.y.floor(); // ровно на поверхность
            }
            return true;
        }
    }
    false
}

fn update_player(p: &mut Player, w: &World, keys: &HashSet<VirtualKeyCode>, dt: f32) {
    let fwd = Vec3::new(p.yaw.cos(), 0.0, p.yaw.sin());
    let right = Vec3::new(-p.yaw.sin(), 0.0, p.yaw.cos());
    let mut wish = Vec3::ZERO;
    if keys.contains(&VirtualKeyCode::W) { wish += fwd; }
    if keys.contains(&VirtualKeyCode::S) { wish -= fwd; }
    if keys.contains(&VirtualKeyCode::D) { wish += right; }
    if keys.contains(&VirtualKeyCode::A) { wish -= right; }
    if wish.length_squared() > 0.0 {
        wish = wish.normalize();
    }

    if p.fly {
        let mut v = wish * 16.0;
        if keys.contains(&VirtualKeyCode::Space) { v.y += 12.0; }
        if keys.contains(&VirtualKeyCode::LShift) { v.y -= 12.0; }
        p.pos += v * dt;
        p.vel = Vec3::ZERO;
        return;
    }

    let speed = if keys.contains(&VirtualKeyCode::LControl) { 7.0 } else { 4.5 };
    p.vel.x = wish.x * speed;
    p.vel.z = wish.z * speed;
    p.vel.y = (p.vel.y - 28.0 * dt).max(-50.0);
    if p.on_ground && keys.contains(&VirtualKeyCode::Space) {
        p.vel.y = 8.5;
        p.on_ground = false;
    }

    let mut pos = p.pos;
    if move_axis(w, &mut pos, 0, p.vel.x * dt) { p.vel.x = 0.0; }
    if move_axis(w, &mut pos, 2, p.vel.z * dt) { p.vel.z = 0.0; }
    let hit_y = move_axis(w, &mut pos, 1, p.vel.y * dt);
    p.on_ground = hit_y && p.vel.y < 0.0;
    if hit_y {
        p.vel.y = 0.0;
    }
    p.pos = pos;
}

/// Воксельный рейкаст (DDA). Возвращает (блок попадания, предыдущая пустая клетка).
fn raycast(w: &World, o: Vec3, d: Vec3, max: f32) -> Option<([i32; 3], [i32; 3])> {
    let o = [o.x, o.y, o.z];
    let d = [d.x, d.y, d.z];
    let mut cell = [o[0].floor() as i32, o[1].floor() as i32, o[2].floor() as i32];
    let mut step = [0i32; 3];
    let mut tmax = [f32::INFINITY; 3];
    let mut tdelta = [f32::INFINITY; 3];
    for i in 0..3 {
        if d[i].abs() > 1e-8 {
            step[i] = if d[i] > 0.0 { 1 } else { -1 };
            tdelta[i] = 1.0 / d[i].abs();
            let frac = if d[i] > 0.0 { cell[i] as f32 + 1.0 - o[i] } else { o[i] - cell[i] as f32 };
            tmax[i] = frac * tdelta[i];
        }
    }
    let mut prev = cell;
    loop {
        if w.get(cell[0], cell[1], cell[2]) != AIR {
            return Some((cell, prev));
        }
        let axis = if tmax[0] < tmax[1] && tmax[0] < tmax[2] {
            0
        } else if tmax[1] < tmax[2] {
            1
        } else {
            2
        };
        if tmax[axis] > max {
            return None;
        }
        prev = cell;
        cell[axis] += step[axis];
        tmax[axis] += tdelta[axis];
    }
}

fn rebuild(world: &World, meshes: &mut Meshes, key: (i32, i32)) {
    let data = mesh::build_chunk(world, key.0, key.1);
    let new = unsafe { Mesh::upload(&data) };
    if let Some(Some(old)) = meshes.insert(key, new) {
        unsafe { old.delete() };
    }
}

/// Перестраивает чанк с изменённым блоком и соседей, если блок на границе.
fn refresh(world: &World, meshes: &mut Meshes, x: i32, z: i32) {
    let (cx, cz) = (x.div_euclid(CS), z.div_euclid(CS));
    let (lx, lz) = (x.rem_euclid(CS), z.rem_euclid(CS));
    let mut keys = vec![(cx, cz)];
    if lx == 0 { keys.push((cx - 1, cz)); }
    if lx == CS - 1 { keys.push((cx + 1, cz)); }
    if lz == 0 { keys.push((cx, cz - 1)); }
    if lz == CS - 1 { keys.push((cx, cz + 1)); }
    for k in keys {
        if world.chunks.contains_key(&k) && meshes.contains_key(&k) {
            rebuild(world, meshes, k);
        }
    }
}

fn offsets_sorted(r: i32) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for dz in -(r + 1)..=(r + 1) {
        for dx in -(r + 1)..=(r + 1) {
            if dx * dx + dz * dz <= (r + 1) * (r + 1) {
                v.push((dx, dz));
            }
        }
    }
    v.sort_by_key(|&(dx, dz)| dx * dx + dz * dz);
    v
}

fn manage_chunks(world: &mut World, meshes: &mut Meshes, offs: &[(i32, i32)], pc: (i32, i32), r: i32) {
    let mut gens = 0;
    for &(dx, dz) in offs {
        let k = (pc.0 + dx, pc.1 + dz);
        if !world.chunks.contains_key(&k) {
            if gens >= GEN_BUDGET {
                break;
            }
            let c = generate_chunk(k.0, k.1, world.seed);
            world.chunks.insert(k, c);
            gens += 1;
        }
    }
    let mut built = 0;
    for &(dx, dz) in offs {
        if dx * dx + dz * dz > r * r {
            continue;
        }
        let k = (pc.0 + dx, pc.1 + dz);
        if meshes.contains_key(&k) {
            continue;
        }
        let ready = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .all(|&(ox, oz)| world.chunks.contains_key(&(k.0 + ox, k.1 + oz)));
        if !ready {
            continue;
        }
        if built >= MESH_BUDGET {
            break;
        }
        rebuild(world, meshes, k);
        built += 1;
    }
    // выгрузка далёких чанков
    let far = |k: &(i32, i32), lim: i32| {
        let (dx, dz) = (k.0 - pc.0, k.1 - pc.1);
        dx * dx + dz * dz > lim * lim
    };
    let gone: Vec<_> = meshes.keys().filter(|k| far(k, r + 2)).cloned().collect();
    for k in gone {
        if let Some(Some(m)) = meshes.remove(&k) {
            unsafe { m.delete() };
        }
    }
    world.chunks.retain(|k, _| !far(k, r + 3));
}

fn set_grab(window: &Window, grab: bool) {
    if grab {
        let _ = window.set_cursor_grab(CursorGrabMode::Confined);
    } else {
        let _ = window.set_cursor_grab(CursorGrabMode::None);
    }
    window.set_cursor_visible(!grab);
}

fn outline(b: [i32; 3]) -> Vec<f32> {
    let e = 0.003;
    let (x0, y0, z0) = (b[0] as f32 - e, b[1] as f32 - e, b[2] as f32 - e);
    let (x1, y1, z1) = (b[0] as f32 + 1.0 + e, b[1] as f32 + 1.0 + e, b[2] as f32 + 1.0 + e);
    let c = [
        [x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1],
        [x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1],
    ];
    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    let mut v = Vec::new();
    for (a, b) in edges {
        v.extend_from_slice(&c[a]);
        v.extend_from_slice(&c[b]);
    }
    v
}

fn main() {
    let radius: i32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8).clamp(2, 24);
    let seed: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1337);

    let el = EventLoop::new();
    let wb = WindowBuilder::new()
        .with_title("MineRust")
        .with_inner_size(LogicalSize::new(1280.0, 720.0));
    let ctx = ContextBuilder::new()
        .with_gl(GlRequest::Specific(Api::OpenGl, (3, 3)))
        .with_gl_profile(GlProfile::Core)
        .with_depth_buffer(24)
        .with_vsync(true)
        .build_windowed(wb, &el)
        .expect("Не удалось создать контекст OpenGL 3.3. Обновите драйвер видеокарты.");
    let ctx = unsafe { ctx.make_current().unwrap() };
    gl::load_with(|s| ctx.get_proc_address(s) as *const _);

    let (prog, atlas, lines, mvp_loc, tex_loc, sky_loc, fog_loc) = unsafe {
        let prog = gfx::program(gfx::WORLD_VS, gfx::WORLD_FS);
        (
            prog,
            gfx::make_atlas(),
            gfx::Lines::new(),
            gfx::uniform(prog, "mvp"),
            gfx::uniform(prog, "tex"),
            gfx::uniform(prog, "sky"),
            gfx::uniform(prog, "fog_end"),
        )
    };

    let mut world = World::new(seed);
    let mut meshes: Meshes = HashMap::new();
    let offs = offsets_sorted(radius);

    // стартовая генерация данных вокруг спавна
    for &(dx, dz) in &offs {
        world.chunks.insert((dx, dz), generate_chunk(dx, dz, seed));
    }
    let spawn_y = world.top_y(8, 8) as f32 + 1.0;
    let mut player = Player {
        pos: Vec3::new(8.5, spawn_y, 8.5),
        vel: Vec3::ZERO,
        yaw: 0.8,
        pitch: -0.3,
        on_ground: false,
        fly: false,
    };

    let mut keys: HashSet<VirtualKeyCode> = HashSet::new();
    let mut grabbed = false;
    let mut selected = 0usize;
    let mut last = Instant::now();
    let mut fps_timer = Instant::now();
    let mut frames = 0u32;

    el.run(move |event, _, flow| {
        *flow = ControlFlow::Poll;
        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => *flow = ControlFlow::Exit,
                WindowEvent::Resized(size) => ctx.resize(size),
                WindowEvent::Focused(false) => {
                    grabbed = false;
                    set_grab(ctx.window(), false);
                    keys.clear();
                }
                WindowEvent::KeyboardInput { input, .. } => {
                    if let Some(k) = input.virtual_keycode {
                        if input.state == ElementState::Pressed {
                            if !keys.contains(&k) {
                                match k {
                                    VirtualKeyCode::Escape => {
                                        grabbed = false;
                                        set_grab(ctx.window(), false);
                                    }
                                    VirtualKeyCode::F => player.fly = !player.fly,
                                    VirtualKeyCode::Key1 => selected = 0,
                                    VirtualKeyCode::Key2 => selected = 1,
                                    VirtualKeyCode::Key3 => selected = 2,
                                    VirtualKeyCode::Key4 => selected = 3,
                                    VirtualKeyCode::Key5 => selected = 4,
                                    VirtualKeyCode::Key6 => selected = 5,
                                    VirtualKeyCode::Key7 => selected = 6,
                                    _ => {}
                                }
                            }
                            keys.insert(k);
                        } else {
                            keys.remove(&k);
                        }
                    }
                }
                WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                    if !grabbed {
                        grabbed = true;
                        set_grab(ctx.window(), true);
                    } else if let Some((hit, prev)) = raycast(&world, player.eye(), player.dir(), 6.0) {
                        match button {
                            MouseButton::Left => {
                                world.set(hit[0], hit[1], hit[2], AIR);
                                refresh(&world, &mut meshes, hit[0], hit[2]);
                            }
                            MouseButton::Right if hit != prev => {
                                world.set(prev[0], prev[1], prev[2], HOTBAR[selected]);
                                if collides(&world, player.pos) {
                                    world.set(prev[0], prev[1], prev[2], AIR); // нельзя ставить в себя
                                } else {
                                    refresh(&world, &mut meshes, prev[0], prev[2]);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            },
            Event::DeviceEvent { event: DeviceEvent::MouseMotion { delta }, .. } => {
                if grabbed {
                    player.yaw += delta.0 as f32 * 0.0025;
                    player.pitch = (player.pitch - delta.1 as f32 * 0.0025).clamp(-1.55, 1.55);
                }
            }
            Event::MainEventsCleared => {
                let now = Instant::now();
                let dt = (now - last).as_secs_f32().min(0.05);
                last = now;

                update_player(&mut player, &world, &keys, dt);
                let pc = ((player.pos.x / 16.0).floor() as i32, (player.pos.z / 16.0).floor() as i32);
                manage_chunks(&mut world, &mut meshes, &offs, pc, radius);

                let size = ctx.window().inner_size();
                if size.width == 0 || size.height == 0 {
                    return;
                }
                let aspect = size.width as f32 / size.height as f32;
                let eye = player.eye();
                let dir = player.dir();
                let proj = Mat4::perspective_rh_gl(70f32.to_radians(), aspect, 0.1, 600.0);
                let view = Mat4::look_to_rh(eye, dir, Vec3::Y);
                let mvp = proj * view;

                unsafe {
                    gl::Viewport(0, 0, size.width as i32, size.height as i32);
                    gl::ClearColor(SKY[0], SKY[1], SKY[2], 1.0);
                    gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
                    gl::Enable(gl::DEPTH_TEST);
                    gl::Enable(gl::CULL_FACE);

                    gl::UseProgram(prog);
                    gl::UniformMatrix4fv(mvp_loc, 1, gl::FALSE, mvp.to_cols_array().as_ptr());
                    gl::Uniform3f(sky_loc, SKY[0], SKY[1], SKY[2]);
                    gl::Uniform1f(fog_loc, (radius * 16 - 8) as f32);
                    gl::ActiveTexture(gl::TEXTURE0);
                    gl::BindTexture(gl::TEXTURE_2D, atlas);
                    gl::Uniform1i(tex_loc, 0);
                    for (k, m) in meshes.iter() {
                        if let Some(m) = m {
                            let center = Vec3::new(k.0 as f32 * 16.0 + 8.0, 32.0, k.1 as f32 * 16.0 + 8.0);
                            if (center - eye).dot(dir) < -30.0 {
                                continue; // чанк позади камеры
                            }
                            m.draw();
                        }
                    }

                    gl::Disable(gl::CULL_FACE);
                    if grabbed {
                        if let Some((hit, _)) = raycast(&world, eye, dir, 6.0) {
                            lines.draw(&outline(hit), &mvp, [0.0, 0.0, 0.0, 1.0]);
                        }
                        gl::Disable(gl::DEPTH_TEST);
                        let (cx, cy) = (0.025 / aspect, 0.025);
                        let cross = [-cx, 0.0, 0.0, cx, 0.0, 0.0, 0.0, -cy, 0.0, 0.0, cy, 0.0];
                        lines.draw(&cross, &Mat4::IDENTITY, [1.0, 1.0, 1.0, 1.0]);
                    }
                }
                ctx.swap_buffers().unwrap();

                frames += 1;
                if fps_timer.elapsed().as_secs_f32() >= 0.5 {
                    let fps = frames as f32 / fps_timer.elapsed().as_secs_f32();
                    ctx.window().set_title(&format!(
                        "MineRust | FPS {:.0} | XYZ {:.1} {:.1} {:.1} | Блок: {} | {}{}",
                        fps,
                        player.pos.x,
                        player.pos.y,
                        player.pos.z,
                        HOTBAR_NAMES[selected],
                        if player.fly { "полёт | " } else { "" },
                        if grabbed { "Esc — отпустить мышь" } else { "клик — захватить мышь" },
                    ));
                    frames = 0;
                    fps_timer = Instant::now();
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_world() -> World {
        let mut w = World::new(1337);
        for dz in -2..=2 {
            for dx in -2..=2 {
                w.chunks.insert((dx, dz), generate_chunk(dx, dz, 1337));
            }
        }
        w
    }

    #[test]
    fn mesh_is_built_and_hidden_faces_are_culled() {
        let w = small_world();
        let data = mesh::build_chunk(&w, 0, 0);
        assert!(!data.is_empty());
        assert_eq!(data.len() % 36, 0); // 6 вершин * 6 float на грань
        // сплошной куб блоков внутри не даёт внутренних граней
        assert!(data.len() / 36 < (CS * CS * WH) as usize);
    }

    #[test]
    fn player_lands_on_ground_and_raycast_hits() {
        let w = small_world();
        let top = w.top_y(8, 8);
        let mut p = Player {
            pos: Vec3::new(8.5, top as f32 + 5.0, 8.5),
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: -1.5,
            on_ground: false,
            fly: false,
        };
        let keys = HashSet::new();
        for _ in 0..200 {
            update_player(&mut p, &w, &keys, 1.0 / 60.0);
        }
        assert!(p.on_ground);
        assert!((p.pos.y - (top as f32 + 1.0)).abs() < 1e-3);
        let hit = raycast(&w, p.eye(), Vec3::new(0.0, -1.0, 0.0), 6.0).unwrap();
        assert_eq!(hit.0[1], top);
    }
}
