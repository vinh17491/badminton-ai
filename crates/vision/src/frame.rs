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
    fn bilinear_midpoint() {
        let mut f = Frame::new(2, 1, [0, 0, 0]);
        f.put(1, 0, [100, 200, 50]);
        let s = f.sample(0.5, 0.0, [0, 0, 0]);
        assert_eq!(s, [50.0, 100.0, 25.0]);
        assert_eq!(f.sample(-1.0, 0.0, [114, 114, 114]), [114.0; 3]);
    }
}
