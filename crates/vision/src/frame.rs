//! Ảnh BGR 8-bit trong bộ nhớ + các phép biến đổi và vẽ tối thiểu (không cần OpenCV).

#[derive(Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// BGR liền nhau, hàng nối tiếp hàng.
    pub data: Vec<u8>,
}

pub type Bgr = [u8; 3];

impl Frame {
    pub fn new(width: usize, height: usize, fill: Bgr) -> Self {
        let mut data = vec![0u8; width * height * 3];
        for px in data.chunks_exact_mut(3) {
            px.copy_from_slice(&fill);
        }
        Self { width, height, data }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Bgr {
        let i = (y * self.width + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }

    #[inline]
    pub fn put(&mut self, x: i64, y: i64, c: Bgr) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let i = (y as usize * self.width + x as usize) * 3;
            self.data[i..i + 3].copy_from_slice(&c);
        }
    }

    /// Lấy mẫu song tuyến tại toạ độ thực; ngoài ảnh trả về `fill`.
    #[inline]
    pub fn sample(&self, x: f32, y: f32, fill: Bgr) -> [f32; 3] {
        if x < 0.0 || y < 0.0 || x > (self.width - 1) as f32 || y > (self.height - 1) as f32 {
            return [fill[0] as f32, fill[1] as f32, fill[2] as f32];
        }
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b, c, d) = (self.get(x0, y0), self.get(x1, y0), self.get(x0, y1), self.get(x1, y1));
        let mut out = [0f32; 3];
        for k in 0..3 {
            let top = a[k] as f32 * (1.0 - fx) + b[k] as f32 * fx;
            let bot = c[k] as f32 * (1.0 - fx) + d[k] as f32 * fx;
            out[k] = top * (1.0 - fy) + bot * fy;
        }
        out
    }

    /// Lấy mẫu song tuyến trên lưới toạ độ `xs` × `ys`, gọi `put(hàng, cột, bgr)` cho điểm nằm
    /// trong ảnh (điểm ngoài ảnh bị bỏ qua). Cùng công thức với [`Frame::sample`] nhưng tính sẵn
    /// chỉ số cột nên nhanh hơn nhiều.
    #[inline]
    pub fn sample_grid(&self, xs: &[f32], ys: &[f32], mut put: impl FnMut(usize, usize, [f32; 3])) {
        let axis = |v: f32, n: usize| {
            (v >= 0.0 && v <= (n - 1) as f32).then(|| {
                let a = v.floor() as usize;
                (a, (a + 1).min(n - 1), v - a as f32)
            })
        };
        let cols: Vec<(usize, usize, usize, f32)> = xs
            .iter()
            .enumerate()
            .filter_map(|(i, &x)| axis(x, self.width).map(|(a, b, f)| (i, a * 3, b * 3, f)))
            .collect();
        let stride = self.width * 3;
        for (row, &y) in ys.iter().enumerate() {
            let Some((y0, y1, fy)) = axis(y, self.height) else { continue };
            let (top, bot) = (&self.data[y0 * stride..][..stride], &self.data[y1 * stride..][..stride]);
            for &(col, x0, x1, fx) in &cols {
                let (a, b): (&[u8], &[u8]) = (&top[x0..x0 + 3], &top[x1..x1 + 3]);
                let (c, d): (&[u8], &[u8]) = (&bot[x0..x0 + 3], &bot[x1..x1 + 3]);
                put(row, col, std::array::from_fn(|k| {
                    let t = a[k] as f32 * (1.0 - fx) + b[k] as f32 * fx;
                    let b = c[k] as f32 * (1.0 - fx) + d[k] as f32 * fx;
                    t * (1.0 - fy) + b * fy
                }));
            }
        }
    }

    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Bgr, thick: i64) {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as usize).max(1);
        let r = thick / 2;
        for s in 0..=steps {
            let t = s as f64 / steps as f64;
            let (x, y) = ((x0 + (x1 - x0) * t).round() as i64, (y0 + (y1 - y0) * t).round() as i64);
            for dy in -r..=r {
                for dx in -r..=r {
                    self.put(x + dx, y + dy, c);
                }
            }
        }
    }

    pub fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Bgr, thick: i64) {
        self.line(x0, y0, x1, y0, c, thick);
        self.line(x1, y0, x1, y1, c, thick);
        self.line(x1, y1, x0, y1, c, thick);
        self.line(x0, y1, x0, y0, c, thick);
    }

    pub fn disc(&mut self, cx: f64, cy: f64, r: f64, c: Bgr) {
        let ri = r.ceil() as i64;
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                if (dx * dx + dy * dy) as f64 <= r * r {
                    self.put(cx.round() as i64 + dx, cy.round() as i64 + dy, c);
                }
            }
        }
    }

    /// Làm tối một vùng chữ nhật (nền cho minimap).
    pub fn darken(&mut self, x0: usize, y0: usize, w: usize, h: usize, keep: f32) {
        for y in y0..(y0 + h).min(self.height) {
            for x in x0..(x0 + w).min(self.width) {
                let i = (y * self.width + x) * 3;
                for k in 0..3 {
                    self.data[i + k] = (self.data[i + k] as f32 * keep) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_matches_single_sample() {
        let mut f = Frame::new(7, 5, [0, 0, 0]);
        for (i, v) in f.data.iter_mut().enumerate() {
            *v = (i * 37 % 251) as u8;
        }
        let xs = [-0.5, 0.0, 0.4, 3.3, 6.0, 6.01];
        let ys = [-1.0, 0.7, 2.0, 4.0, 4.5];
        let mut n = 0;
        f.sample_grid(&xs, &ys, |r, c, px| {
            assert_eq!(px, f.sample(xs[c], ys[r], [9; 3]));
            n += 1;
        });
        assert_eq!(n, 4 * 3, "điểm ngoài ảnh phải bị bỏ");
    }

    #[test]
    fn bilinear_midpoint() {
        let mut f = Frame::new(2, 1, [0, 0, 0]);
        f.put(1, 0, [100, 200, 50]);
        let s = f.sample(0.5, 0.0, [0, 0, 0]);
        assert_eq!(s, [50.0, 100.0, 25.0]);
        assert_eq!(f.sample(-1.0, 0.0, [114, 114, 114]), [114.0; 3]);
    }
}
