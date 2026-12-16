//! Unpacks what `EXT_meshopt_compression` and `KHR_meshopt_compression` put in
//! the place of a view of a glTF file. Written after the specification of the
//! second (Khronos, CC-BY 4.0), which has the first in it as "version 0".
//!
//! Corners of triangles are unpacked by the crate `meshopt-rs`. Its vertex
//! decoder knows version 0 only, and its filter for rotations takes negative
//! numbers for large ones, so both are done here.

/// A view as the file describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packed {
    pub count: usize,
    pub stride: usize,
    pub mode: Mode,
    pub filter: Filter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Attributes,
    Triangles,
    Indices,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    None,
    /// Directions, as a point on an unfolded octahedron.
    Octahedral,
    /// Rotations without their largest number.
    Quaternion,
    /// Numbers as a 24-bit value and an 8-bit power of two.
    Exponential,
    /// Colours as brightness and two differences.
    Color,
}

impl Packed {
    /// What the extension says, checked.
    pub fn from_json(v: &serde_json::Value) -> Option<Packed> {
        let number = |k: &str| v.get(k)?.as_u64().and_then(|n| usize::try_from(n).ok());
        let p = Packed {
            count: number("count")?,
            stride: number("byteStride")?,
            mode: match v.get("mode")?.as_str()? {
                "ATTRIBUTES" => Mode::Attributes,
                "TRIANGLES" => Mode::Triangles,
                "INDICES" => Mode::Indices,
                _ => return None,
            },
            filter: match v.get("filter").map_or(Some("NONE"), |f| f.as_str())? {
                "NONE" => Filter::None,
                "OCTAHEDRAL" => Filter::Octahedral,
                "QUATERNION" => Filter::Quaternion,
                "EXPONENTIAL" => Filter::Exponential,
                "COLOR" => Filter::Color,
                _ => return None,
            },
        };
        let stride = match (p.mode, p.filter) {
            (Mode::Attributes, Filter::None | Filter::Exponential) => p.stride.is_multiple_of(4) && (4..=256).contains(&p.stride),
            (Mode::Attributes, Filter::Octahedral | Filter::Color) => matches!(p.stride, 4 | 8),
            (Mode::Attributes, Filter::Quaternion) => p.stride == 8,
            (_, Filter::None) => matches!(p.stride, 2 | 4),
            _ => false,
        };
        (stride && (p.mode != Mode::Triangles || p.count.is_multiple_of(3))).then_some(p)
    }

    /// Bytes it has when it is unpacked.
    pub fn bytes(&self) -> Option<usize> {
        self.count.checked_mul(self.stride)
    }

    pub fn unpack(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        let wrong = || "packed data is damaged".to_owned();
        if self.mode == Mode::Attributes {
            let mut out = attributes(data, self.count, self.stride).ok_or_else(wrong)?;
            self.filter.apply(&mut out, self.stride);
            return Ok(out);
        }
        let mut list = vec![0u32; self.count];
        let done = match self.mode {
            Mode::Triangles => meshopt_rs::index::buffer::decode_index_buffer(&mut list, data),
            _ => meshopt_rs::index::sequence::decode_index_sequence(&mut list, data),
        };
        done.map_err(|_| wrong())?;
        Ok(match self.stride {
            2 => list.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect(),
            _ => list.iter().flat_map(|i| i.to_le_bytes()).collect(),
        })
    }
}

/// Elements in a group.
const GROUP: usize = 16;
/// Elements in a block, at most.
const BLOCK: usize = 256;

/// Takes bytes from the front.
fn take<'a>(data: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (a, b) = data.split_at_checked(n)?;
    *data = b;
    Some(a)
}

/// The differences of one byte of `n` elements. `widths` are the bits a group
/// may have, by the number in the header.
fn deltas(data: &mut &[u8], out: &mut [u8; BLOCK], n: usize, widths: [u8; 4]) -> Option<()> {
    let groups = n.div_ceil(GROUP);
    let header = take(data, groups.div_ceil(4))?;
    for (g, out) in out.chunks_exact_mut(GROUP).take(groups).enumerate() {
        match widths[usize::from(header[g / 4] >> (g % 4 * 2) & 3)] {
            0 => out.fill(0),
            8 => out.copy_from_slice(take(data, GROUP)?),
            bits => {
                let (short, per) = (take(data, GROUP * usize::from(bits) / 8)?, 8 / usize::from(bits));
                let most = (1u8 << bits) - 1;
                for (k, v) in out.iter_mut().enumerate() {
                    // Single bits are counted from below, the others from above.
                    let place = if bits == 1 { k % per } else { per - 1 - k % per };
                    *v = short[k / per] >> (place * usize::from(bits)) & most;
                    if *v == most {
                        *v = take(data, 1)?[0];
                    }
                }
            }
        }
    }
    Some(())
}

/// "Mode 0" of the specification. None when the data is not what it should be.
fn attributes(data: &[u8], count: usize, stride: usize) -> Option<Vec<u8>> {
    let newer = match data.first()? {
        0xa0 => false,
        0xa1 => true,
        _ => return None,
    };
    let channels = stride / 4;
    let tail = if newer { stride + channels } else { stride };
    let body = data.len().checked_sub(tail.max(if newer { 24 } else { 32 }))?;
    let (mut left, (first, modes)) = (data.get(1..body)?, data[data.len() - tail..].split_at(stride));
    if modes.iter().any(|m| m & 15 > 2 || (m & 15 < 2 && m >> 4 != 0)) {
        return None;
    }
    let mut last = first.to_vec();
    let mut out = vec![0u8; count.checked_mul(stride)?];
    let mut planes = [[0u8; BLOCK]; 4];
    for block in out.chunks_mut(((8192 / stride) & !(GROUP - 1)).min(BLOCK) * stride) {
        let n = block.len() / stride;
        let control = if newer { take(&mut left, channels)? } else { &[] };
        for c in 0..channels {
            for (k, plane) in planes.iter_mut().enumerate() {
                match control.get(c).map(|b| b >> (k * 2) & 3) {
                    None => deltas(&mut left, plane, n, [0, 2, 4, 8])?,
                    Some(0) => deltas(&mut left, plane, n, [0, 1, 2, 4])?,
                    Some(1) => deltas(&mut left, plane, n, [1, 2, 4, 8])?,
                    Some(2) => plane.fill(0),
                    Some(_) => plane[..n].copy_from_slice(take(&mut left, n)?),
                }
            }
            let before: &mut [u8; 4] = (&mut last[c * 4..c * 4 + 4]).try_into().ok()?;
            let mode = modes.get(c).copied().unwrap_or(0);
            for (i, to) in block.chunks_exact_mut(stride).enumerate() {
                let d = [planes[0][i], planes[1][i], planes[2][i], planes[3][i]];
                let was = u32::from_le_bytes(*before);
                let now = match mode & 15 {
                    0 => std::array::from_fn(|k| before[k].wrapping_add(d[k] >> 1 ^ (d[k] & 1).wrapping_neg())),
                    1 => {
                        let half = |k: usize| {
                            let (d, b) = (u16::from_le_bytes([d[k], d[k + 1]]), u16::from_le_bytes([before[k], before[k + 1]]));
                            b.wrapping_add(d >> 1 ^ (d & 1).wrapping_neg()).to_le_bytes()
                        };
                        let (a, b) = (half(0), half(2));
                        [a[0], a[1], b[0], b[1]]
                    }
                    // Packing turned it to the left (vertexcodec.cpp of zeux/meshoptimizer says so; the specification leaves it open).
                    _ => (was ^ u32::from_le_bytes(d).rotate_right(u32::from(mode >> 4))).to_le_bytes(),
                };
                to[c * 4..c * 4 + 4].copy_from_slice(&now);
                *before = now;
            }
        }
    }
    left.is_empty().then_some(out)
}

impl Filter {
    fn apply(self, data: &mut [u8], stride: usize) {
        // Numbers of 8 or 16 bits by fours, as whole numbers.
        let by_four = |data: &mut [u8], signed: bool, f: &dyn Fn([i32; 4], f32) -> [i32; 4]| {
            let most = ((1u32 << (stride * 2 - u32::from(signed) as usize)) - 1) as f32;
            for e in data.chunks_exact_mut(stride) {
                let v: [i32; 4] = match stride {
                    4 if signed => std::array::from_fn(|k| i32::from(e[k] as i8)),
                    4 => std::array::from_fn(|k| i32::from(e[k])),
                    _ if signed => std::array::from_fn(|k| i32::from(i16::from_le_bytes([e[k * 2], e[k * 2 + 1]]))),
                    _ => std::array::from_fn(|k| i32::from(u16::from_le_bytes([e[k * 2], e[k * 2 + 1]]))),
                };
                for (to, v) in e.chunks_exact_mut(stride / 4).zip(f(v, most)) {
                    to.copy_from_slice(&v.to_le_bytes()[..stride / 4]);
                }
            }
        };
        match self {
            Filter::None => {}
            Filter::Octahedral => by_four(data, true, &|v, most| {
                let one = v[2].max(1) as f32;
                let (x, y) = (v[0] as f32 / one, v[1] as f32 / one);
                let z = 1.0 - x.abs() - y.abs();
                let t = z.min(0.0);
                let (x, y) = (x - t.copysign(x), y - t.copysign(y));
                let k = most / (x * x + y * y + z * z).sqrt().max(1e-9);
                [(x * k).round() as i32, (y * k).round() as i32, (z * k).round() as i32, v[3]]
            }),
            Filter::Quaternion => by_four(data, true, &|v, most| {
                let one = (v[3] | 3) as f32 * std::f32::consts::SQRT_2;
                let [x, y, z] = [v[0], v[1], v[2]].map(|n| n as f32 / one);
                let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
                let largest = (v[3] & 3) as usize;
                let mut out = [0; 4];
                [w, x, y, z].iter().enumerate().for_each(|(k, n)| out[(largest + k) % 4] = (n * most).round() as i32);
                out
            }),
            Filter::Exponential => {
                for e in data.chunks_exact_mut(4) {
                    let v = i32::from_le_bytes([e[0], e[1], e[2], e[3]]);
                    let n = f64::from(v << 8 >> 8) * f64::from(v >> 24).exp2();
                    e.copy_from_slice(&(n as f32).to_le_bytes());
                }
            }
            Filter::Color => by_four(data, false, &|v, most| {
                let signed = |n: i32| if stride == 4 { i32::from(n as u8 as i8) } else { i32::from(n as u16 as i16) };
                // The highest bit that is set says how many there are.
                let all = (1i64 << (32 - (v[3] as u32).leading_zeros())) as f32 - 1.0;
                let (y, co, cg) = (v[0], signed(v[1]), signed(v[2]));
                let a = v[3] & (all as i32 >> 1);
                let k = most / all.max(1.0);
                [y + co - cg, y + cg, y - co - cg, a << 1 | (a & 1)].map(|n| (n as f32 * k).round().clamp(0.0, most) as i32)
            }),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Packs as the specification says, always in the way that is asked for:
    /// `control` for every byte, `mode` for every four.
    fn packed(data: &[u8], stride: usize, control: u8, mode: u8) -> Vec<u8> {
        let first = vec![7u8; stride];
        let (mut out, mut last) = (vec![0xa1], first.clone());
        for block in data.chunks(((8192 / stride) & !15).min(256) * stride) {
            let mut planes = vec![Vec::new(); stride];
            for e in block.chunks_exact(stride) {
                for c in (0..stride).step_by(4) {
                    let (was, now): ([u8; 4], [u8; 4]) = (last[c..c + 4].try_into().unwrap(), e[c..c + 4].try_into().unwrap());
                    let d = match mode & 15 {
                        0 => std::array::from_fn(|k| {
                            let d = now[k].wrapping_sub(was[k]);
                            d << 1 ^ (d >> 7).wrapping_neg()
                        }),
                        1 => {
                            let half = |k: usize| {
                                let d = u16::from_le_bytes([now[k], now[k + 1]]).wrapping_sub(u16::from_le_bytes([was[k], was[k + 1]]));
                                (d << 1 ^ (d >> 15).wrapping_neg()).to_le_bytes()
                            };
                            [half(0)[0], half(0)[1], half(2)[0], half(2)[1]]
                        }
                        _ => (u32::from_le_bytes(now) ^ u32::from_le_bytes(was)).rotate_left(u32::from(mode >> 4)).to_le_bytes(),
                    };
                    (0..4).for_each(|k| planes[c + k].push(d[k]));
                }
                last.copy_from_slice(e);
            }
            out.extend(std::iter::repeat_n(control * 0b0101_0101, stride / 4));
            for mut p in planes {
                if control == 3 {
                    out.extend(p);
                    continue;
                }
                p.resize(p.len().next_multiple_of(16), 0);
                let widths = if control == 0 { [0u8, 1, 2, 4] } else { [1, 2, 4, 8] };
                let groups: Vec<&[u8]> = p.chunks(16).collect();
                // Every width in turn, so that each is read.
                let pick = |g: usize| match g % 4 {
                    0 if control == 0 && groups[g].iter().any(|v| *v != 0) => 3,
                    k => k,
                };
                for four in (0..groups.len()).step_by(4) {
                    out.push((four..groups.len().min(four + 4)).map(|g| (pick(g) as u8) << (g % 4 * 2)).sum());
                }
                for (g, v) in groups.iter().enumerate() {
                    let bits = usize::from(widths[pick(g)]);
                    if bits == 0 {
                        continue;
                    }
                    if bits == 8 {
                        out.extend(*v);
                        continue;
                    }
                    let most = (1u8 << bits) - 1;
                    for part in v.chunks(8 / bits) {
                        let at = |k: usize| if bits == 1 { k } else { 8 / bits - 1 - k };
                        out.push(part.iter().enumerate().map(|(k, v)| v.min(&most) << (at(k) * bits)).sum());
                    }
                    out.extend(v.iter().filter(|v| **v >= most));
                }
            }
        }
        let tail = stride + stride / 4;
        out.extend(std::iter::repeat_n(0, 24usize.saturating_sub(tail)));
        out.extend(first);
        out.extend(std::iter::repeat_n(mode, stride / 4));
        out
    }

    /// Numbers that repeat, creep and jump.
    fn numbers(n: usize) -> Vec<u8> {
        (0..n).map(|i| if i % 97 < 40 { (i / 64) as u8 } else { (i * i / 7) as u8 }).collect()
    }

    #[test]
    fn vertices_come_out_as_they_went_in() {
        for stride in [4, 12, 20, 64, 256] {
            for count in [1, 15, 16, 17, 300, 1000] {
                let data = numbers(stride * count);
                for control in [0, 1, 3] {
                    for mode in [0, 1, 2, 0x52, 0xf2] {
                        let p = packed(&data, stride, control, mode);
                        assert!(attributes(&p, count, stride).as_ref() == Some(&data), "{stride} {count} {control} {mode:x}");
                        assert!(attributes(&p[..p.len() - 1], count, stride) != Some(data.clone()));
                    }
                }
                // All the same: nothing but the control bytes is written.
                let same = packed(&vec![7; stride * count], stride, 2, 0);
                assert!(control_only(&same, stride, count));
            }
        }
        for bad in [0x03, 0x10, 0x21] {
            assert!(attributes(&packed(&numbers(64), 4, 3, bad), 16, 4).is_none());
        }
    }

    fn control_only(p: &[u8], stride: usize, count: usize) -> bool {
        // The packer above writes planes of bytes for anything but "literal", so take them out.
        let blocks = count.div_ceil(((8192 / stride) & !15).min(256));
        let mut short = vec![0xa1];
        short.extend(std::iter::repeat_n(0xaa, blocks * stride / 4));
        short.extend(&p[p.len() - (stride + stride / 4).max(24)..]);
        attributes(&short, count, stride) == Some(vec![7; stride * count])
    }

    #[test]
    fn the_older_kind_is_read_too() {
        let data: Vec<[u8; 12]> = numbers(12 * 500).chunks_exact(12).map(|c| c.try_into().unwrap()).collect();
        let mut b = vec![0; meshopt_rs::vertex::buffer::encode_vertex_buffer_bound(data.len(), 12)];
        let n = meshopt_rs::vertex::buffer::encode_vertex_buffer(&mut b, &data, meshopt_rs::vertex::VertexEncodingVersion::V0).unwrap();
        assert_eq!(attributes(&b[..n], 500, 12), Some(data.concat()));
    }

    #[test]
    fn corners_come_out_as_they_went_in() {
        let list: Vec<u32> = (0..200).flat_map(|i| [i, i + 1, i + 2]).collect();
        let mut b = vec![0; 8000];
        let v = || meshopt_rs::index::IndexEncodingVersion::V1;
        let n = meshopt_rs::index::sequence::encode_index_sequence(&mut b, &list, v());
        let p = Packed { count: list.len(), stride: 4, mode: Mode::Indices, filter: Filter::None };
        assert_eq!(p.unpack(&b[..n]).unwrap(), list.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>());
        let n = meshopt_rs::index::buffer::encode_index_buffer(&mut b, &list, v()).unwrap();
        let p = Packed { stride: 2, mode: Mode::Triangles, ..p };
        // A triangle may begin with another of its corners.
        let out: Vec<u32> = p.unpack(&b[..n]).unwrap().chunks_exact(2).map(|b| u32::from(u16::from_le_bytes([b[0], b[1]]))).collect();
        for (a, b) in out.chunks_exact(3).zip(list.chunks_exact(3)) {
            assert!((0..3).any(|k| (0..3).all(|j| a[(j + k) % 3] == b[j])), "{a:?} {b:?}");
        }
        assert!(p.unpack(&b[..n - 1]).is_err());
    }

    #[test]
    fn filters_give_back_directions_turns_numbers_and_colours() {
        let filtered = |f: Filter, v: &[i16]| -> Vec<i16> {
            let mut b: Vec<u8> = v.iter().flat_map(|n| n.to_le_bytes()).collect();
            f.apply(&mut b, 8);
            b.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
        };
        // Straight up, and down with the corners folded over; the last number stays.
        assert_eq!(filtered(Filter::Octahedral, &[0, 0, 511, -5, 511, 511, 511, 9, -511, 0, 511, 0]), [0, 0, 32767, -5, 0, 0, -32767, 9, -32767, 0, 0, 0]);
        let mut small = [0u8, 0, 127, 3];
        Filter::Octahedral.apply(&mut small, 4);
        assert_eq!(small, [0, 0, 127, 3]);
        // A quarter turn about x, whose number is negative: the largest is the third.
        let half = (32767.0 / 2f32.sqrt()).round() as i16;
        let turn = filtered(Filter::Quaternion, &[0, -2047, 0, 2047 & !3 | 2]);
        assert!((turn[0] + half).abs() < 20 && turn[1] == 0 && (turn[2] - half).abs() < 20 && turn[3] == 0, "{turn:?}");
        let mut b: Vec<u8> = [(-3i32 << 24) | 12, 2 << 24 | (0xff_ffff & -5)].iter().flat_map(|v| v.to_le_bytes()).collect();
        Filter::Exponential.apply(&mut b, 4);
        assert_eq!(b, [1.5f32, -20.0].map(f32::to_le_bytes).concat());
        // Red, of 8 bits, and not see-through.
        let mut red = [64u8, 127, (-64i8) as u8, 255];
        Filter::Color.apply(&mut red, 4);
        assert_eq!(red, [255, 0, 1, 255]);
        let mut none = [0u8; 4];
        Filter::Color.apply(&mut none, 4);
        assert_eq!(none, [0; 4]);
    }

    #[test]
    fn damaged_data_is_refused_and_never_crashes() {
        let good = packed(&numbers(12 * 300), 12, 1, 1);
        for at in 0..good.len() {
            for to in [0, 0x55, 255] {
                let mut b = good.clone();
                b[at] = to;
                let _ = attributes(&b, 300, 12);
                assert!(attributes(&good[..at], 300, 12).is_none());
                for mode in [Mode::Triangles, Mode::Indices] {
                    b[0] = if mode == Mode::Triangles { 0xe1 } else { 0xd1 };
                    let _ = Packed { count: 300, stride: 4, mode, filter: Filter::None }.unpack(&b);
                }
            }
        }
        use serde_json::json;
        let of = |v| Packed::from_json(&v);
        assert!(of(json!({"count": 6, "byteStride": 2, "mode": "TRIANGLES"})).is_some());
        assert!(of(json!({"count": 5, "byteStride": 2, "mode": "TRIANGLES"})).is_none());
        assert!(of(json!({"count": 6, "byteStride": 6, "mode": "ATTRIBUTES"})).is_none());
        assert!(of(json!({"count": 6, "byteStride": 12, "mode": "ATTRIBUTES", "filter": "COLOR"})).is_none());
        assert!(of(json!({"count": 6, "byteStride": 4, "mode": "SOMETHING"})).is_none());
    }
}
