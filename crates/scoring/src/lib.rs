//! Luật tính điểm cầu lông BWF (đơn & đôi), tách khỏi giao diện.
//!
//! Trạng thái trận được TÍNH LẠI từ danh sách rally (event sourcing): hoàn tác = bỏ rally
//! cuối. Không có trạng thái nào được sửa tay, nên điểm không thể lệch.
//!
//! Luật (BWF, rally point):
//! - Ván tới 21, phải hơn 2 điểm; 29–29 thì điểm thứ 30 thắng. Thắng 2/3 ván.
//! - Bên thắng rally được 1 điểm và giao cầu tiếp.
//! - Điểm bên giao chẵn → giao từ ô phải, lẻ → ô trái.
//! - Đôi: bên giao thắng rally → cùng người giao, hai người đổi ô. Bên nhận thắng rally →
//!   giành quyền giao, người đứng ở ô ứng với điểm (chẵn: phải, lẻ: trái) giao; không ai đổi ô.
//! - Đổi sân sau mỗi ván, và ở ván quyết định khi một bên chạm 11 điểm.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Team {
    A,
    B,
}

impl Team {
    pub fn other(self) -> Team {
        match self {
            Team::A => Team::B,
            Team::B => Team::A,
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Singles,
    Doubles,
}

/// Thể thức. Mặc định chuẩn BWF; có thể đổi cho trận giao hữu (ví dụ 1 ván 15 điểm).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    pub kind: Kind,
    pub points_to_win: u8,
    pub cap: u8,
    pub games_to_win: u8,
}

impl Format {
    pub fn bwf(kind: Kind) -> Self {
        Self { kind, points_to_win: 21, cap: 30, games_to_win: 2 }
    }
    pub fn max_games(&self) -> u8 {
        self.games_to_win.wrapping_mul(2).wrapping_sub(1)
    }
}

/// Thiết lập ban đầu: đội giao trước; với đánh đôi, người giao và người nhận đầu tiên
/// (chỉ số 0/1 trong đội), hai người này đứng ô phải.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    pub format: Format,
    pub first_server: Team,
    pub first_server_player: u8,
    pub first_receiver_player: u8,
}

impl Setup {
    pub fn singles(first_server: Team) -> Self {
        Self { format: Format::bwf(Kind::Singles), first_server, first_server_player: 0, first_receiver_player: 0 }
    }
    pub fn doubles(first_server: Team, server_player: u8, receiver_player: u8) -> Self {
        Self {
            format: Format::bwf(Kind::Doubles),
            first_server,
            first_server_player: server_player,
            first_receiver_player: receiver_player,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Court {
    Right,
    Left,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Tỷ số các ván đã xong, (A, B).
    pub finished_games: Vec<(u8, u8)>,
    /// Ván đang chơi, (A, B).
    pub score: (u8, u8),
    pub server: Team,
    /// Người giao (0/1 trong đội; đánh đơn luôn 0).
    pub server_player: u8,
    pub receiver_player: u8,
    pub serve_court: Court,
    /// `right[team]` = người đang đứng ô phải của đội đó (đánh đôi).
    pub right: [u8; 2],
    pub winner: Option<Team>,
    /// Vừa xảy ra lúc phải đổi sân (sau ván, hoặc chạm 11 ở ván quyết định).
    pub change_ends: bool,
    pub rallies: u32,
}

impl State {
    pub fn game_number(&self) -> usize {
        self.finished_games.len() + 1
    }
    pub fn games_won(&self) -> (u8, u8) {
        let a = self.finished_games.iter().filter(|(x, y)| x > y).count() as u8;
        (a, self.finished_games.len() as u8 - a)
    }
    fn pts(&self, t: Team) -> u8 {
        if t == Team::A { self.score.0 } else { self.score.1 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScoreError {
    MatchOver,
    InvalidPlayer,
}

impl std::fmt::Display for ScoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MatchOver => write!(f, "trận đã kết thúc"),
            Self::InvalidPlayer => write!(f, "chỉ số người chơi không hợp lệ"),
        }
    }
}
impl std::error::Error for ScoreError {}

fn game_won(f: &Format, me: u8, opp: u8) -> bool {
    me >= f.cap || (me >= f.points_to_win && me >= opp + 2)
}

fn court_for(points: u8) -> Court {
    if points % 2 == 0 { Court::Right } else { Court::Left }
}

/// Bảng điểm: thiết lập + danh sách bên thắng từng rally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scoreboard {
    pub setup: Setup,
    pub rallies: Vec<Team>,
}

impl Scoreboard {
    pub fn new(setup: Setup) -> Result<Self, ScoreError> {
        let max = if setup.format.kind == Kind::Doubles { 1 } else { 0 };
        if setup.first_server_player > max || setup.first_receiver_player > max {
            return Err(ScoreError::InvalidPlayer);
        }
        Ok(Self { setup, rallies: Vec::new() })
    }

    /// Ghi một rally. Trả về trạng thái mới.
    pub fn point(&mut self, winner: Team) -> Result<State, ScoreError> {
        if self.state().winner.is_some() {
            return Err(ScoreError::MatchOver);
        }
        self.rallies.push(winner);
        Ok(self.state())
    }

    /// Bỏ rally cuối.
    pub fn undo(&mut self) -> Option<Team> {
        self.rallies.pop()
    }

    pub fn state(&self) -> State {
        replay(&self.setup, &self.rallies)
    }
}

/// Tính trạng thái từ đầu. Rally sau khi trận đã kết thúc bị bỏ qua.
pub fn replay(setup: &Setup, rallies: &[Team]) -> State {
    let f = setup.format;
    let doubles = f.kind == Kind::Doubles;
    let mut right = [0u8; 2];
    if doubles {
        right[setup.first_server.idx()] = setup.first_server_player;
        right[setup.first_server.other().idx()] = setup.first_receiver_player;
    }
    let mut s = State {
        finished_games: Vec::new(),
        score: (0, 0),
        server: setup.first_server,
        server_player: setup.first_server_player,
        receiver_player: setup.first_receiver_player,
        serve_court: Court::Right,
        right,
        winner: None,
        change_ends: false,
        rallies: 0,
    };
    for &w in rallies {
        if s.winner.is_some() {
            break;
        }
        s.rallies += 1;
        s.change_ends = false;
        let serving = s.server;
        if w == Team::A { s.score.0 += 1 } else { s.score.1 += 1 }

        let (me, opp) = (s.pts(w), s.pts(w.other()));
        if game_won(&f, me, opp) {
            s.finished_games.push(s.score);
            s.change_ends = true;
            let (ga, gb) = s.games_won();
            if ga == f.games_to_win || gb == f.games_to_win {
                s.winner = Some(w);
                continue;
            }
            // Ván mới: bên thắng ván giao trước từ ô phải; giữ nguyên vị trí người chơi.
            s.score = (0, 0);
            s.server = w;
            s.serve_court = Court::Right;
            s.server_player = s.right[w.idx()];
            s.receiver_player = s.right[w.other().idx()];
            continue;
        }
        // Ván quyết định: đổi sân khi bên dẫn chạm 11.
        let deciding = s.finished_games.len() as u8 == f.max_games() - 1;
        let mid = f.points_to_win / 2 + 1; // 11 khi chơi tới 21
        if deciding && me == mid && opp < mid {
            s.change_ends = true;
        }

        if doubles {
            if w == serving {
                // Cùng người giao, hai người bên giao đổi ô.
                let t = w.idx();
                s.right[t] = 1 - s.right[t];
            } else {
                // Giành quyền giao: người ở ô ứng với điểm của đội giao.
                s.server = w;
                let pts = s.pts(w);
                s.server_player = match court_for(pts) {
                    Court::Right => s.right[w.idx()],
                    Court::Left => 1 - s.right[w.idx()],
                };
            }
            s.serve_court = court_for(s.pts(s.server));
            let recv = s.server.other().idx();
            s.receiver_player = match s.serve_court {
                Court::Right => s.right[recv],
                Court::Left => 1 - s.right[recv],
            };
        } else {
            s.server = w;
            s.serve_court = court_for(s.pts(w));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use Team::*;

    fn play(b: &mut Scoreboard, seq: &[(Team, u32)]) {
        for &(t, n) in seq {
            for _ in 0..n {
                b.point(t).unwrap();
            }
        }
    }

    #[test]
    fn singles_basic_game_and_serve_court() {
        let mut b = Scoreboard::new(Setup::singles(A)).unwrap();
        let s = b.point(A).unwrap();
        assert_eq!((s.score, s.server, s.serve_court), ((1, 0), A, Court::Left));
        let s = b.point(B).unwrap();
        assert_eq!((s.score, s.server, s.serve_court), ((1, 1), B, Court::Left));
        let s = b.point(B).unwrap();
        assert_eq!((s.server, s.serve_court), (B, Court::Right));
    }

    #[test]
    fn deuce_and_cap() {
        let mut b = Scoreboard::new(Setup::singles(A)).unwrap();
        play(&mut b, &[(A, 20), (B, 20)]);
        let s = b.point(A).unwrap();
        assert_eq!(s.finished_games.len(), 0, "21-20 chưa thắng");
        let s = b.point(A).unwrap();
        assert_eq!(s.finished_games, vec![(22, 20)]);
        // Ván 2: 29-29 → điểm thứ 30 thắng
        play(&mut b, &[(A, 20), (B, 20)]);
        for _ in 0..9 {
            b.point(A).unwrap();
            b.point(B).unwrap();
        }
        assert_eq!(b.state().score, (29, 29));
        let s = b.point(B).unwrap();
        assert_eq!(s.finished_games, vec![(22, 20), (29, 30)]);
        assert_eq!(s.winner, None);
    }

    #[test]
    fn best_of_three_and_match_over() {
        let mut b = Scoreboard::new(Setup::singles(A)).unwrap();
        play(&mut b, &[(A, 21), (B, 21)]);
        let s = b.state();
        assert_eq!(s.games_won(), (1, 1));
        assert_eq!(s.server, B, "bên thắng ván trước giao trước");
        play(&mut b, &[(A, 10)]);
        let s = b.point(A).unwrap();
        assert!(s.change_ends, "ván quyết định đổi sân ở 11");
        play(&mut b, &[(A, 10)]);
        let s = b.state();
        assert_eq!(s.winner, Some(A));
        assert_eq!(s.finished_games, vec![(21, 0), (0, 21), (21, 0)]);
        assert_eq!(b.point(B), Err(ScoreError::MatchOver));
    }

    #[test]
    fn undo_restores_exact_state() {
        let mut b = Scoreboard::new(Setup::doubles(A, 0, 1)).unwrap();
        play(&mut b, &[(A, 3), (B, 2)]);
        let before = b.state();
        b.point(A).unwrap();
        b.undo();
        assert_eq!(b.state(), before);
    }

    /// Ví dụ chuẩn trong Luật BWF (Phụ lục "Đánh đôi"): A1/A2 vs B1/B2, A1 giao cho B1.
    #[test]
    fn doubles_service_rotation_bwf_example() {
        // Đội A: A1=0, A2=1; Đội B: B1=0, B2=1. A1 giao, B1 nhận, cả hai ở ô phải.
        let mut b = Scoreboard::new(Setup::doubles(A, 0, 0)).unwrap();
        let s = b.state();
        assert_eq!((s.server, s.server_player, s.receiver_player, s.serve_court), (A, 0, 0, Court::Right));
        // A thắng: 1-0, A1 giao tiếp từ ô trái cho B2.
        let s = b.point(A).unwrap();
        assert_eq!((s.score, s.server_player, s.serve_court, s.receiver_player), ((1, 0), 0, Court::Left, 1));
        // B thắng: 1-1, B giao. B có 1 điểm (lẻ) → người ở ô trái của B giao = B2; nhận là A ở ô trái.
        let s = b.point(B).unwrap();
        assert_eq!((s.server, s.server_player, s.serve_court), (B, 1, Court::Left));
        // A đã đổi ô sau điểm 1-0 → A1 ở ô trái → A1 nhận.
        assert_eq!(s.receiver_player, 0);
        // B thắng: 1-2, B2 giao tiếp, B đổi ô, giao từ ô phải cho A2 (ô phải của A).
        let s = b.point(B).unwrap();
        assert_eq!((s.score, s.server_player, s.serve_court, s.receiver_player), ((1, 2), 1, Court::Right, 1));
        // A thắng: 2-2, A giành giao, A có 2 (chẵn) → người ô phải của A = A2 giao.
        let s = b.point(A).unwrap();
        assert_eq!((s.server, s.server_player, s.serve_court), (A, 1, Court::Right));
    }

    #[test]
    fn invalid_setup() {
        assert_eq!(
            Scoreboard::new(Setup { first_server_player: 1, ..Setup::singles(A) }),
            Err(ScoreError::InvalidPlayer)
        );
    }
}
