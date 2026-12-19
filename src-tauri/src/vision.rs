//! Local observations never need an API call.
use crate::provider::Action;

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Region {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Frame {
    fn pixel(&self, x: usize, y: usize) -> &[u8] {
        let i = (y * self.width + x) * 4;
        &self.rgba[i..i + 3]
    }

    // Both observation paths sample the same grid. A blinking caret or
    // small colour fluctuations shouldn't wake the model or cause a crop.
    fn changes<'a>(&'a self, old: &'a Self) -> impl Iterator<Item = (usize, usize)> + 'a {
        (0..self.height).step_by(4).flat_map(move |y| {
            (0..self.width).step_by(4).filter_map(move |x| {
                self.pixel(x, y)
                    .iter()
                    .zip(old.pixel(x, y))
                    .any(|(a, b)| a.abs_diff(*b) > 28)
                    .then_some((x, y))
            })
        })
    }
    pub fn changed(&self, old: &Self) -> bool {
        (self.width, self.height) != (old.width, old.height) || self.changes(old).nth(31).is_some()
    }
    pub fn change(&self, old: &Self) -> Option<Region> {
        if (self.width, self.height) != (old.width, old.height) {
            return None;
        }
        let (mut left, mut top, mut right, mut bottom) = (self.width, self.height, 0, 0);
        let mut count = 0;
        for (x, y) in self.changes(old) {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
            count += 1;
        }
        if count < 32 {
            return None;
        }
        let x = left.saturating_sub(220);
        let y = top.saturating_sub(160);
        let w = (right + 224).min(self.width) - x;
        let h = (bottom + 164).min(self.height) - y;
        (w * h * 2 < self.width * self.height).then_some(Region { x, y, w, h })
    }

    #[cfg(target_os = "macos")]
    pub fn jpeg(&self, crop: Option<Region>) -> Result<Vec<u8>, String> {
        use jpeg_encoder::{ColorType, Encoder};
        let r = crop.unwrap_or(Region {
            x: 0,
            y: 0,
            w: self.width,
            h: self.height,
        });
        let mut pixels = Vec::new();
        let data = if crop.is_some() {
            pixels.reserve(r.w * r.h * 4);
            for y in r.y..r.y + r.h {
                let start = (y * self.width + r.x) * 4;
                pixels.extend_from_slice(&self.rgba[start..start + r.w * 4]);
            }
            &pixels
        } else {
            &self.rgba
        };
        let mut jpeg = Vec::new();
        Encoder::new(&mut jpeg, 82)
            .encode(data, r.w as u16, r.h as u16, ColorType::Rgba)
            .map_err(|_| "Falha ao comprimir a imagem.")?;
        Ok(jpeg)
    }
    #[cfg(not(target_os = "macos"))]
    pub fn jpeg(&self, _: Option<Region>) -> Result<Vec<u8>, String> {
        Err("Requer macOS.".into())
    }

    pub fn restore(&self, r: Region, action: &mut Action) {
        let point = |x: &mut f64, y: &mut f64| {
            *x = (r.x as f64 + *x * r.w as f64) / self.width as f64;
            *y = (r.y as f64 + *y * r.h as f64) / self.height as f64;
        };
        match action {
            Action::Mark { x, y, .. }
            | Action::Click { x, y }
            | Action::MultiClick { x, y, .. } => point(x, y),
            Action::Drag { x, y, to_x, to_y } => {
                point(x, y);
                point(to_x, to_y);
            }
            Action::Draw { x, y, w, h, .. } => {
                point(x, y);
                *w *= r.w as f64 / self.width as f64;
                *h *= r.h as f64 / self.height as f64;
            }
            _ => {}
        }
    }
}

// A sparse template of high-contrast edges. Compare against the original
// template on every observation so small errors never accumulate.
pub struct Anchor {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    size: (usize, usize),
    samples: Vec<(usize, usize, [u8; 3], [u8; 3])>,
}
impl Anchor {
    pub fn new(f: &Frame, x: f64, y: f64, w: f64, h: f64) -> Option<Self> {
        let x = (x * f.width as f64) as usize;
        let y = (y * f.height as f64) as usize;
        let w = ((w * f.width as f64) as usize).min(f.width - x);
        let h = ((h * f.height as f64) as usize).min(f.height - y);
        let mut samples = Vec::new();
        for j in (0..h).step_by((h / 20).max(1)) {
            for i in (1..w).step_by((w / 64).max(1)) {
                let p = f.pixel(x + i, y + j);
                if p.iter()
                    .zip(f.pixel(x + i - 1, y + j))
                    .any(|(a, b)| a.abs_diff(*b) > 36)
                {
                    let q = f.pixel(x + i - 1, y + j);
                    samples.push((i, j, [p[0], p[1], p[2]], [q[0], q[1], q[2]]));
                }
            }
        }
        if samples.len() < 12 {
            return None;
        }
        let stride = samples.len().div_ceil(64);
        Some(Self {
            x,
            y,
            w,
            h,
            size: (f.width, f.height),
            samples: samples.into_iter().step_by(stride).collect(),
        })
    }

    pub fn locate(&self, f: &Frame) -> Option<(f64, f64)> {
        if self.size != (f.width, f.height) {
            return None;
        }
        let score = |x, y| {
            self.samples
                .iter()
                .filter(|(i, j, c, d)| {
                    d.iter()
                        .zip(f.pixel(x + i - 1, y + j))
                        .all(|(a, b)| a.abs_diff(*b) < 32)
                        && c.iter()
                            .zip(f.pixel(x + i, y + j))
                            .all(|(a, b)| a.abs_diff(*b) < 32)
                })
                .count()
        };
        let threshold = self.samples.len() * 4 / 5;
        let mut best = (score(self.x, self.y), self.x, self.y);
        if best.0 < threshold {
            for y in 0..=f.height - self.h {
                best = best.max((score(self.x, y), self.x, y));
            }
            for x in 0..=f.width - self.w {
                best = best.max((score(x, self.y), x, self.y));
            }
        }
        (best.0 >= threshold).then_some((
            best.1 as f64 / f.width as f64,
            best.2 as f64 / f.height as f64,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(width: usize, height: usize) -> Frame {
        Frame {
            width,
            height,
            rgba: vec![0; width * height * 4],
        }
    }
    fn paint(f: &mut Frame, x: usize, y: usize) {
        for j in 0..40 {
            for i in 0..80 {
                let at = ((y + j) * f.width + x + i) * 4;
                f.rgba[at..at + 3].copy_from_slice(&[
                    (i * 47 + j * 71) as u8,
                    (i * 67 + j * 3) as u8,
                    (j * 17) as u8,
                ]);
            }
        }
    }
    #[test]
    fn tracks_scroll_and_hides_missing_targets() {
        let mut frame = blank(400, 400);
        assert!(Anchor::new(&frame, 0.25, 0.25, 0.2, 0.1).is_none());
        paint(&mut frame, 100, 100);
        let anchor = Anchor::new(&frame, 0.25, 0.25, 0.2, 0.1).unwrap();
        let mut scrolled = blank(400, 400);
        assert_eq!(anchor.locate(&scrolled), None);
        paint(&mut scrolled, 100, 243);
        assert_eq!(anchor.locate(&scrolled), Some((0.25, 243. / 400.)));
        assert_eq!(anchor.locate(&blank(40, 40)), None);
        let mut moved = blank(400, 400);
        paint(&mut moved, 7, 100);
        assert_eq!(anchor.locate(&moved), Some((7. / 400., 0.25)));
    }
    #[test]
    fn localized_change_crops_but_navigation_keeps_full_frame() {
        let base = blank(1200, 800);
        let mut next = blank(1200, 800);
        next.rgba[0] = 255;
        assert!(!next.changed(&base));
        assert!(next.change(&base).is_none());
        next.rgba[0] = 0;
        paint(&mut next, 820, 430);
        assert!(next.changed(&base));
        let r = next.change(&base).unwrap();
        assert!(r.x <= 820 && r.x + r.w >= 900 && r.y <= 430 && r.y + r.h >= 470);
        assert!(r.w * r.h < 1200 * 800 / 2);
        #[cfg(target_os = "macos")]
        assert!(next.jpeg(Some(r)).unwrap().len() < next.jpeg(None).unwrap().len());
        paint(&mut next, 0, 0);
        assert!(next.change(&base).is_none());
    }
    #[test]
    fn crop_maps_both_drag_endpoints_and_highlight_size() {
        let f = blank(1000, 800);
        let r = Region {
            x: 250,
            y: 200,
            w: 500,
            h: 400,
        };
        let mut drag = Action::Drag {
            x: 0.,
            y: 0.,
            to_x: 1.,
            to_y: 1.,
        };
        f.restore(r, &mut drag);
        assert!(
            drag == Action::Drag {
                x: 0.25,
                y: 0.25,
                to_x: 0.75,
                to_y: 0.75
            }
        );
        let mut highlight = Action::Draw {
            id: "a".into(),
            style: "highlight".into(),
            x: 0.5,
            y: 0.5,
            w: 0.5,
            h: 0.25,
            text: "target".into(),
            live: String::new(),
            follow: String::new(),
        };
        f.restore(r, &mut highlight);
        let Action::Draw { x, y, w, h, .. } = highlight else {
            panic!()
        };
        assert_eq!((x, y, w, h), (0.5, 0.5, 0.25, 0.125));
    }
}
