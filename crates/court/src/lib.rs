//! Hình học sân cầu lông (chuẩn BWF) và homography ảnh → sân.
//!
//! Hệ toạ độ sân (đơn vị mét), nhìn từ trên xuống:
//! - gốc (0,0) = góc sân đôi gần camera bên trái,
//! - trục x theo chiều ngang sân: 0..=6.10,
//! - trục y theo chiều dọc sân: 0..=13.40, lưới ở y = 6.70.
//!
//! Camera đặt sau baseline nên nửa sân gần camera là y < 6.70.

use serde::{Deserialize, Serialize};

/// Kích thước sân theo luật BWF (mét).
pub mod dims {
    pub const LENGTH: f64 = 13.40;
    pub const DOUBLES_WIDTH: f64 = 6.10;
    pub const SINGLES_WIDTH: f64 = 5.18;
    pub const NET_Y: f64 = LENGTH / 2.0;
    /// Khoảng cách từ lưới tới vạch giao cầu ngắn.
    pub const SHORT_SERVICE_FROM_NET: f64 = 1.98;
    /// Khoảng cách từ baseline tới vạch giao cầu dài của đánh đôi.
    pub const DOUBLES_LONG_SERVICE_FROM_BASELINE: f64 = 0.76;
    /// Phần sân đôi nằm ngoài vạch biên sân đơn (mỗi bên).
    pub const SINGLES_INSET: f64 = (DOUBLES_WIDTH - SINGLES_WIDTH) / 2.0;
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
}

impl Point2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn dist(self, o: Point2) -> f64 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }
}

/// Bốn góc sân đôi trong hệ toạ độ sân, theo thứ tự người dùng bấm:
/// gần-trái, gần-phải, xa-phải, xa-trái.
pub const DOUBLES_CORNERS: [Point2; 4] = [
    Point2::new(0.0, 0.0),
    Point2::new(dims::DOUBLES_WIDTH, 0.0),
    Point2::new(dims::DOUBLES_WIDTH, dims::LENGTH),
    Point2::new(0.0, dims::LENGTH),
];

/// Tất cả các đoạn vạch kẻ trên sân (toạ độ sân), dùng để vẽ overlay và minimap.
pub fn court_lines() -> Vec<(Point2, Point2)> {
    use dims::*;
    let (w, l, n) = (DOUBLES_WIDTH, LENGTH, NET_Y);
    let p = Point2::new;
    let mut v = vec![
        // Biên sân đôi
        (p(0.0, 0.0), p(w, 0.0)),
        (p(w, 0.0), p(w, l)),
        (p(w, l), p(0.0, l)),
        (p(0.0, l), p(0.0, 0.0)),
        // Biên dọc sân đơn
        (p(SINGLES_INSET, 0.0), p(SINGLES_INSET, l)),
        (p(w - SINGLES_INSET, 0.0), p(w - SINGLES_INSET, l)),
        // Lưới
        (p(0.0, n), p(w, n)),
    ];
    for (base, dir) in [(0.0, 1.0), (l, -1.0)] {
        let short = n - dir * SHORT_SERVICE_FROM_NET;
        let long = base + dir * DOUBLES_LONG_SERVICE_FROM_BASELINE;
        v.push((p(0.0, short), p(w, short)));
        v.push((p(0.0, long), p(w, long)));
        v.push((p(w / 2.0, base), p(w / 2.0, short)));
    }
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// Nửa sân gần camera (y < lưới).
    Near,
    /// Nửa sân xa camera.
    Far,
}

pub fn side_of(p: Point2) -> Side {
    if p.y < dims::NET_Y { Side::Near } else { Side::Far }
}

/// Điểm có nằm trong sân đôi không, cho phép thêm `margin` mét bên ngoài
/// (người chơi thường đứng ngoài vạch khi đỡ cầu).
pub fn in_doubles_area(p: Point2, margin: f64) -> bool {
    p.x >= -margin
        && p.x <= dims::DOUBLES_WIDTH + margin
        && p.y >= -margin
        && p.y <= dims::LENGTH + margin
}

#[derive(Debug, Clone, PartialEq)]
pub enum CalibrationError {
    /// Ba trong bốn điểm gần thẳng hàng hoặc trùng nhau, không xác định được mặt phẳng.
    Degenerate,
    /// Bốn điểm không tạo thành tứ giác lồi theo đúng thứ tự góc.
    NotConvex,
    /// Bốn điểm đúng hình sân nhưng bấm lộn trái/phải hoặc gần/xa.
    WrongOrder,
}

impl std::fmt::Display for CalibrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Degenerate => write!(f, "các điểm hiệu chỉnh bị thẳng hàng hoặc trùng nhau"),
            Self::NotConvex => write!(
                f,
                "4 góc sân không tạo tứ giác lồi; hãy bấm theo thứ tự gần-trái, gần-phải, xa-phải, xa-trái"
            ),
            Self::WrongOrder => write!(
                f,
                "góc sân bấm lộn trái/phải hoặc gần/xa; hãy bấm theo thứ tự gần-trái, gần-phải, xa-phải, xa-trái"
            ),
        }
    }
}
impl std::error::Error for CalibrationError {}

/// Ma trận homography 3x3 (h[2][2] = 1) ánh xạ điểm ảnh (pixel) → điểm sân (mét).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Homography {
    pub m: [[f64; 3]; 3],
}

impl Homography {
    /// Tính homography từ đúng 4 cặp điểm `src[i] → dst[i]` (DLT, h33 = 1).
    pub fn from_4_points(src: [Point2; 4], dst: [Point2; 4]) -> Result<Self, CalibrationError> {
        check_quad(&src)?;
        check_quad(&dst)?;
        let mut a = [[0.0f64; 9]; 8];
        for i in 0..4 {
            let (u, v) = (src[i].x, src[i].y);
            let (x, y) = (dst[i].x, dst[i].y);
            a[2 * i] = [u, v, 1.0, 0.0, 0.0, 0.0, -u * x, -v * x, x];
            a[2 * i + 1] = [0.0, 0.0, 0.0, u, v, 1.0, -u * y, -v * y, y];
        }
        let h = solve8(a).ok_or(CalibrationError::Degenerate)?;
        let mut m = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], 1.0]];
        // H và -H là cùng một phép biến đổi. Chuẩn hoá dấu để w > 0 bên trong vùng hiệu chỉnh,
        // nhờ đó `apply` dùng được w ≤ 0 để nhận biết điểm phía sau đường chân trời.
        let (cx, cy) = (src.iter().map(|p| p.x).sum::<f64>() / 4.0, src.iter().map(|p| p.y).sum::<f64>() / 4.0);
        if m[2][0] * cx + m[2][1] * cy + m[2][2] < 0.0 {
            for row in m.iter_mut() {
                for v in row.iter_mut() {
                    *v = -*v;
                }
            }
        }
        Ok(Self { m })
    }

    /// Hiệu chỉnh từ 4 góc sân đôi bấm trên ảnh (thứ tự như [`DOUBLES_CORNERS`]).
    ///
    /// Bắt đầu nhầm góc vẫn ra một tứ giác lồi hợp lệ nhưng sân bị lật gương hoặc quay ngược,
    /// mọi số liệu trái/phải, gần/xa sai mà không ai biết. Máy quay đặt sau baseline nên phía gần
    /// phải nằm dưới, bên trái phải nằm bên trái.
    pub fn from_doubles_corners(image_corners: [Point2; 4]) -> Result<Self, CalibrationError> {
        check_quad(&image_corners)?;
        let [nl, nr, fr, fl] = image_corners;
        if nl.y + nr.y <= fl.y + fr.y || nl.x + fl.x >= nr.x + fr.x {
            return Err(CalibrationError::WrongOrder);
        }
        Self::from_4_points(image_corners, DOUBLES_CORNERS)
    }

    /// Áp dụng homography. Trả về `None` nếu điểm nằm trên "đường chân trời"
    /// (mẫu số ≈ 0 hoặc đổi dấu), tức không thể thuộc mặt sân.
    pub fn apply(&self, p: Point2) -> Option<Point2> {
        let m = &self.m;
        let w = m[2][0] * p.x + m[2][1] * p.y + m[2][2];
        if w.abs() < 1e-12 || w < 0.0 {
            return None;
        }
        Some(Point2::new(
            (m[0][0] * p.x + m[0][1] * p.y + m[0][2]) / w,
            (m[1][0] * p.x + m[1][1] * p.y + m[1][2]) / w,
        ))
    }

    /// Ma trận nghịch đảo (sân → ảnh), dùng để vẽ overlay.
    pub fn inverse(&self) -> Option<Self> {
        let m = &self.m;
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        if det.abs() < 1e-15 {
            return None;
        }
        let c = |r1: usize, c1: usize, r2: usize, c2: usize| m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
        let mut inv = [
            [c(1, 1, 2, 2), -c(0, 1, 2, 2), c(0, 1, 1, 2)],
            [-c(1, 0, 2, 2), c(0, 0, 2, 2), -c(0, 0, 1, 2)],
            [c(1, 0, 2, 1), -c(0, 0, 2, 1), c(0, 0, 1, 1)],
        ];
        let s = inv[2][2];
        if s.abs() < 1e-15 {
            return None;
        }
        for row in inv.iter_mut() {
            for v in row.iter_mut() {
                *v /= s;
            }
        }
        Some(Self { m: inv })
    }
}

/// Tứ giác phải lồi, các cạnh không suy biến, và các tích có hướng cùng dấu.
fn check_quad(p: &[Point2; 4]) -> Result<(), CalibrationError> {
    let mut sign = 0.0f64;
    let scale = p.iter().map(|a| a.x.abs().max(a.y.abs())).fold(1.0, f64::max);
    for i in 0..4 {
        let (a, b, c) = (p[i], p[(i + 1) % 4], p[(i + 2) % 4]);
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross.abs() < 1e-9 * scale * scale {
            return Err(CalibrationError::Degenerate);
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return Err(CalibrationError::NotConvex);
        }
    }
    Ok(())
}

/// Giải hệ 8x8 (ma trận mở rộng 8x9) bằng khử Gauss có chọn trụ.
fn solve8(mut a: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for col in 0..8 {
        let piv = (col..8).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, piv);
        for r in 0..8 {
            if r != col {
                let f = a[r][col] / a[col][col];
                if f != 0.0 {
                    for k in col..9 {
                        a[r][k] -= f * a[col][k];
                    }
                }
            }
        }
    }
    let mut x = [0.0; 8];
    for i in 0..8 {
        x[i] = a[i][8] / a[i][i];
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Góc sân như nhìn từ camera sau baseline: nửa gần to, nửa xa nhỏ (phối cảnh).
    fn perspective_corners() -> [Point2; 4] {
        [
            Point2::new(310.0, 980.0),
            Point2::new(1610.0, 980.0),
            Point2::new(1240.0, 300.0),
            Point2::new(680.0, 300.0),
        ]
    }

    #[test]
    fn corners_map_exactly() {
        let img = perspective_corners();
        let h = Homography::from_doubles_corners(img).unwrap();
        for (i, c) in img.iter().enumerate() {
            let p = h.apply(*c).unwrap();
            assert!(p.dist(DOUBLES_CORNERS[i]) < 1e-6, "corner {i}: {p:?}");
        }
    }

    /// Hồi quy: góc sân thật của video mẫu cho ra ma trận có w < 0 trước khi chuẩn hoá dấu,
    /// khiến mọi điểm bị loại. Điểm chân người chơi gần phải nằm trong nửa sân gần.
    #[test]
    fn real_corners_with_negative_scale() {
        let c = [
            Point2::new(48.0, 535.0),
            Point2::new(947.0, 535.0),
            Point2::new(619.0, 344.0),
            Point2::new(357.0, 344.0),
        ];
        let h = Homography::from_doubles_corners(c).unwrap();
        for (i, p) in c.iter().enumerate() {
            assert!(h.apply(*p).unwrap().dist(DOUBLES_CORNERS[i]) < 1e-6);
        }
        let foot = h.apply(Point2::new(377.0, 498.0)).unwrap();
        assert!(in_doubles_area(foot, 0.0) && side_of(foot) == Side::Near, "{foot:?}");
        let inv = h.inverse().unwrap();
        let back = h.apply(inv.apply(Point2::new(3.05, dims::NET_Y)).unwrap()).unwrap();
        assert!(back.dist(Point2::new(3.05, dims::NET_Y)) < 1e-6);
    }

    #[test]
    fn inverse_round_trip() {
        let h = Homography::from_doubles_corners(perspective_corners()).unwrap();
        let inv = h.inverse().unwrap();
        let court_pt = Point2::new(3.05, dims::NET_Y);
        let back = h.apply(inv.apply(court_pt).unwrap()).unwrap();
        assert!(back.dist(court_pt) < 1e-6);
    }

    #[test]
    fn net_center_is_between_and_perspective_shrinks_far_half() {
        let h = Homography::from_doubles_corners(perspective_corners()).unwrap();
        let inv = h.inverse().unwrap();
        let near = inv.apply(Point2::new(3.05, 0.0)).unwrap();
        let net = inv.apply(Point2::new(3.05, dims::NET_Y)).unwrap();
        let far = inv.apply(Point2::new(3.05, dims::LENGTH)).unwrap();
        // Phối cảnh: nửa sân xa chiếm ít pixel hơn nửa gần.
        assert!((near.y - net.y) > (net.y - far.y));
    }

    #[test]
    fn rejects_collinear_and_wrong_order() {
        let line = [
            Point2::new(0.0, 0.0),
            Point2::new(1.0, 1.0),
            Point2::new(2.0, 2.0),
            Point2::new(0.0, 5.0),
        ];
        assert_eq!(Homography::from_doubles_corners(line), Err(CalibrationError::Degenerate));
        let c = perspective_corners();
        let bow_tie = [c[0], c[2], c[1], c[3]];
        assert_eq!(Homography::from_doubles_corners(bow_tie), Err(CalibrationError::NotConvex));
    }

    /// Lỗi cũ: bấm bắt đầu từ góc phải (hoặc từ phía xa) vẫn được nhận, sân bị lật.
    #[test]
    fn rejects_mirrored_or_upside_down_corners() {
        let [nl, nr, fr, fl] = perspective_corners();
        for bad in [[nr, nl, fl, fr], [fr, fl, nl, nr], [fl, fr, nr, nl], [nr, fr, fl, nl]] {
            assert_eq!(Homography::from_doubles_corners(bad), Err(CalibrationError::WrongOrder));
        }
    }

    #[test]
    fn side_and_area() {
        assert_eq!(side_of(Point2::new(1.0, 2.0)), Side::Near);
        assert_eq!(side_of(Point2::new(1.0, 10.0)), Side::Far);
        assert!(in_doubles_area(Point2::new(-0.3, 5.0), 0.5));
        assert!(!in_doubles_area(Point2::new(-0.8, 5.0), 0.5));
    }
}
