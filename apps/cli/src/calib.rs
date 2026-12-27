//! Logic chọn 4 góc sân (không phụ thuộc cửa sổ, để test được).

use court::{CalibrationError, Homography, Point2};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const CORNER_NAMES: [&str; 4] = ["gần-trái", "gần-phải", "xa-phải", "xa-trái"];

/// File hiệu chỉnh lưu theo từng vị trí đặt máy (một video quay tripod dùng chung cả trận).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourtFile {
    pub version: u32,
    pub video: String,
    pub at_s: f64,
    /// Nhận dạng nội dung video đã bấm góc (file cũ không có).
    #[serde(default)]
    pub video_hash: Option<String>,
    pub image_width: usize,
    pub image_height: usize,
    /// Thứ tự: gần-trái, gần-phải, xa-phải, xa-trái (4 góc sân ĐÔI).
    pub corners_px: [Point2; 4],
    pub homography: Homography,
}

impl CourtFile {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let f: CourtFile = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        // Tính lại từ góc, không tin ma trận lưu trong file (có thể bị sửa tay).
        let h = Homography::from_doubles_corners(f.corners_px)?;
        Ok(Self { homography: h, ..f })
    }
}

#[derive(Debug, Default)]
pub struct Picker {
    pub points: Vec<Point2>,
    dragging: Option<usize>,
}

/// Bán kính (pixel ảnh gốc) để "bắt" một góc khi bấm lại gần nó.
pub const GRAB_RADIUS: f64 = 14.0;

impl Picker {
    pub fn complete(&self) -> bool {
        self.points.len() == 4
    }

    /// Tên góc cần bấm tiếp theo, hoặc None nếu đã đủ.
    pub fn next_name(&self) -> Option<&'static str> {
        CORNER_NAMES.get(self.points.len()).copied()
    }

    pub fn nearest(&self, p: Point2, radius: f64) -> Option<usize> {
        self.points
            .iter()
            .enumerate()
            .map(|(i, q)| (i, q.dist(p)))
            .filter(|&(_, d)| d <= radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Nhấn chuột: bắt góc có sẵn để kéo, hoặc thêm góc mới nếu chưa đủ 4.
    pub fn press(&mut self, p: Point2, grab_radius: f64) {
        if let Some(i) = self.nearest(p, grab_radius) {
            self.dragging = Some(i);
        } else if !self.complete() {
            self.points.push(p);
            self.dragging = Some(self.points.len() - 1);
        }
    }

    pub fn drag(&mut self, p: Point2) {
        if let Some(i) = self.dragging {
            self.points[i] = p;
        }
    }

    pub fn release(&mut self) {
        self.dragging = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }

    pub fn undo(&mut self) {
        self.dragging = None;
        self.points.pop();
    }

    /// Dịch góc đang chọn (góc vừa kéo, hoặc góc cuối) 1 pixel bằng phím mũi tên.
    pub fn nudge(&mut self, idx: usize, dx: f64, dy: f64) {
        if let Some(p) = self.points.get_mut(idx) {
            p.x += dx;
            p.y += dy;
        }
    }

    pub fn homography(&self) -> Option<Result<Homography, CalibrationError>> {
        let c: [Point2; 4] = self.points.clone().try_into().ok()?;
        Some(Homography::from_doubles_corners(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2 {
        Point2::new(x, y)
    }

    #[test]
    fn click_four_then_homography() {
        let mut k = Picker::default();
        for q in [p(48.0, 535.0), p(947.0, 535.0), p(619.0, 344.0), p(357.0, 344.0)] {
            assert!(k.next_name().is_some());
            k.press(q, GRAB_RADIUS);
            k.release();
        }
        assert!(k.complete());
        assert_eq!(k.next_name(), None);
        assert!(k.homography().unwrap().is_ok());
        // Bấm thêm ở chỗ trống khi đã đủ 4 góc: không thêm góc thứ 5.
        k.press(p(500.0, 100.0), GRAB_RADIUS);
        assert_eq!(k.points.len(), 4);
    }

    #[test]
    fn drag_existing_corner() {
        let mut k = Picker::default();
        k.press(p(100.0, 100.0), GRAB_RADIUS);
        k.release();
        k.press(p(105.0, 103.0), GRAB_RADIUS); // gần góc 0 → kéo, không thêm
        k.drag(p(120.0, 130.0));
        k.release();
        assert_eq!(k.points, vec![p(120.0, 130.0)]);
        k.drag(p(0.0, 0.0)); // đã thả chuột: không di chuyển nữa
        assert_eq!(k.points[0], p(120.0, 130.0));
    }

    #[test]
    fn wrong_order_reports_error() {
        let mut k = Picker::default();
        // Bấm nhầm thứ tự: gần-trái, xa-phải, gần-phải, xa-trái → hình nơ.
        for q in [p(48.0, 535.0), p(619.0, 344.0), p(947.0, 535.0), p(357.0, 344.0)] {
            k.press(q, GRAB_RADIUS);
            k.release();
        }
        assert_eq!(k.homography().unwrap(), Err(CalibrationError::NotConvex));
        k.undo();
        assert_eq!(k.points.len(), 3);
        assert!(k.homography().is_none());
    }
}
