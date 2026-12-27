//! `badminton suggest <thư_mục_kết_quả>` — gợi ý ảnh đáng lưu từ kết quả `analyze`.
//!
//! Đọc tracks.csv, tìm khoảnh khắc đáng xem của từng người (bứt tốc nhanh nhất, lùi sâu nhất,
//! lên lưới gần nhất, di chuyển ngang rộng nhất), thêm vài ảnh rải đều, rồi lấy đúng khung hình
//! đó từ video gốc và vẽ khung xương từ mốc phân tích lên (không cần overlay.mp4 của cả trận).
//! Ghi suggestions.json: [{t, file, caption, recommended}].

use crate::checkpoint::Store;
use crate::tracks;
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use vision::video::{ReadOpts, VideoReader, probe, save_image};

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub t: f64,
    pub file: String,
    pub caption: String,
    pub recommended: bool,
}

struct Row {
    t: f64,
    player: u32,
    x: f64,
    y: f64,
    conf: f64,
}

fn read_tracks(p: &Path) -> Result<Vec<Row>> {
    let text = std::fs::read_to_string(p).with_context(|| format!("đọc {}", p.display()))?;
    let mut rows = Vec::new();
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 5 {
            continue;
        }
        rows.push(Row { t: f[0].parse()?, player: f[1].parse()?, x: f[2].parse()?, y: f[3].parse()?, conf: f[4].parse()? });
    }
    Ok(rows)
}

/// Chọn khoảnh khắc. `min_gap` giây giữa hai ảnh để không trùng.
/// `max_speed`: tốc độ tối đa từng người trong movement.json — chú thích ảnh dùng đúng con số
/// này để không mâu thuẫn với bảng phân tích (bảng đã loại nhảy vị trí sai và làm mượt).
fn pick(rows: &[Row], n_total: usize, min_gap: f64, max_speed: &BTreeMap<u32, f64>) -> Vec<(f64, String, bool)> {
    const NET: f64 = court::dims::NET_Y;
    let mut by_player: BTreeMap<u32, Vec<&Row>> = BTreeMap::new();
    for r in rows.iter().filter(|r| r.conf >= 0.5) {
        by_player.entry(r.player).or_default().push(r);
    }
    let mut picks: Vec<(f64, String, bool)> = Vec::new();
    let far_enough = |picks: &Vec<(f64, String, bool)>, t: f64| picks.iter().all(|p| (p.0 - t).abs() >= min_gap);

    let mut per_player: Vec<Vec<(f64, String)>> = Vec::new();
    for (pid, v) in &by_player {
        if v.len() < 10 {
            continue;
        }
        // Làm mượt (trung bình trượt 5 điểm) rồi đo tốc độ trên cửa sổ ~0.3 s — chỉ để tìm
        // THỜI ĐIỂM bứt tốc; con số hiển thị lấy từ movement.json.
        let sm: Vec<(f64, f64, f64)> = (0..v.len())
            .map(|i| {
                let (a, b) = (i.saturating_sub(2), (i + 3).min(v.len()));
                let n = (b - a) as f64;
                let (sx, sy) = v[a..b].iter().fold((0.0, 0.0), |(x, y), r| (x + r.x, y + r.y));
                (v[i].t, sx / n, sy / n)
            })
            .collect();
        let mut best_speed = (0.0f64, 0.0f64);
        for i in 0..sm.len() {
            let mut j = i;
            while j + 1 < sm.len() && sm[j + 1].0 - sm[i].0 <= 0.3 {
                j += 1;
            }
            let dt = sm[j].0 - sm[i].0;
            if dt >= 0.2 {
                let d = ((sm[j].1 - sm[i].1).powi(2) + (sm[j].2 - sm[i].2).powi(2)).sqrt();
                let s = d / dt;
                if s > best_speed.0 && s < 8.0 {
                    best_speed = (s, (sm[i].0 + sm[j].0) / 2.0);
                }
            }
        }
        let near_side = v.iter().map(|r| r.y).sum::<f64>() / (v.len() as f64) < NET;
        let depth = |r: &&Row| if near_side { NET - r.y } else { r.y - NET };
        let deepest = v.iter().max_by(|a, b| depth(a).total_cmp(&depth(b)));
        let closest_net = v.iter().min_by(|a, b| depth(a).total_cmp(&depth(b)));
        let cx = court::dims::DOUBLES_WIDTH / 2.0;
        let widest = v.iter().max_by(|a, b| (a.x - cx).abs().total_cmp(&(b.x - cx).abs()));

        let mut cands: Vec<(f64, String)> = Vec::new();
        if best_speed.0 > 0.0 {
            let caption = match max_speed.get(pid) {
                Some(m) => format!("Người {pid}: bứt tốc nhanh nhất ({m:.1} m/s)"),
                None => format!("Người {pid}: bứt tốc nhanh nhất"),
            };
            cands.push((best_speed.1, caption));
        }
        if let Some(r) = deepest {
            cands.push((r.t, format!("Người {pid}: lùi sâu nhất về cuối sân ({:.1} m từ lưới)", depth(&r))));
        }
        if let Some(r) = closest_net {
            cands.push((r.t, format!("Người {pid}: lên sát lưới nhất ({:.1} m)", depth(&r).max(0.0))));
        }
        if let Some(r) = widest {
            cands.push((r.t, format!("Người {pid}: di chuyển ngang rộng nhất")));
        }
        per_player.push(cands);
    }
    // Lần lượt mỗi người một ảnh, để đánh đôi (4 người) không vượt số ảnh yêu cầu và không ai
    // bị bỏ sót.
    for k in 0..4 {
        for cands in &per_player {
            if let Some((t, c)) = cands.get(k).filter(|c| picks.len() < n_total && far_enough(&picks, c.0)) {
                picks.push((*t, c.clone(), true));
            }
        }
    }
    // Rải đều cho đủ số ảnh (không gợi ý mặc định).
    let (t0, t1) = rows.iter().fold((f64::MAX, f64::MIN), |(a, b), r| (a.min(r.t), b.max(r.t)));
    if t1 > t0 {
        let k = n_total.saturating_sub(picks.len()).max(1);
        for i in 0..k {
            let t = t0 + (t1 - t0) * (i as f64 + 0.5) / k as f64;
            if picks.len() < n_total && far_enough(&picks, t) {
                picks.push((t, format!("Khoảnh khắc {:02}:{:02}", (t / 60.0) as u32, (t % 60.0) as u32), false));
            }
        }
    }
    picks.sort_by(|a, b| a.0.total_cmp(&b.0));
    picks
}

/// Tốc độ tối đa đo được (chỉ người có trạng thái "measured").
fn read_max_speed(p: &Path) -> BTreeMap<u32, f64> {
    let v: serde_json::Value = std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    v["players"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["report"]["status"] == "measured")
        .filter_map(|p| Some((p["id"].as_u64()? as u32, p["report"]["metrics"]["max_speed_mps"].as_f64()?)))
        .collect()
}

/// Video gốc + kết quả nhận diện, để lấy một khung hình đã vẽ.
struct Annotated {
    path: std::path::PathBuf,
    info: vision::video::VideoInfo,
    inv: court::Homography,
    frames: Vec<crate::checkpoint::People>,
    tracks: tracks::Tracks,
}

impl Annotated {
    fn open(dir: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(dir.join("movement.json")).context("thiếu movement.json (chạy analyze trước)")?;
        let v: serde_json::Value = serde_json::from_str(&text)?;
        let path = std::path::PathBuf::from(v["video"].as_str().context("movement.json thiếu video")?);
        if !path.is_file() {
            bail!("không còn video gốc {}", path.display());
        }
        let (store, key) = Store::existing(dir)?;
        let h = court::Homography::from_doubles_corners(key.corners_px)?;
        let frames = store.load_all()?;
        let per_side = if v["mode"] == "doubles" { 2 } else { 1 };
        Ok(Self {
            info: probe(&path)?,
            path,
            inv: h.inverse().context("homography không khả nghịch")?,
            tracks: tracks::follow(&frames, &h, per_side, key.start_s, key.fps),
            frames,
        })
    }

    fn shot(&self, t: f64) -> Result<vision::frame::Frame> {
        let tr = &self.tracks;
        let i = (((t - tr.start_s) * tr.fps).round().max(0.0) as usize).min(self.frames.len() - 1);
        let opts = ReadOpts { max_frames: Some(1), fps: Some(tr.fps), ..crate::from_frame(tr.start_s, tr.fps, i as u64) };
        let (_, mut f) = VideoReader::open(&self.path, &self.info, opts)?.next_frame()?.context("video không có khung này")?;
        tr.draw(&mut f, &self.inv, &self.frames[i], i);
        Ok(f)
    }
}

pub fn run(dir: &Path, n_total: usize) -> Result<Vec<Suggestion>> {
    let rows = read_tracks(&dir.join("tracks.csv"))?;
    if rows.is_empty() {
        bail!("tracks.csv trống — không có gì để gợi ý");
    }
    let video = Annotated::open(dir)?;
    let out = dir.join("suggestions");
    std::fs::remove_dir_all(&out).ok();
    std::fs::create_dir_all(&out)?;
    let mut res = Vec::new();
    let max_speed = read_max_speed(&dir.join("movement.json"));
    for (i, (t, caption, rec)) in pick(&rows, n_total, 2.0, &max_speed).into_iter().enumerate() {
        let file = format!("s{i:02}.jpg");
        if let Err(e) = video.shot(t).and_then(|f| save_image(&f, &out.join(&file), 1280)) {
            eprintln!("bỏ ảnh ở giây {t:.1}: {e:#}");
            continue;
        }
        res.push(Suggestion { t, file: format!("suggestions/{file}"), caption, recommended: rec });
    }
    if res.is_empty() {
        bail!("không lấy được ảnh nào từ video");
    }
    std::fs::write(dir.join("suggestions.json"), serde_json::to_string_pretty(&res)?)?;
    println!("Đã gợi ý {} ảnh ({} nên giữ) → {}", res.len(), res.iter().filter(|s| s.recommended).count(), dir.join("suggestions.json").display());
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_fastest_moment_and_spreads() {
        // Người 1 đứng yên ở nửa gần, rồi chạy 2 m trong 0.3 s ở giây 5.
        let mut rows = Vec::new();
        for i in 0..300 {
            let t = i as f64 * 0.05;
            let x = if t < 5.0 { 3.0 } else if t < 5.3 { 3.0 + (t - 5.0) / 0.3 * 2.0 } else { 5.0 };
            rows.push(Row { t, player: 1, x, y: 3.0, conf: 0.9 });
        }
        let p = pick(&rows, 8, 2.0, &BTreeMap::from([(1, 4.2)]));
        assert!(p.iter().all(|x| !x.1.contains("bứt tốc") || x.1.contains("4.2") || !x.1.starts_with("Người 1")));
        assert!(p.iter().any(|(t, c, rec)| *rec && c.contains("bứt tốc") && (*t - 5.15).abs() < 0.3), "{p:?}");
        assert!(p.len() <= 8);
        for w in p.windows(2) {
            assert!(w[1].0 - w[0].0 >= 2.0 - 1e-9);
        }
    }

    /// Lỗi cũ: đánh đôi có 4 người × 4 khoảnh khắc nên ra 16 ảnh dù chỉ xin 12.
    #[test]
    fn doubles_stays_within_requested_count() {
        let mut rows = Vec::new();
        for i in 0..3000 {
            let t = i as f64 * 0.1;
            for player in 1..=4u32 {
                let k = t / 7.0 + player as f64 * 1.7;
                let y = 3.3 + 3.0 * (k * 1.3).sin() + if player > 2 { 6.7 } else { 0.0 };
                rows.push(Row { t, player, x: 3.0 + 2.9 * k.cos(), y, conf: 0.9 });
            }
        }
        let p = pick(&rows, 12, 2.0, &BTreeMap::new());
        assert_eq!(p.len(), 12);
        for n in 1..=4 {
            assert!(p.iter().any(|x| x.1.starts_with(&format!("Người {n}"))), "thiếu người {n}: {p:?}");
        }
    }
}
