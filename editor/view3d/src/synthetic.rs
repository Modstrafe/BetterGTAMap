//! SYNTHETIC buildings, made up here from a few numbers. They are not game
//! assets and must never be shown as such. They let the inspection tools, the
//! renderer and contributors without the game work on something house-shaped.
//!
//! The house stands on z = 0, its front wall faces south (-y) with the outer
//! face at y = 0, and the door is in the middle of it (x = 0).

use crate::scene::{MeshData, MeshId, MeshInstance};
use std::sync::Arc;

/// What fills the doorway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaf {
    /// Nothing: one can walk through.
    None,
    /// A door that is an object of its own.
    Object,
    /// A door shape that belongs to the wall's own mesh.
    Embedded,
    /// No door shape at all, the wall goes on (a painted-on door).
    Flat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct House {
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    pub door: [f32; 2],
    /// Height of the opening's lower edge (a window has some).
    pub sill: f32,
    pub leaf: Leaf,
    /// Inner wall faces, a floor and a ceiling. Without them it is a shell:
    /// only the outside was modelled.
    pub interior: bool,
    /// How many pieces of furniture stand inside.
    pub furniture: usize,
    /// Distance of a second wall behind the door; 0 for none.
    pub block_behind: f32,
    /// Leave out everything but the front wall, as in data decoded only partly.
    pub front_only: bool,
}

impl Default for House {
    fn default() -> Self {
        House {
            width: 8.0,
            depth: 6.0,
            height: 3.0,
            door: [1.0, 2.1],
            sill: 0.0,
            leaf: Leaf::None,
            interior: true,
            furniture: 0,
            block_behind: 0.0,
            front_only: false,
        }
    }
}

/// Ids of the parts of [`House::instances`].
pub const GROUND: MeshId = 1;
pub const BUILDING: MeshId = 2;
pub const DOOR: MeshId = 3;
pub const FURNITURE: MeshId = 100;

/// Wall thickness.
pub const WALL: f32 = 0.2;

#[derive(Default)]
struct Soup {
    p: Vec<[f32; 3]>,
    i: Vec<u32>,
}

impl Soup {
    /// A parallelogram from `o` along `u` and `v`; it faces `u x v`.
    fn quad(&mut self, o: [f32; 3], u: [f32; 3], v: [f32; 3]) {
        let add = |a: [f32; 3], b: [f32; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        let n = self.p.len() as u32;
        self.p.extend([o, add(o, u), add(add(o, u), v), add(o, v)]);
        self.i.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
    }

    /// A rectangle in the plane y = const, facing south or north.
    fn wall_y(&mut self, y: f32, x: [f32; 2], z: [f32; 2], south: bool) {
        if x[1] - x[0] <= 0.0 || z[1] - z[0] <= 0.0 {
            return;
        }
        let up = [0.0, 0.0, z[1] - z[0]];
        if south {
            self.quad([x[0], y, z[0]], [x[1] - x[0], 0.0, 0.0], up);
        } else {
            self.quad([x[1], y, z[0]], [x[0] - x[1], 0.0, 0.0], up);
        }
    }

    /// A rectangle in the plane x = const, facing east or west.
    fn wall_x(&mut self, x: f32, y: [f32; 2], z: [f32; 2], east: bool) {
        let up = [0.0, 0.0, z[1] - z[0]];
        if east {
            self.quad([x, y[0], z[0]], [0.0, y[1] - y[0], 0.0], up);
        } else {
            self.quad([x, y[1], z[0]], [0.0, y[0] - y[1], 0.0], up);
        }
    }

    fn flat(&mut self, z: f32, x: [f32; 2], y: [f32; 2], up: bool) {
        if up {
            self.quad([x[0], y[0], z], [x[1] - x[0], 0.0, 0.0], [0.0, y[1] - y[0], 0.0]);
        } else {
            self.quad([x[0], y[0], z], [0.0, y[1] - y[0], 0.0], [x[1] - x[0], 0.0, 0.0]);
        }
    }

    fn solid(&mut self, lo: [f32; 3], hi: [f32; 3]) {
        let (x, y, z) = ([lo[0], hi[0]], [lo[1], hi[1]], [lo[2], hi[2]]);
        self.wall_y(y[0], x, z, true);
        self.wall_y(y[1], x, z, false);
        self.wall_x(x[0], y, z, false);
        self.wall_x(x[1], y, z, true);
        self.flat(z[0], x, y, false);
        self.flat(z[1], x, y, true);
    }

    fn instance(self, id: MeshId, color: egui::Color32) -> MeshInstance {
        MeshInstance {
            id,
            version: 1,
            data: Arc::new(MeshData::flat_from_triangles(&self.p, &self.i)),
            offset: [0.0; 3],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color,
            texture: None,
            material: Default::default(),
        }
    }
}

impl House {
    /// The house as separate objects: ground, building, door, furniture.
    pub fn instances(&self) -> Vec<MeshInstance> {
        use egui::Color32;
        let (hw, h) = (self.width * 0.5, self.height);
        let (dw, top) = (self.door[0] * 0.5, self.sill + self.door[1]);
        let mut out = Vec::new();

        let mut ground = Soup::default();
        ground.flat(0.0, [-30.0, 30.0], [-30.0, 0.0], true);
        out.push(ground.instance(GROUND, Color32::from_rgb(110, 115, 105)));

        let mut b = Soup::default();
        let hole = self.leaf != Leaf::Flat;
        let mut front = |y: f32, south: bool| {
            if hole {
                b.wall_y(y, [-hw, -dw], [0.0, h], south);
                b.wall_y(y, [dw, hw], [0.0, h], south);
                b.wall_y(y, [-dw, dw], [top, h], south);
                b.wall_y(y, [-dw, dw], [0.0, self.sill], south);
            } else {
                b.wall_y(y, [-hw, hw], [0.0, h], south);
            }
        };
        front(0.0, true);
        if self.interior && !self.front_only {
            front(WALL, false);
        }
        if hole {
            // The sides and the top of the opening, through the wall.
            b.wall_x(-dw, [0.0, WALL], [self.sill, top], true);
            b.wall_x(dw, [0.0, WALL], [self.sill, top], false);
            b.flat(top, [-dw, dw], [0.0, WALL], false);
            b.flat(self.sill, [-dw, dw], [0.0, WALL], true);
        }
        if self.leaf == Leaf::Embedded {
            b.wall_y(0.1, [-dw, dw], [self.sill, top], true);
        }
        if !self.front_only {
            b.wall_y(self.depth, [-hw, hw], [0.0, h], false);
            b.wall_x(-hw, [0.0, self.depth], [0.0, h], false);
            b.wall_x(hw, [0.0, self.depth], [0.0, h], true);
            b.flat(h, [-hw, hw], [0.0, self.depth], true);
            if self.interior {
                let (x, y) = ([-hw + WALL, hw - WALL], [WALL, self.depth - WALL]);
                b.wall_y(y[1], x, [0.0, h], true);
                b.wall_x(x[0], y, [0.0, h], true);
                b.wall_x(x[1], y, [0.0, h], false);
                b.flat(0.0, x, y, true);
                b.flat(h - 0.1, x, y, false);
            }
            if self.block_behind > 0.0 {
                b.wall_y(WALL + self.block_behind, [-hw, hw], [0.0, h], true);
            }
        }
        out.push(b.instance(BUILDING, Color32::from_rgb(205, 190, 165)));

        if self.leaf == Leaf::Object {
            let mut d = Soup::default();
            d.solid([-dw, 0.08, self.sill], [dw, 0.13, top]);
            out.push(d.instance(DOOR, Color32::from_rgb(120, 80, 50)));
        }
        for n in 0..self.furniture {
            let x = -hw + 1.2 + (n as f32 * 1.4) % (self.width - 2.4).max(0.1);
            let y = self.depth - 1.2;
            let mut f = Soup::default();
            f.solid([x - 0.4, y - 0.4, 0.0], [x + 0.4, y + 0.4, 0.8]);
            out.push(f.instance(FURNITURE + n as u64, Color32::from_rgb(90, 120, 160)));
        }
        out
    }
}
