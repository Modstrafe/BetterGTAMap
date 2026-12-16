//! Colours and a few tunables of the view.

use crate::math::Vec3;
use egui::Color32;

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// Background straight up.
    pub sky: Color32,
    /// Background at the horizon.
    pub horizon: Color32,
    /// Background below the horizon.
    pub ground: Color32,
    pub grid: Color32,
    /// Tint and outline of selected boxes.
    pub selected: Color32,
    /// Outline of the box under the mouse.
    pub hovered: Color32,
    /// Draw box and marker labels.
    pub labels: bool,
    /// Labels of boxes further than this (metres) are left out, except the
    /// selected one.
    pub label_distance: f32,
    /// Draw the compass in the top-right corner.
    pub compass: bool,
    /// Mouse look sensitivity.
    pub degrees_per_point: f32,
    /// Solids fade into the horizon colour between these distances
    /// (metres from the camera); `None`: no fading.
    pub fog: Option<(f32, f32)>,
    pub light: Light,
    /// Only the [`MAX_LAMPS`] nearest to the camera shine.
    pub lamps: Vec<Lamp>,
}

pub const MAX_LAMPS: usize = 16;

/// A lamp: light from one point all round, less with the distance and none
/// beyond `reach`. It casts no shadows, so it shines through walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub at: Vec3,
    /// May be above 1.
    pub color: [f32; 3],
    pub reach: f32,
}

/// One sun and an even light where it does not reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Towards the sun; any length.
    pub from: Vec3,
    /// How bright the shade is, 0 to 1.
    pub shade: f32,
    pub color: [f32; 3],
}

impl Default for Light {
    fn default() -> Self {
        Light { from: Vec3::new(0.35, -0.55, 0.76), shade: 0.38, color: [1.0; 3] }
    }
}

impl Default for Style {
    fn default() -> Self {
        Style {
            sky: Color32::from_rgb(92, 128, 168),
            horizon: Color32::from_rgb(178, 190, 200),
            ground: Color32::from_rgb(62, 66, 60),
            grid: Color32::from_rgb(210, 215, 220),
            selected: Color32::from_rgb(86, 186, 172),
            hovered: Color32::from_rgb(240, 240, 240),
            labels: true,
            label_distance: 45.0,
            compass: true,
            degrees_per_point: 0.25,
            fog: None,
            light: Light::default(),
            lamps: Vec::new(),
        }
    }
}
