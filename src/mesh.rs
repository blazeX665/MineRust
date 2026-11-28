use crate::gfx::ATLAS_TILES;
use crate::world::*;

pub struct Mesh {
    vao: u32,
    vbo: u32,
    count: i32,
}

impl Mesh {
    /// Вершина: x y z u v shade (6 float). Пустой меш не создаётся.
    pub unsafe fn upload(data: &[f32]) -> Option<Mesh> {
        if data.is_empty() {
            return None;
        }
        let (mut vao, mut vbo) = (0, 0);
        gl::GenVertexArrays(1, &mut vao);
        gl::GenBuffers(1, &mut vbo);
        gl::BindVertexArray(vao);
        gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
        gl::BufferData(
            gl::ARRAY_BUFFER,
            (data.len() * 4) as isize,
            data.as_ptr() as *const _,
            gl::STATIC_DRAW,
        );
        let stride = 6 * 4;
        gl::VertexAttribPointer(0, 3, gl::FLOAT, gl::FALSE, stride, std::ptr::null());
        gl::EnableVertexAttribArray(0);
        gl::VertexAttribPointer(1, 2, gl::FLOAT, gl::FALSE, stride, (3 * 4) as *const _);
        gl::EnableVertexAttribArray(1);
        gl::VertexAttribPointer(2, 1, gl::FLOAT, gl::FALSE, stride, (5 * 4) as *const _);
        gl::EnableVertexAttribArray(2);
        Some(Mesh { vao, vbo, count: (data.len() / 6) as i32 })
    }

    pub unsafe fn draw(&self) {
        gl::BindVertexArray(self.vao);
        gl::DrawArrays(gl::TRIANGLES, 0, self.count);
    }

    pub unsafe fn delete(&self) {
        gl::DeleteBuffers(1, &self.vbo);
        gl::DeleteVertexArrays(1, &self.vao);
    }
}

// Грани: нормаль, 4 угла против часовой стрелки (если смотреть снаружи), затенение.
const FACES: [([i32; 3], [[f32; 3]; 4], f32); 6] = [
    ([1, 0, 0], [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]], 0.8),
    ([-1, 0, 0], [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]], 0.8),
    ([0, 1, 0], [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], 1.0),
    ([0, -1, 0], [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]], 0.5),
    ([0, 0, 1], [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]], 0.7),
    ([0, 0, -1], [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]], 0.7),
];
const UVS: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

// Номера граней: 2 — верх, 3 — низ, остальные — бока.
fn tile_for(block: u8, face: usize) -> u32 {
    match block {
        GRASS => match face {
            2 => 0,
            3 => 2,
            _ => 1,
        },
        DIRT => 2,
        STONE => 3,
        SAND => 4,
        LOG => match face {
            2 | 3 => 6,
            _ => 5,
        },
        LEAVES => 7,
        PLANKS => 8,
        _ => 3,
    }
}

/// Меш чанка с отсечением скрытых граней (грань рисуется только рядом с воздухом).
pub fn build_chunk(world: &World, cx: i32, cz: i32) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    let Some(chunk) = world.chunks.get(&(cx, cz)) else {
        return out;
    };
    let t = ATLAS_TILES as f32;
    for y in 0..WH {
        for lz in 0..CS {
            for lx in 0..CS {
                let b = chunk.blocks[Chunk::idx(lx, y, lz)];
                if b == AIR {
                    continue;
                }
                let wx = cx * CS + lx;
                let wz = cz * CS + lz;
                for (f, (n, corners, shade)) in FACES.iter().enumerate() {
                    if world.get(wx + n[0], y + n[1], wz + n[2]) != AIR {
                        continue;
                    }
                    let tile = tile_for(b, f);
                    let (col, row) = ((tile % ATLAS_TILES) as f32, (tile / ATLAS_TILES) as f32);
                    for &i in &[0usize, 1, 2, 0, 2, 3] {
                        let c = corners[i];
                        let uv = UVS[i];
                        out.push(wx as f32 + c[0]);
                        out.push(y as f32 + c[1]);
                        out.push(wz as f32 + c[2]);
                        out.push((col + 0.002 + uv[0] * 0.996) / t);
                        out.push((row + 0.002 + uv[1] * 0.996) / t);
                        out.push(*shade);
                    }
                }
            }
        }
    }
    out
}
