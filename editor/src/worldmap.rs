//! Offscreen top-down raster of a placed world region, as a PNG — no GL context,
//! no window. Where `worldobj` writes a wireframe for an external 3D viewer, this
//! produces a flat map image directly, so an authentic world region can be
//! *visually* verified headlessly (REND-03, WORLD-02 offscreen verification).
//!
//! Orthographic top-down: each tile's XY footprint is filled into the image,
//! coloured by height (Z), large tiles first so small detail stays on top. Scene
//! framing is world-space within `radius` of the region focus.

use crate::worldregion::WorldRegion;
use image::{Rgb, RgbImage};

/// A height ramp: low (deep blue) → mid (green/yellow) → high (red/white).
fn height_color(t: f32) -> Rgb<u8> {
    let t = t.clamp(0.0, 1.0);
    // Four-stop ramp.
    let stops = [
        (0.00, [20.0, 30.0, 70.0]),
        (0.35, [30.0, 120.0, 120.0]),
        (0.65, [210.0, 200.0, 90.0]),
        (1.00, [240.0, 120.0, 90.0]),
    ];
    let mut c = stops[stops.len() - 1].1;
    for w in stops.windows(2) {
        let (a, ca) = w[0];
        let (b, cb) = w[1];
        if t >= a && t <= b {
            let u = if (b - a).abs() < 1e-6 { 0.0 } else { (t - a) / (b - a) };
            c = [
                ca[0] + (cb[0] - ca[0]) * u,
                ca[1] + (cb[1] - ca[1]) * u,
                ca[2] + (cb[2] - ca[2]) * u,
            ];
            break;
        }
    }
    Rgb([c[0] as u8, c[1] as u8, c[2] as u8])
}

/// Render the tiles within `radius` of the focus as a top-down PNG image of side
/// `px` pixels (clamped to a sane range). Returns the image plus the number of
/// tiles drawn. World X increases rightward, world Y increases upward.
pub fn region_topdown(region: &WorldRegion, radius: f32, px: u32) -> (RgbImage, usize) {
    let px = px.clamp(64, 8192);
    let mut img = RgbImage::from_pixel(px, px, Rgb([12, 14, 18]));
    let near = region.near(radius);
    if near.is_empty() {
        return (img, 0);
    }
    // World bounds of the drawn tiles (footprint corners).
    let (mut minx, mut maxx, mut miny, mut maxy) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
    let (mut minz, mut maxz) = (f32::INFINITY, f32::NEG_INFINITY);
    for t in &near {
        minx = minx.min(t.center[0] - t.size[0] * 0.5);
        maxx = maxx.max(t.center[0] + t.size[0] * 0.5);
        miny = miny.min(t.center[1] - t.size[1] * 0.5);
        maxy = maxy.max(t.center[1] + t.size[1] * 0.5);
        minz = minz.min(t.center[2]);
        maxz = maxz.max(t.center[2]);
    }
    let margin = 4.0f32;
    let span = (maxx - minx).max(maxy - miny).max(1.0);
    let scale = (px as f32 - 2.0 * margin) / span;
    let zspan = (maxz - minz).max(1.0);
    // World (x,y) -> pixel (col,row); image row 0 is top, so flip Y.
    let to_px = |wx: f32, wy: f32| -> (i64, i64) {
        let col = margin + (wx - minx) * scale;
        let row = (px as f32 - margin) - (wy - miny) * scale;
        (col as i64, row as i64)
    };
    // Draw large footprints first so small tiles stay visible on top.
    let mut order: Vec<usize> = (0..near.len()).collect();
    order.sort_by(|&a, &b| {
        let fa = near[a].size[0] * near[a].size[1];
        let fb = near[b].size[0] * near[b].size[1];
        fb.partial_cmp(&fa).unwrap_or(std::cmp::Ordering::Equal)
    });
    let w = px as i64;
    for &i in &order {
        let t = near[i];
        let (x0, y1) = to_px(t.center[0] - t.size[0] * 0.5, t.center[1] - t.size[1] * 0.5);
        let (x1, y0) = to_px(t.center[0] + t.size[0] * 0.5, t.center[1] + t.size[1] * 0.5);
        let color = height_color((t.center[2] - minz) / zspan);
        // At least one pixel even for tiny footprints.
        let (xa, xb) = (x0.min(x1).clamp(0, w - 1), (x0.max(x1)).clamp(0, w - 1));
        let (ya, yb) = (y0.min(y1).clamp(0, w - 1), (y0.max(y1)).clamp(0, w - 1));
        for y in ya..=yb {
            for x in xa..=xb {
                img.put_pixel(x as u32, y as u32, color);
            }
        }
    }
    (img, near.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_non_bg(img: &RgbImage) -> usize {
        img.pixels().filter(|p| **p != Rgb([12, 14, 18])).count()
    }

    #[test]
    fn single_tile_draws_pixels() {
        let mut r = WorldRegion::from_csv("cx,cy,cz,sx,sy,sz\n0,0,0,100,100,10\n");
        r.focus_on([0.0, 0.0, 0.0]);
        let (img, n) = region_topdown(&r, 500.0, 128);
        assert_eq!(n, 1);
        assert!(count_non_bg(&img) > 100, "a 100 m tile fills many pixels");
    }

    #[test]
    fn empty_region_is_blank_but_valid() {
        let r = WorldRegion::from_csv("cx,cy,cz,sx,sy,sz\n");
        let (img, n) = region_topdown(&r, 500.0, 128);
        assert_eq!(n, 0);
        assert_eq!(count_non_bg(&img), 0);
        assert_eq!(img.dimensions(), (128, 128));
    }

    #[test]
    fn two_tiles_land_in_different_places() {
        // One tile far left, one far right: both should paint, at opposite sides.
        let mut r = WorldRegion::from_csv("cx,cy,cz,sx,sy,sz\n-1000,0,0,50,50,5\n1000,0,0,50,50,5\n");
        r.focus_on([0.0, 0.0, 0.0]);
        let (img, n) = region_topdown(&r, 5000.0, 256);
        assert_eq!(n, 2);
        // Scan full image height: a wide, flat world sits as a thin horizontal
        // strip (aspect preserved), so restricting to top rows would miss it.
        let painted_in = |xa: u32, xb: u32| (0..256u32)
            .flat_map(|y| (xa..xb).map(move |x| (x, y)))
            .any(|(x, y)| *img.get_pixel(x, y) != Rgb([12, 14, 18]));
        assert!(painted_in(0, 128) && painted_in(128, 256), "both halves painted");
    }

    #[test]
    fn radius_limits_tiles() {
        let mut r = WorldRegion::from_csv("cx,cy,cz,sx,sy,sz\n0,0,0,20,20,5\n5000,0,0,20,20,5\n");
        r.focus_on([0.0, 0.0, 0.0]);
        let (_, n) = region_topdown(&r, 1000.0, 128);
        assert_eq!(n, 1, "the far tile is outside the radius");
    }
}
