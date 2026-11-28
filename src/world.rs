use std::collections::HashMap;

pub const CS: i32 = 16; // размер чанка по X и Z
pub const WH: i32 = 64; // высота мира
pub const SEA: i32 = 28;

pub const AIR: u8 = 0;
pub const GRASS: u8 = 1;
pub const DIRT: u8 = 2;
pub const STONE: u8 = 3;
pub const SAND: u8 = 4;
pub const LOG: u8 = 5;
pub const LEAVES: u8 = 6;
pub const PLANKS: u8 = 7;

pub struct Chunk {
    pub blocks: Vec<u8>,
}

impl Chunk {
    #[inline]
    pub fn idx(x: i32, y: i32, z: i32) -> usize {
        ((y * CS + z) * CS + x) as usize
    }
}

pub struct World {
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub seed: u32,
}

impl World {
    pub fn new(seed: u32) -> World {
        World { chunks: HashMap::new(), seed }
    }

    /// Блок по мировым координатам. Незагруженный чанк считается воздухом.
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 {
            return STONE;
        }
        if y >= WH {
            return AIR;
        }
        match self.chunks.get(&(x.div_euclid(CS), z.div_euclid(CS))) {
            Some(c) => c.blocks[Chunk::idx(x.rem_euclid(CS), y, z.rem_euclid(CS))],
            None => AIR,
        }
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, b: u8) {
        if y < 0 || y >= WH {
            return;
        }
        if let Some(c) = self.chunks.get_mut(&(x.div_euclid(CS), z.div_euclid(CS))) {
            c.blocks[Chunk::idx(x.rem_euclid(CS), y, z.rem_euclid(CS))] = b;
        }
    }

    /// Твёрдость для физики. Незагруженный чанк считается твёрдым, чтобы игрок не проваливался.
    pub fn is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        if y < 0 {
            return true;
        }
        if y >= WH {
            return false;
        }
        match self.chunks.get(&(x.div_euclid(CS), z.div_euclid(CS))) {
            Some(c) => c.blocks[Chunk::idx(x.rem_euclid(CS), y, z.rem_euclid(CS))] != AIR,
            None => true,
        }
    }

    pub fn top_y(&self, x: i32, z: i32) -> i32 {
        let mut y = WH - 1;
        while y > 0 && self.get(x, y, z) == AIR {
            y -= 1;
        }
        y
    }
}

pub fn hash(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((z as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_246_822_519));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xff_ffff) as f32 / 16_777_215.0
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let xf = x.floor();
    let zf = z.floor();
    let fx = x - xf;
    let fz = z - zf;
    let (xi, zi) = (xf as i32, zf as i32);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash(xi, zi, seed);
    let b = hash(xi + 1, zi, seed);
    let c = hash(xi, zi + 1, seed);
    let d = hash(xi + 1, zi + 1, seed);
    lerp(lerp(a, b, sx), lerp(c, d, sx), sz)
}

fn fbm(x: f32, z: f32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for i in 0..4u32 {
        sum += value_noise(x * freq, z * freq, seed.wrapping_add(i * 101)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

pub fn terrain_height(x: i32, z: i32, seed: u32) -> i32 {
    let n = fbm(x as f32 * 0.015, z as f32 * 0.015, seed);
    let h = 14.0 + n * 40.0;
    (h as i32).clamp(1, WH - 10)
}

pub fn generate_chunk(cx: i32, cz: i32, seed: u32) -> Chunk {
    let mut blocks = vec![AIR; (CS * WH * CS) as usize];
    let mut heights = [[0i32; 16]; 16];

    for lz in 0..CS {
        for lx in 0..CS {
            let wx = cx * CS + lx;
            let wz = cz * CS + lz;
            let h = terrain_height(wx, wz, seed);
            heights[lz as usize][lx as usize] = h;
            let beach = h <= SEA + 1;
            for y in 0..=h {
                let b = if y == h {
                    if beach { SAND } else { GRASS }
                } else if y >= h - 3 {
                    if beach { SAND } else { DIRT }
                } else {
                    STONE
                };
                blocks[Chunk::idx(lx, y, lz)] = b;
            }
        }
    }

    // Деревья: только внутри чанка с отступом, чтобы крона не вылезала за границу.
    for lz in 2..CS - 2 {
        for lx in 2..CS - 2 {
            let h = heights[lz as usize][lx as usize];
            if blocks[Chunk::idx(lx, h, lz)] != GRASS {
                continue;
            }
            let wx = cx * CS + lx;
            let wz = cz * CS + lz;
            if hash(wx, wz, seed ^ 0x9e37) >= 0.012 {
                continue;
            }
            let th = if hash(wx, wz, seed ^ 0x51ed) > 0.5 { 5 } else { 4 };
            for dy in (th - 2)..=(th + 1) {
                let r: i32 = if dy >= th { 1 } else { 2 };
                for dz in -r..=r {
                    for dx in -r..=r {
                        if r == 2 && dx.abs() == 2 && dz.abs() == 2 {
                            continue;
                        }
                        let (x, y, z) = (lx + dx, h + dy, lz + dz);
                        let i = Chunk::idx(x, y, z);
                        if blocks[i] == AIR {
                            blocks[i] = LEAVES;
                        }
                    }
                }
            }
            for dy in 1..=th {
                blocks[Chunk::idx(lx, h + dy, lz)] = LOG;
            }
        }
    }

    Chunk { blocks }
}
