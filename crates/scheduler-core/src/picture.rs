//! Finding a small picture (a button, an icon) inside a larger one (a window), so a
//! step can recognise what to click by how it looks instead of where it is.

use base64::Engine as _;

/// Largest side of a picture to look for, in pixels.
pub const MAX_SIDE: u32 = 600;
pub const MIN_SIDE: u32 = 6;
/// Longest encoded picture accepted in a task.
const MAX_ENCODED: usize = 1_500_000;
/// How alike two pictures must be (1.0 = identical). Lower after resizing, which blurs edges.
const ALIKE: f64 = 0.9;
const ALIKE_RESIZED: f64 = 0.8;
/// A runner-up this close to the best match makes it ambiguous.
const CLEAR_LEAD: f64 = 0.03;

/// An RGB image, three bytes per pixel, rows from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    pub x: usize,
    pub y: usize,
    pub score: f64,
}

impl Picture {
    pub fn from_base64(text: &str) -> Result<Self, String> {
        let bad = |_| "The button's picture is damaged. Pick it again".to_string();
        if text.len() > MAX_ENCODED {
            return Err("The button's picture is too large. Pick a smaller area".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| bad(e.to_string()))?;
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|e| bad(e.to_string()))?;
        // Check the size before allocating: imported tasks can contain anything.
        let (w, h) = (reader.info().width, reader.info().height);
        if !(MIN_SIDE..=MAX_SIDE).contains(&w) || !(MIN_SIDE..=MAX_SIDE).contains(&h) {
            return Err(format!("The button's picture must be {MIN_SIDE} to {MAX_SIDE} pixels wide and high"));
        }
        let mut data = vec![0; w as usize * h as usize * 4];
        let info = reader.next_frame(&mut data).map_err(|e| bad(e.to_string()))?;
        let channels = info.color_type.samples();
        let rgb = data[..info.buffer_size()]
            .chunks_exact(channels)
            .flat_map(|p| if channels >= 3 { [p[0], p[1], p[2]] } else { [p[0]; 3] })
            .collect();
        Ok(Self { width: w as usize, height: h as usize, rgb })
    }

    pub fn to_base64(&self) -> Result<String, String> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&self.rgb).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(base64::engine::general_purpose::STANDARD.encode(out))
    }

    fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.width + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    /// A part of the picture. The area must lie within it.
    pub fn crop(&self, left: usize, top: usize, width: usize, height: usize) -> Self {
        let rgb = (top..top + height)
            .flat_map(|y| &self.rgb[(y * self.width + left) * 3..(y * self.width + left + width) * 3])
            .copied()
            .collect();
        Self { width, height, rgb }
    }

    /// Resize smoothly, for a screen that now uses a different scale.
    pub fn resized(&self, factor: f64) -> Self {
        let width = ((self.width as f64 * factor).round() as usize).max(1);
        let height = ((self.height as f64 * factor).round() as usize).max(1);
        let mut rgb = Vec::with_capacity(width * height * 3);
        let at = |i: usize, n: usize| {
            let p = ((i as f64 + 0.5) / factor - 0.5).clamp(0.0, (n - 1) as f64);
            (p as usize, (p as usize + 1).min(n - 1), p.fract())
        };
        for y in 0..height {
            let (y0, y1, fy) = at(y, self.height);
            for x in 0..width {
                let (x0, x1, fx) = at(x, self.width);
                let (a, b, c, d) = (self.pixel(x0, y0), self.pixel(x1, y0), self.pixel(x0, y1), self.pixel(x1, y1));
                for k in 0..3 {
                    let top = a[k] as f64 * (1.0 - fx) + b[k] as f64 * fx;
                    let bottom = c[k] as f64 * (1.0 - fx) + d[k] as f64 * fx;
                    rgb.push((top * (1.0 - fy) + bottom * fy).round() as u8);
                }
            }
        }
        Self { width, height, rgb }
    }

    fn mean(&self) -> [f64; 3] {
        let mut sum = [0f64; 3];
        for p in self.rgb.as_chunks::<3>().0 {
            (0..3).for_each(|k| sum[k] += p[k] as f64);
        }
        sum.map(|s| s / (self.width * self.height) as f64)
    }

    /// Nothing but (nearly) one colour: it would "match" any empty area.
    pub fn is_plain(&self) -> bool {
        let m = self.mean();
        let far = |p: &[u8; 3]| (0..3).any(|k| (p[k] as f64 - m[k]).abs() > 24.0);
        self.rgb.as_chunks::<3>().0.iter().filter(|p| far(p)).count() < 8
    }

    /// Places in `scene` that look like this picture, best first and without overlaps.
    pub fn find_in(&self, scene: &Picture, min_score: f64) -> Vec<Match> {
        if self.width > scene.width || self.height > scene.height || self.is_plain() {
            return Vec::new();
        }
        let mean = self.mean();
        let probes = self.probes(&mean);
        let allowed_misses = probes.len() * 3 / 10;
        let mut hits = Vec::new();
        for y in 0..=scene.height - self.height {
            'next: for x in 0..=scene.width - self.width {
                // A few telling pixels rule out nearly every position cheaply.
                let mut misses = 0;
                for (px, py, want) in &probes {
                    let got = scene.pixel(x + px, y + py);
                    if (0..3).any(|k| got[k].abs_diff(want[k]) > 70) {
                        misses += 1;
                        if misses > allowed_misses {
                            continue 'next;
                        }
                    }
                }
                let score = self.likeness(scene, x, y, &mean);
                if score >= min_score && self.same_shapes(scene, x, y, min_score < ALIKE) {
                    hits.push(Match { x, y, score });
                }
            }
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut out: Vec<Match> = Vec::new();
        for h in hits {
            let overlaps =
                |o: &Match| o.x.abs_diff(h.x) < self.width.div_ceil(2) && o.y.abs_diff(h.y) < self.height.div_ceil(2);
            if !out.iter().any(overlaps) {
                out.push(h);
            }
        }
        out
    }

    /// Pixels that stand out come first, then some of the background.
    fn probes(&self, mean: &[f64; 3]) -> Vec<(usize, usize, [u8; 3])> {
        let mut all: Vec<(f64, usize, usize)> = (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .map(|(x, y)| {
                let p = self.pixel(x, y);
                ((0..3).map(|k| (p[k] as f64 - mean[k]).abs()).sum(), x, y)
            })
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let spread = |range: std::ops::Range<usize>, n: usize| {
            let step = (range.len() / n).max(1);
            range.step_by(step).take(n)
        };
        let (n, edge) = (all.len(), all.len() / 8);
        spread(0..edge.max(1), 16)
            .chain(spread(n / 2..n, 16))
            .map(|i| (all[i].1, all[i].2, self.pixel(all[i].1, all[i].2)))
            .collect()
    }

    /// Catches what an overall score misses: a small symbol that differs on an otherwise
    /// identical button. Every pixel needs a similar one close by, in both directions, so
    /// slightly shifted or smoothed edges still pass.
    fn same_shapes(&self, scene: &Picture, x: usize, y: usize, resized: bool) -> bool {
        let (reach, tolerance, share) = if resized { (1, 90, 250) } else { (1, 64, 1000) };
        let allowed = 2 + self.width * self.height / share;
        let there = scene.crop(x, y, self.width, self.height);
        let near = |a: &Picture, b: &Picture, px: usize, py: usize| {
            let want = a.pixel(px, py);
            let alike = |bx, by| {
                let got = b.pixel(bx, by);
                (0..3).all(|k| got[k].abs_diff(want[k]) <= tolerance)
            };
            alike(px, py)
                || (py.saturating_sub(reach)..=(py + reach).min(b.height - 1))
                    .any(|by| (px.saturating_sub(reach)..=(px + reach).min(b.width - 1)).any(|bx| alike(bx, by)))
        };
        let mut odd = 0;
        for py in 0..self.height {
            for px in 0..self.width {
                odd += usize::from(!near(self, &there, px, py)) + usize::from(!near(&there, self, px, py));
                if odd > allowed {
                    return false;
                }
            }
        }
        true
    }

    /// Normalised cross-correlation, per colour channel so a shared background colour
    /// doesn't count as likeness. 0 when the overall colour differs a lot.
    fn likeness(&self, scene: &Picture, x: usize, y: usize, mean: &[f64; 3]) -> f64 {
        let n = (self.width * self.height) as f64;
        let (mut sb, mut sbb, mut saa, mut sab) = ([0f64; 3], [0f64; 3], [0f64; 3], [0f64; 3]);
        for row in 0..self.height {
            let a0 = row * self.width * 3;
            let b0 = ((y + row) * scene.width + x) * 3;
            let a = &self.rgb[a0..a0 + self.width * 3];
            let b = &scene.rgb[b0..b0 + self.width * 3];
            for (pa, pb) in a.as_chunks::<3>().0.iter().zip(b.as_chunks::<3>().0) {
                for k in 0..3 {
                    let (va, vb) = (pa[k] as f64 - mean[k], pb[k] as f64);
                    saa[k] += va * va;
                    sab[k] += va * vb;
                    sb[k] += vb;
                    sbb[k] += vb * vb;
                }
            }
        }
        if (0..3).any(|k| (sb[k] / n - mean[k]).abs() > 40.0) {
            return 0.0;
        }
        let var_b: f64 = (0..3).map(|k| sbb[k] - sb[k] * sb[k] / n).sum();
        let var_a: f64 = saa.iter().sum();
        if var_a <= 0.0 || var_b <= 0.0 {
            return 0.0;
        }
        sab.iter().sum::<f64>() / (var_a * var_b).sqrt()
    }
}

/// The score a match needs, given whether the picture had to be resized.
pub fn min_score(resized: bool) -> f64 {
    if resized {
        ALIKE_RESIZED
    } else {
        ALIKE
    }
}

/// Drops matches clearly worse than the best one. More than one left = ambiguous.
pub fn contenders<T>(mut found: Vec<(T, f64)>) -> Vec<T> {
    let best = found.iter().map(|f| f.1).fold(0.0, f64::max);
    found.retain(|f| f.1 >= best - CLEAR_LEAD);
    found.into_iter().map(|f| f.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAVY: [u8; 3] = [2, 18, 44];

    /// A scene with a soft gradient, so the background isn't perfectly even.
    fn scene(w: usize, h: usize) -> Picture {
        let rgb =
            (0..h).flat_map(|y| (0..w).flat_map(move |x| [200 + (x % 9) as u8, 205, 210 + (y % 7) as u8])).collect();
        Picture { width: w, height: h, rgb }
    }

    fn set(p: &mut Picture, x: usize, y: usize, c: [u8; 3]) {
        let i = (y * p.width + x) * 3;
        p.rgb[i..i + 3].copy_from_slice(&c);
    }

    /// 24 × 24 navy button with a white glyph: a square (stop) or a triangle (play).
    fn button(p: &mut Picture, left: usize, top: usize, stop: bool) {
        for y in 0..24usize {
            for x in 0..24 {
                let stop_glyph = (7..17).contains(&x) && (7..17).contains(&y);
                let play_glyph = (8..18).contains(&x) && y.abs_diff(12) * 2 < 18 - x;
                let on = if stop { stop_glyph } else { play_glyph };
                set(p, left + x, top + y, if on { [250, 250, 250] } else { NAVY });
            }
        }
    }

    fn wanted(stop: bool) -> Picture {
        let mut s = scene(40, 40);
        button(&mut s, 8, 8, stop);
        s.crop(8, 8, 24, 24)
    }

    #[test]
    fn finds_a_button_wherever_it_moved() {
        for (x, y) in [(0, 0), (133, 61), (276, 176)] {
            let mut s = scene(300, 200);
            button(&mut s, x, y, true);
            let m = wanted(true).find_in(&s, min_score(false));
            assert_eq!((m.len(), m[0].x, m[0].y), (1, x, y));
            assert!(m[0].score > 0.99);
        }
    }

    #[test]
    fn tells_stop_from_play_and_from_nothing() {
        let mut s = scene(300, 200);
        assert!(wanted(true).find_in(&s, min_score(false)).is_empty());
        button(&mut s, 50, 50, false);
        assert!(wanted(true).find_in(&s, min_score(false)).is_empty());
        assert!(wanted(true).find_in(&s, min_score(true)).is_empty());
        button(&mut s, 200, 90, true);
        let m = wanted(true).find_in(&s, min_score(false));
        assert_eq!((m.len(), m[0].x, m[0].y), (1, 200, 90));
    }

    #[test]
    fn small_differences_in_the_symbol_matter() {
        // A large button on which only the corners of a small symbol differ (stop, record).
        let big = |round: bool| {
            let mut p = Picture { width: 96, height: 54, rgb: NAVY.repeat(96 * 54) };
            for (x, y) in (40..56usize).flat_map(|x| (19..35usize).map(move |y| (x, y))) {
                let (dx, dy) = (x as f64 - 47.5, y as f64 - 26.5);
                if !round || dx * dx + dy * dy <= 64.0 {
                    set(&mut p, x, y, [255; 3]);
                }
            }
            p
        };
        let (square, round) = (big(false), big(true));
        assert_eq!(square.find_in(&square, min_score(false)).len(), 1);
        assert!(square.find_in(&round, min_score(false)).is_empty());
        assert!(round.find_in(&square, min_score(false)).is_empty());
        assert!(square.resized(1.5).find_in(&round.resized(1.5), min_score(true)).is_empty());
    }

    #[test]
    fn two_identical_buttons_are_ambiguous() {
        let mut s = scene(300, 200);
        button(&mut s, 20, 20, true);
        button(&mut s, 200, 90, true);
        let m = wanted(true).find_in(&s, min_score(false));
        assert_eq!(contenders(m.iter().map(|m| (*m, m.score)).collect()).len(), 2);
    }

    #[test]
    fn copes_with_another_display_scale() {
        let mut s = scene(300, 200);
        button(&mut s, 100, 60, true);
        let bigger = s.resized(1.5);
        let m = wanted(true).resized(1.5).find_in(&bigger, min_score(true));
        assert_eq!(m.len(), 1);
        assert!(m[0].x.abs_diff(150) <= 1 && m[0].y.abs_diff(90) <= 1, "{m:?}");
    }

    #[test]
    fn plain_and_damaged_pictures_are_refused() {
        let flat = Picture { width: 20, height: 20, rgb: vec![90; 1200] };
        assert!(flat.is_plain());
        assert!(flat.find_in(&Picture { width: 50, height: 50, rgb: vec![90; 7500] }, 0.5).is_empty());
        assert!(Picture::from_base64("not a picture").is_err());
        assert!(Picture::from_base64(&Picture { width: 3, height: 3, rgb: vec![0; 27] }.to_base64().unwrap()).is_err());
        let p = wanted(true);
        assert_eq!(Picture::from_base64(&p.to_base64().unwrap()).unwrap(), p);
    }
}
