//! Máy trạng thái của app — đảm bảo "lúc quay không chạy AI" ở TẦNG LOGIC (LOCAL_FIRST 11.4).
//!
//! - Đang `Recording` → mọi yêu cầu bắt đầu/tiếp tục phân tích bị TỪ CHỐI.
//! - Đang phân tích mà bấm quay → phân tích bị TẠM DỪNG, lưu điểm dừng, rồi mới quay.
//! - Không có gì tự bắt đầu phân tích: chỉ `request_analysis` do người dùng bấm.

use crate::event::MatchId;

#[derive(Debug, Clone, PartialEq)]
pub enum Activity {
    Idle,
    Recording { match_id: MatchId },
    Analyzing { match_id: MatchId, done_s: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paused {
    pub match_id: MatchId,
    pub done_s: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Đang quay — không được chạy AI.
    Recording,
    /// Đang phân tích trận khác.
    Busy,
    NotRecording,
    NotAnalyzing,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refused::Recording => "Đang quay — không phân tích trong lúc quay để máy không nóng.",
            Refused::Busy => "Đang phân tích một trận khác.",
            Refused::NotRecording => "Không có video nào đang quay.",
            Refused::NotAnalyzing => "Không có phân tích nào đang chạy.",
        })
    }
}

#[derive(Debug)]
pub struct Controller {
    pub activity: Activity,
    pub paused: Option<Paused>,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            activity: Activity::Idle,
            paused: None,
        }
    }
}

impl Controller {
    pub fn is_recording(&self) -> bool {
        matches!(self.activity, Activity::Recording { .. })
    }

    /// Bắt đầu quay. Nếu đang phân tích thì tạm dừng phân tích trước.
    pub fn start_recording(&mut self, match_id: MatchId) -> Result<Option<Paused>, Refused> {
        let paused = match std::mem::replace(&mut self.activity, Activity::Idle) {
            Activity::Recording { match_id: m } => {
                self.activity = Activity::Recording { match_id: m };
                return Err(Refused::Busy);
            }
            Activity::Analyzing { match_id, done_s } => {
                let p = Paused { match_id, done_s };
                self.paused = Some(p.clone());
                Some(p)
            }
            Activity::Idle => None,
        };
        self.activity = Activity::Recording { match_id };
        Ok(paused)
    }

    pub fn stop_recording(&mut self) -> Result<MatchId, Refused> {
        match std::mem::replace(&mut self.activity, Activity::Idle) {
            Activity::Recording { match_id } => Ok(match_id),
            other => {
                self.activity = other;
                Err(Refused::NotRecording)
            }
        }
    }

    /// Người dùng bấm "Phân tích". Trả về giây bắt đầu (tiếp tục từ điểm dừng nếu có).
    pub fn request_analysis(&mut self, match_id: MatchId) -> Result<f64, Refused> {
        match &self.activity {
            Activity::Recording { .. } => Err(Refused::Recording),
            Activity::Analyzing { .. } => Err(Refused::Busy),
            Activity::Idle => {
                let start = match &self.paused {
                    Some(p) if p.match_id == match_id => p.done_s,
                    _ => 0.0,
                };
                if self.paused.as_ref().is_some_and(|p| p.match_id == match_id) {
                    self.paused = None;
                }
                self.activity = Activity::Analyzing {
                    match_id,
                    done_s: start,
                };
                Ok(start)
            }
        }
    }

    /// Tiến độ phân tích. Trả `false` khi phân tích phải dừng (ví dụ vừa bắt đầu quay).
    pub fn progress(&mut self, match_id: &MatchId, done_s: f64) -> bool {
        match &mut self.activity {
            Activity::Analyzing {
                match_id: m,
                done_s: d,
            } if m == match_id => {
                *d = done_s;
                true
            }
            _ => false,
        }
    }

    pub fn finish_analysis(&mut self) -> Result<MatchId, Refused> {
        match std::mem::replace(&mut self.activity, Activity::Idle) {
            Activity::Analyzing { match_id, .. } => Ok(match_id),
            other => {
                self.activity = other;
                Err(Refused::NotAnalyzing)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analysis_refused_while_recording() {
        let mut c = Controller::default();
        c.start_recording("m1".into()).unwrap();
        assert_eq!(c.request_analysis("m0".into()), Err(Refused::Recording));
        assert_eq!(c.request_analysis("m1".into()), Err(Refused::Recording));
        assert_eq!(c.stop_recording().unwrap(), "m1");
        assert_eq!(c.request_analysis("m1".into()), Ok(0.0));
    }

    #[test]
    fn recording_pauses_analysis_and_resume_continues() {
        let mut c = Controller::default();
        c.request_analysis("m0".into()).unwrap();
        assert!(c.progress(&"m0".into(), 42.5));
        let p = c.start_recording("m1".into()).unwrap();
        assert_eq!(
            p,
            Some(Paused {
                match_id: "m0".into(),
                done_s: 42.5
            })
        );
        assert!(
            !c.progress(&"m0".into(), 43.0),
            "phân tích phải dừng khi đang quay"
        );
        c.stop_recording().unwrap();
        assert_eq!(c.request_analysis("m0".into()), Ok(42.5));
        assert_eq!(c.finish_analysis().unwrap(), "m0");
        assert_eq!(c.activity, Activity::Idle);
    }

    #[test]
    fn nothing_starts_by_itself() {
        let mut c = Controller::default();
        c.start_recording("m".into()).unwrap();
        c.stop_recording().unwrap();
        assert_eq!(c.activity, Activity::Idle, "dừng quay KHÔNG tự phân tích");
    }
}
