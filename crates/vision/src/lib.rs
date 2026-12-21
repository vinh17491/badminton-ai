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

fn session(path: &Path, device: Device) -> Result<Session> {
    #[cfg(feature = "directml")]
    if device == Device::DirectMl && std::env::var("BADMINTON_GPU_ID").is_err() {
        // Laptop thường có GPU tích hợp ở id 0 và card rời ở id 1. Ưu tiên card rời,
        // máy chỉ có một GPU thì id 1 lỗi và quay về id 0.
        return session_with_gpu(path, 1).or_else(|_| session_with_gpu(path, 0));
    }
    let id = std::env::var("BADMINTON_GPU_ID").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    session_inner(path, device, id)
}

#[cfg(feature = "directml")]
fn session_with_gpu(path: &Path, id: i32) -> Result<Session> {
    session_inner(path, Device::DirectMl, id)
}

#[allow(unused_variables)]
fn session_inner(path: &Path, device: Device, gpu_id: i32) -> Result<Session> {
    // Lỗi của SessionBuilder không Send/Sync nên đổi sang chuỗi.
    let err = |e: ort::Error<ort::session::builder::SessionBuilder>| anyhow::anyhow!("{e}");
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    #[allow(unused_mut)]
    let mut b = Session::builder(environment()?)?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(err)?
        .with_intra_threads(threads)
        .map_err(err)?;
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

#[derive(Debug, Clone, Copy, Serialize)]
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

/// Phát hiện người bằng YOLOX (ONNX end2end của OpenMMLab, đã gồm NMS).
pub struct PersonDetector {
    session: Session,
    input: usize,
    pub score_thr: f32,
    pub debug: bool,
}

impl PersonDetector {
    pub fn load(path: &Path, device: Device) -> Result<Self> {
        Ok(Self { session: session(path, device)?, input: 640, score_thr: 0.35, debug: false })
    }

    pub fn detect(&mut self, img: &Frame) -> Result<Vec<BBox>> {
        let s = self.input;
        let ratio = (s as f32 / img.height as f32).min(s as f32 / img.width as f32);
        let (nw, nh) = ((img.width as f32 * ratio) as usize, (img.height as f32 * ratio) as usize);
        // Letterbox: thu nhỏ giữ tỉ lệ, phần còn lại đệm màu 114. Giữ BGR, không chuẩn hoá
        // (theo pipeline.json của model: to_rgb=false, mean=0, std=1).
        let plane = s * s;
        let mut data = vec![114f32; 3 * plane];
        for y in 0..nh {
            for x in 0..nw {
                let px = img.sample((x as f32 + 0.5) / ratio - 0.5, (y as f32 + 0.5) / ratio - 0.5, [114; 3]);
                for c in 0..3 {
                    data[c * plane + y * s + x] = px[c];
                }
            }
        }
        let input = Tensor::from_array(([1usize, 3, s, s], data.into_boxed_slice()))?;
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

#[derive(Debug, Clone, Copy, Serialize)]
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
}

impl PoseEstimator {
    pub fn load(path: &Path, device: Device) -> Result<Self> {
        Ok(Self { session: session(path, device)?, w: 192, h: 256 })
    }

    pub fn estimate(&mut self, img: &Frame, b: &BBox) -> Result<[Keypoint; 17]> {
        let (w, h) = (self.w, self.h);
        let (cx, cy) = ((b.x1 + b.x2) / 2.0, (b.y1 + b.y2) / 2.0);
        let (mut sw, mut sh) = ((b.x2 - b.x1) * 1.25, (b.y2 - b.y1) * 1.25);
        let aspect = w as f32 / h as f32;
        if sw > sh * aspect {
            sh = sw / aspect;
        } else {
            sw = sh * aspect;
        }
        // Chuẩn hoá theo pipeline.json: to_rgb=true, mean/std của ImageNet theo thứ tự RGB.
        const MEAN: [f32; 3] = [123.675, 116.28, 103.53];
        const STD: [f32; 3] = [58.395, 57.12, 57.375];
        let plane = w * h;
        let mut data = vec![0f32; 3 * plane];
        for v in 0..h {
            for u in 0..w {
                let x = cx + (u as f32 - w as f32 / 2.0) * sw / w as f32;
                let y = cy + (v as f32 - h as f32 / 2.0) * sh / h as f32;
                let bgr = img.sample(x, y, [0; 3]);
                let rgb = [bgr[2], bgr[1], bgr[0]];
                for c in 0..3 {
                    data[c * plane + v * w + u] = (rgb[c] - MEAN[c]) / STD[c];
                }
            }
        }
        let input = Tensor::from_array(([1usize, 3, h, w], data.into_boxed_slice()))?;
        let out = self.session.run(ort::inputs![input])?;
        INFERENCE_COUNT.fetch_add(1, Ordering::Relaxed);
        let (sx_shape, sx) = out["simcc_x"].try_extract_tensor::<f32>()?;
        let (sy_shape, sy) = out["simcc_y"].try_extract_tensor::<f32>()?;
        let (lx, ly) = (sx_shape[2] as usize, sy_shape[2] as usize);
        let split = lx as f32 / w as f32; // = 2.0
        let mut kps = [Keypoint { x: 0.0, y: 0.0, score: 0.0 }; 17];
        for k in 0..17 {
            let (ix, vx) = argmax(&sx[k * lx..(k + 1) * lx]);
            let (iy, vy) = argmax(&sy[k * ly..(k + 1) * ly]);
            let (px, py) = (ix as f32 / split, iy as f32 / split);
            kps[k] = Keypoint {
                x: cx + (px - w as f32 / 2.0) * sw / w as f32,
                y: cy + (py - h as f32 / 2.0) * sh / h as f32,
                score: (vx + vy) / 2.0,
            };
        }
        Ok(kps)
    }
}

fn argmax(v: &[f32]) -> (usize, f32) {
    v.iter().enumerate().fold((0, f32::MIN), |a, (i, &x)| if x > a.1 { (i, x) } else { a })
}
