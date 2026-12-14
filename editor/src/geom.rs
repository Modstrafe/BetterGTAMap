//! Plain geometry for the top-down canvas: snapping, rotated rectangles and
//! the mapping between metres and screen points.
//!
//! World axes: x east, y north. Headings are degrees counter-clockwise from
//! north, as the game counts them (0 = north, 90 = west).

/// Rounds `v` to the nearest multiple of `step`.
pub fn snap(v: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return v;
    }
    let r = (v / step).round() * step;
    // Remove float noise such as 0.30000000000000004.
    (r * 1e6).round() / 1e6
}

/// Keeps a heading within 0..360.
pub fn wrap_heading(h: f64) -> f64 {
    let r = h.rem_euclid(360.0);
    if (r - 360.0).abs() < 1e-9 {
        0.0
    } else {
        r
    }
}

/// Rotates a local vector (x right/east, y forward/north) by `heading` degrees
/// counter-clockwise.
pub fn rotate(v: [f64; 2], heading: f64) -> [f64; 2] {
    let (s, c) = heading.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// The four corners of a `size = [width, depth]` rectangle centred at `center`
/// and turned by `heading`, in world metres.
pub fn rect_corners(center: [f64; 2], size: [f64; 2], heading: f64) -> [[f64; 2]; 4] {
    let (hw, hd) = (size[0] / 2.0, size[1] / 2.0);
    let local = [[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]];
    local.map(|p| {
        let r = rotate(p, heading);
        [center[0] + r[0], center[1] + r[1]]
    })
}

/// Whether `p` lies inside the rotated rectangle (edges count as inside).
pub fn point_in_rotated_rect(p: [f64; 2], center: [f64; 2], size: [f64; 2], heading: f64) -> bool {
    let d = [p[0] - center[0], p[1] - center[1]];
    let local = rotate(d, -heading);
    local[0].abs() <= size[0] / 2.0 + 1e-9 && local[1].abs() <= size[1] / 2.0 + 1e-9
}

pub fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

pub fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The canvas view: which point of the plan sits in the middle of the canvas
/// and how many screen points one metre takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: [f64; 2],
    pub scale: f64,
}

impl Default for View {
    fn default() -> Self {
        View {
            center: [0.0, 4.0],
            scale: 40.0,
        }
    }
}

pub const MIN_SCALE: f64 = 2.0;
pub const MAX_SCALE: f64 = 400.0;

impl View {
    /// Metres to screen, given the canvas centre on screen. North is up.
    pub fn to_screen(&self, w: [f64; 2], screen_center: [f64; 2]) -> [f64; 2] {
        [
            screen_center[0] + (w[0] - self.center[0]) * self.scale,
            screen_center[1] - (w[1] - self.center[1]) * self.scale,
        ]
    }

    pub fn to_world(&self, s: [f64; 2], screen_center: [f64; 2]) -> [f64; 2] {
        [
            self.center[0] + (s[0] - screen_center[0]) / self.scale,
            self.center[1] - (s[1] - screen_center[1]) / self.scale,
        ]
    }

    /// Zooms by `factor`, keeping the plan point under `cursor` where it is.
    pub fn zoom_at(&mut self, factor: f64, cursor: [f64; 2], screen_center: [f64; 2]) {
        let before = self.to_world(cursor, screen_center);
        self.scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        let after = self.to_world(cursor, screen_center);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }

    /// Moves the view by a screen-space drag.
    pub fn pan_by_screen(&mut self, delta: [f64; 2]) {
        self.center[0] -= delta[0] / self.scale;
        self.center[1] += delta[1] / self.scale;
    }

    /// Fits the box `min..max` (metres) into a canvas of `size` points.
    pub fn fit(&mut self, min: [f64; 2], max: [f64; 2], size: [f64; 2]) {
        let w = (max[0] - min[0]).max(4.0) + 4.0;
        let h = (max[1] - min[1]).max(4.0) + 4.0;
        self.center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
        self.scale = (size[0] / w).min(size[1] / h).clamp(MIN_SCALE, MAX_SCALE);
    }
}

/// The step of the grid lines that are drawn at this zoom: 1 m when there is
/// room, else 5 m, 25 m, ...
pub fn grid_step(scale: f64) -> f64 {
    let mut step = 1.0;
    while step * scale < 8.0 {
        step *= 5.0;
    }
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn snapping() {
        assert_eq!(snap(0.34, 0.1), 0.3);
        assert_eq!(snap(0.35000001, 0.1), 0.4);
        assert_eq!(snap(-1.26, 0.1), -1.3);
        assert_eq!(snap(0.1 + 0.2, 0.1), 0.3);
        assert_eq!(snap(7.3, 0.0), 7.3);
        assert_eq!(snap(22.0, 15.0), 15.0);
        assert_eq!(snap(23.0, 15.0), 30.0);
    }

    #[test]
    fn headings_wrap() {
        assert_eq!(wrap_heading(375.0), 15.0);
        assert_eq!(wrap_heading(-15.0), 345.0);
        assert_eq!(wrap_heading(360.0), 0.0);
    }

    #[test]
    fn rotation_is_counter_clockwise_from_north() {
        // Facing north, then turned 90 degrees: facing west.
        let r = rotate([0.0, 1.0], 90.0);
        assert!(close(r[0], -1.0) && close(r[1], 0.0));
    }

    #[test]
    fn hit_test_rotated_rect() {
        // A long thin box: 4 m wide (east-west), 1 m deep.
        let c = [10.0, 10.0];
        let size = [4.0, 1.0];
        assert!(point_in_rotated_rect([11.9, 10.0], c, size, 0.0));
        assert!(!point_in_rotated_rect([10.0, 11.9], c, size, 0.0));
        // Turned 90 degrees, it runs north-south.
        assert!(!point_in_rotated_rect([11.9, 10.0], c, size, 90.0));
        assert!(point_in_rotated_rect([10.0, 11.9], c, size, 90.0));
        // At 45 degrees the far end is on the diagonal.
        let d = 1.9 / 2f64.sqrt();
        assert!(point_in_rotated_rect([10.0 + d, 10.0 + d], c, size, 45.0));
        assert!(!point_in_rotated_rect([10.0 + d, 10.0 - d], c, size, 45.0));
        // Corners agree with the hit test.
        for p in rect_corners(c, size, 30.0) {
            let inward = [p[0] + (c[0] - p[0]) * 0.01, p[1] + (c[1] - p[1]) * 0.01];
            assert!(point_in_rotated_rect(inward, c, size, 30.0));
        }
    }

    #[test]
    fn view_round_trip_and_zoom_to_cursor() {
        let mut v = View { center: [3.0, -2.0], scale: 20.0 };
        let sc = [400.0, 300.0];
        let w = [5.5, 1.25];
        let s = v.to_screen(w, sc);
        let back = v.to_world(s, sc);
        assert!(close(back[0], w[0]) && close(back[1], w[1]));
        // North is up on screen.
        assert!(v.to_screen([3.0, 0.0], sc)[1] < v.to_screen([3.0, -2.0], sc)[1]);

        let cursor = [500.0, 250.0];
        let under = v.to_world(cursor, sc);
        v.zoom_at(1.7, cursor, sc);
        let still = v.to_world(cursor, sc);
        assert!(close(under[0], still[0]) && close(under[1], still[1]));
        v.zoom_at(1e9, cursor, sc);
        assert_eq!(v.scale, MAX_SCALE);
    }

    #[test]
    fn grid_step_grows_when_zoomed_out() {
        assert_eq!(grid_step(40.0), 1.0);
        assert_eq!(grid_step(4.0), 5.0);
        assert_eq!(grid_step(0.5), 25.0);
    }
}
