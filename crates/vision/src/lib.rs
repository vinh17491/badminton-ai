//! Lõi thị giác máy tính: đọc video, phát hiện người (YOLOX), ước lượng tư thế (RTMPose).
//!
//! Chỉ dùng trong chế độ PHÂN TÍCH SAU TRẬN. Crate ứng dụng quay video tuyệt đối
//! không được phụ thuộc vào crate này.

pub mod frame;
pub mod video;

use anyhow::{Context, Result, bail};
use frame::Frame;
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::Tensor;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Bộ đếm số lần chạy model — dùng cho kiểm thử "chế độ quay không chạy AI".
pub static INFERENCE_COUNT: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Cpu,
    /// GPU qua DirectML (cần build với feature `directml`).
    DirectMl,
}

fn environment() -> Result<&'static ort::environment::Environment> {
    static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
    if let Some(e) = ENV.get() {
        return Ok(e);
    }
    let e = ort::init().with_name("badminton").build().map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(ENV.get_or_init(|| e))
}

/// `batch`: cố định chiều "batch" của model (None = giữ nguyên như trong file).
fn session(path: &Path, device: Device, batch: Option<usize>) -> Result<Session> {
    #[cfg(feature = "directml")]
    if device == Device::DirectMl && std::env::var("BADMINTON_GPU_ID").is_err() {
        // Laptop thường có GPU tích hợp ở id 0 và card rời ở id 1. Ưu tiên card rời,
        // máy chỉ có một GPU thì id 1 lỗi và quay về id 0.
        return session_inner(path, device, 1, batch).or_else(|_| session_inner(path, device, 0, batch));
    }
    let id = std::env::var("BADMINTON_GPU_ID").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    session_inner(path, device, id, batch)
}

#[allow(unused_variables)]
fn session_inner(path: &Path, device: Device, gpu_id: i32, batch: Option<usize>) -> Result<Session> {
    // Lỗi của SessionBuilder không Send/Sync nên đổi sang chuỗi.
    let err = |e: ort::Error<ort::session::builder::SessionBuilder>| anyhow::anyhow!("{e}");
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    // Chạy GPU thì CPU chỉ còn vài phép lặt vặt: không chiếm hết luồng của máy.
    let threads = if device == Device::Cpu { cores } else { cores.min(4) };
    #[allow(unused_mut)]
    let mut b = Session::builder(environment()?)?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(err)?
        .with_intra_threads(threads)
        .map_err(err)?;
    if let Some(n) = batch {
        b = b.with_dimension_override("batch", n as i64).map_err(err)?;
    }
    match device {
        Device::Cpu => {}
        Device::DirectMl => {
            #[cfg(feature = "directml")]
            {
                let id = gpu_id;
                b = b
                    .with_memory_pattern(false)
                    .map_err(err)?
                    .with_parallel_execution(false)
                    .map_err(err)?
                    .with_execution_providers([ort::ep::DirectML::default().with_device_id(id).build().error_on_failure()])
                    .map_err(err)?;
            }
            #[cfg(not(feature = "directml"))]
            bail!("bản build này không có GPU; build lại với --features directml");
        }
    }
    b.commit_from_file(path).with_context(|| format!("không nạp được model {}", path.display()))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub score: f32,
}

impl BBox {
    pub fn bottom_center(&self) -> (f32, f32) {
        ((self.x1 + self.x2) / 2.0, self.y2)
    }
}

/// Ảnh đã thu nhỏ giữ tỉ lệ + đệm viền, sẵn sàng đưa vào YOLOX. Tách khỏi `run` để chuẩn bị
/// trên luồng CPU khác trong lúc GPU bận.
pub struct Letterbox {
    data: Vec<f32>,
    ratio: f32,
}

/// Cạnh ảnh vào của YOLOX.
pub const DET_INPUT: usize = 640;

impl Letterbox {
    /// Giữ BGR, không chuẩn hoá, đệm màu 114 (theo pipeline.json: to_rgb=false, mean=0, std=1).
    pub fn new(img: &Frame) -> Self {
        let s = DET_INPUT;
        let ratio = (s as f32 / img.height as f32).min(s as f32 / img.width as f32);
        let (nw, nh) = ((img.width as f32 * ratio) as usize, (img.height as f32 * ratio) as usize);
        let at = |n: usize, max: usize| -> Vec<f32> {
            (0..n).map(|i| ((i as f32 + 0.5) / ratio - 0.5).clamp(0.0, (max - 1) as f32)).collect()
        };
        let mut data = vec![114f32; 3 * s * s];
        let (b, rest) = data.split_at_mut(s * s);
        let (g, r) = rest.split_at_mut(s * s);
        img.sample_grid(&at(nw, img.width), &at(nh, img.height), |y, x, px| {
            let i = y * s + x;
            (b[i], g[i], r[i]) = (px[0], px[1], px[2]);
        });
        Self { data, ratio }
    }
}

/// Phát hiện người bằng YOLOX (ONNX end2end của OpenMMLab, đã gồm NMS).
pub struct PersonDetector {
    session: Session,
    pub score_thr: f32,
    pub debug: bool,
}

impl PersonDetector {
    pub fn load(path: &Path, device: Device) -> Result<Self> {
        Ok(Self { session: session(path, device, None)?, score_thr: 0.35, debug: false })
    }

    pub fn detect(&mut self, img: &Frame) -> Result<Vec<BBox>> {
        self.run(Letterbox::new(img))
    }

    pub fn run(&mut self, lb: Letterbox) -> Result<Vec<BBox>> {
        let (s, ratio) = (DET_INPUT, lb.ratio);
        let input = Tensor::from_array(([1usize, 3, s, s], lb.data.into_boxed_slice()))?;
        let out = self.session.run(ort::inputs![input])?;
        INFERENCE_COUNT.fetch_add(1, Ordering::Relaxed);
        if self.debug {
            for (name, v) in out.iter() {
                eprintln!("output {name}: {:?}", v.dtype());
            }
        }
        let (shape, dets) = out["dets"].try_extract_tensor::<f32>()?;
        if self.debug {
            eprintln!("dets shape {shape:?}, first {:?}", &dets[..dets.len().min(15)]);
        }
        let labels: Vec<i64> = match out["labels"].try_extract_tensor::<i64>() {
            Ok((_, l)) => l.to_vec(),
            Err(_) => out["labels"].try_extract_tensor::<i32>()?.1.iter().map(|&v| v as i64).collect(),
        };
        if shape.len() != 3 || shape[2] != 5 {
            bail!("output dets có shape lạ: {shape:?}");
        }
        let mut res = Vec::new();
        for (i, d) in dets.chunks_exact(5).enumerate() {
            if labels.get(i).copied().unwrap_or(0) != 0 || d[4] < self.score_thr {
                continue;
            }
            res.push(BBox { x1: d[0] / ratio, y1: d[1] / ratio, x2: d[2] / ratio, y2: d[3] / ratio, score: d[4] });
        }
        Ok(res)
    }
}

/// 17 khớp theo chuẩn COCO.
pub const KP_NAMES: [&str; 17] = [
    "nose", "left_eye", "right_eye", "left_ear", "right_ear", "left_shoulder", "right_shoulder",
    "left_elbow", "right_elbow", "left_wrist", "right_wrist", "left_hip", "right_hip",
    "left_knee", "right_knee", "left_ankle", "right_ankle",
];
pub const L_ANKLE: usize = 15;
pub const R_ANKLE: usize = 16;

/// Các cặp khớp để vẽ khung xương.
pub const SKELETON: [(usize, usize); 16] = [
    (5, 6), (5, 7), (7, 9), (6, 8), (8, 10), (5, 11), (6, 12), (11, 12),
    (11, 13), (13, 15), (12, 14), (14, 16), (0, 1), (0, 2), (1, 3), (2, 4),
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Keypoint {
    pub x: f32,
    pub y: f32,
    pub score: f32,
}

/// RTMPose (SimCC) top-down: cắt vùng quanh người → 17 khớp.
pub struct PoseEstimator {
    session: Session,
    w: usize,
    h: usize,
    /// Số người mỗi lượt chạy. Cố định để DirectML biên dịch trọn mô hình (nhanh hơn nhiều so
    /// với kích thước lô thả nổi); thiếu người thì đệm ảnh trống.
    batch: usize,
}

/// Vùng cắt quanh người: tâm + kích thước, đúng tỉ lệ ảnh vào của model.
struct Crop {
    cx: f32,
    cy: f32,
    sw: f32,
    sh: f32,
}

impl PoseEstimator {
    pub fn load(path: &Path, device: Device, batch: usize) -> Result<Self> {
        Ok(Self { session: session(path, device, Some(batch))?, w: 192, h: 256, batch })
    }

    /// Mỗi phần tử là một người kèm khung hình chứa người đó: người ở nhiều khung chạy chung lô.
    pub fn estimate(&mut self, people: &[(&Frame, BBox)]) -> Result<Vec<[Keypoint; 17]>> {
        let mut res = Vec::with_capacity(people.len());
        for part in people.chunks(self.batch) {
            self.run(part, &mut res)?;
        }
        Ok(res)
    }

    fn run(&mut self, people: &[(&Frame, BBox)], res: &mut Vec<[Keypoint; 17]>) -> Result<()> {
        let (w, h) = (self.w, self.h);
        // Chuẩn hoá theo pipeline.json: to_rgb=true, mean/std của ImageNet theo thứ tự RGB.
        const MEAN: [f32; 3] = [123.675, 116.28, 103.53];
        const STD: [f32; 3] = [58.395, 57.12, 57.375];
        let plane = w * h;
        let mut data = vec![0f32; self.batch * 3 * plane];
        let mut crops = Vec::with_capacity(people.len());
        for ((img, b), data) in people.iter().zip(data.chunks_exact_mut(3 * plane)) {
            let (cx, cy) = ((b.x1 + b.x2) / 2.0, (b.y1 + b.y2) / 2.0);
            let (mut sw, mut sh) = ((b.x2 - b.x1) * 1.25, (b.y2 - b.y1) * 1.25);
            let aspect = w as f32 / h as f32;
            if sw > sh * aspect {
                sh = sw / aspect;
            } else {
                sw = sh * aspect;
            }
            for c in 0..3 {
                data[c * plane..(c + 1) * plane].fill(-MEAN[c] / STD[c]); // ngoài ảnh = đen
            }
            let xs: Vec<f32> = (0..w).map(|u| cx + (u as f32 - w as f32 / 2.0) * sw / w as f32).collect();
            let ys: Vec<f32> = (0..h).map(|v| cy + (v as f32 - h as f32 / 2.0) * sh / h as f32).collect();
            img.sample_grid(&xs, &ys, |v, u, bgr| {
                for c in 0..3 {
                    data[c * plane + v * w + u] = (bgr[2 - c] - MEAN[c]) / STD[c];
                }
            });
            crops.push(Crop { cx, cy, sw, sh });
        }
        let input = Tensor::from_array(([self.batch, 3, h, w], data.into_boxed_slice()))?;
        let out = self.session.run(ort::inputs![input])?;
        INFERENCE_COUNT.fetch_add(1, Ordering::Relaxed);
        let (sx_shape, sx) = out["simcc_x"].try_extract_tensor::<f32>()?;
        let (sy_shape, sy) = out["simcc_y"].try_extract_tensor::<f32>()?;
        let (lx, ly) = (sx_shape[2] as usize, sy_shape[2] as usize);
        let split = lx as f32 / w as f32; // = 2.0
        for (n, Crop { cx, cy, sw, sh }) in crops.into_iter().enumerate() {
            res.push(std::array::from_fn(|k| {
                let k = n * 17 + k;
                let (ix, vx) = argmax(&sx[k * lx..(k + 1) * lx]);
                let (iy, vy) = argmax(&sy[k * ly..(k + 1) * ly]);
                let (px, py) = (ix as f32 / split, iy as f32 / split);
                Keypoint {
                    x: cx + (px - w as f32 / 2.0) * sw / w as f32,
                    y: cy + (py - h as f32 / 2.0) * sh / h as f32,
                    score: (vx + vy) / 2.0,
                }
            }));
        }
        Ok(())
    }
}

fn argmax(v: &[f32]) -> (usize, f32) {
    v.iter().enumerate().fold((0, f32::MIN), |a, (i, &x)| if x > a.1 { (i, x) } else { a })
}
