//! Độ chắc của dữ liệu: giữ nguyên chữ ký và ELO của lịch sử cũ, không phụ thuộc thứ tự nhận,
//! đồng hồ sai, số cực trị, lịch sử dài.

use badminton_core::event::{Body, Event, MatchResult, Mode, PhotoRef, Unsigned};
use badminton_core::identity::{AccountId, Identity, Keypair};
use badminton_core::state::{FIX_MS, Phase, State};
use scoring::{Format, Kind, Team};

/// Số ngẫu nhiên có hạt giống: lần nào chạy cũng ra cùng một lịch sử.
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn person(n: u8) -> Identity {
    Identity { root: Keypair::from_secret([n; 32]), device: Keypair::from_secret([n + 100; 32]) }
}

fn sign(id: &Identity, seq: u64, time_ms: u64, body: Body) -> Event {
    let root = matches!(body, Body::DeviceAdded { .. } | Body::DeviceRevoked { .. } | Body::AccountCreated { .. });
    let key = if root { &id.root } else { &id.device };
    Event::sign(Unsigned { author: id.account(), signer: key.public(), seq, time_ms, body }, key)
}

fn score(r: &mut Rng, a_wins: bool) -> MatchResult {
    let l = |r: &mut Rng| r.next(20) as u8;
    let (x, y) = (l(r), l(r));
    let games = if a_wins { vec![(21, x), (21, y)] } else { vec![(x, 21), (y, 21)] };
    MatchResult { games, winner: if a_wins { Team::A } else { Team::B }, rallies: None }
}

const T0: u64 = 1_780_000_000_000;

/// Nhóm `n` người đã là bạn và `matches` trận: đơn, đôi, giao hữu, trận có sửa, xoá, báo sai kiểu cũ,
/// xác nhận kiểu cũ, đồng hồ lệch, hai máy cùng sửa, sửa quá hạn.
fn history(n: u8, matches: u64) -> (Vec<Identity>, Vec<Event>) {
    let who: Vec<Identity> = (1..=n).map(person).collect();
    let mut r = Rng(7);
    let mut out = Vec::new();
    let mut seq = 0;
    let mut push = |out: &mut Vec<Event>, i: usize, t: u64, b: Body| {
        seq += 1;
        out.push(sign(&who[i], seq, t, b));
    };
    for i in 0..who.len() {
        push(&mut out, i, T0, Body::AccountCreated { name: format!("Người {i}"), avatar: "🏸".into() });
        push(&mut out, i, T0, Body::DeviceAdded { device: who[i].device_id(), label: "Điện thoại".into() });
        for j in 0..i {
            push(&mut out, i, T0 + 1, Body::FriendRequested { to: who[j].account() });
            push(&mut out, j, T0 + 2, Body::FriendAccepted { from: who[i].account() });
        }
    }
    for k in 0..matches {
        let doubles = r.next(2) == 0;
        let need = if doubles { 4 } else { 2 };
        let mut p: Vec<usize> = (0..who.len()).collect();
        for i in 0..need {
            let j = i + r.next((p.len() - i) as u64) as usize;
            p.swap(i, j);
        }
        let ids: Vec<AccountId> = p[..need].iter().map(|&i| who[i].account()).collect();
        // Mỗi máy lệch giờ tới 3 phút.
        let t = T0 + k * 1_200_000 + r.next(360_000);
        let mid = format!("{k:032x}");
        let kind = if doubles { Kind::Doubles } else { Kind::Singles };
        let own = p[0];
        let ranked = r.next(8) != 0;
        push(&mut out, own, t, Body::MatchCreated { match_id: mid.clone(), kind, ranked, mode: Mode::Referee, format: Format::bwf(kind), invited: ids[1..].to_vec(), owner_plays: true });
        push(&mut out, own, t + 1, Body::TeamsSet { match_id: mid.clone(), team_a: ids[..need / 2].to_vec(), team_b: ids[need / 2..].to_vec(), first_server: Team::A, server_player: 0, receiver_player: 0 });
        push(&mut out, own, t + 2, Body::MatchStarted { match_id: mid.clone() });
        let win = r.next(2) == 0;
        let res = score(&mut r, win);
        push(&mut out, own, t + 900_000, Body::MatchFinished { match_id: mid.clone(), result: res });
        let end = t + 900_000;
        match r.next(12) {
            0 => {
                let res = score(&mut r, !win);
                push(&mut out, own, end + FIX_MS, Body::ResultRevised { match_id: mid, rev: 1, result: res });
            }
            1 => {
                let res = score(&mut r, !win);
                push(&mut out, own, end + FIX_MS + 1, Body::ResultRevised { match_id: mid, rev: 1, result: res });
            }
            2 => push(&mut out, own, end + 5, Body::MatchCancelled { match_id: mid }),
            3 => push(&mut out, own, end + FIX_MS + 1, Body::MatchCancelled { match_id: mid }),
            4 => push(&mut out, p[1], end + 9, Body::ResultDisputed { match_id: mid, result_rev: 0, reason: "sai".into() }),
            5 => push(&mut out, p[1], end + 9, Body::ResultConfirmed { match_id: mid, result_rev: 0, based_on: None, rating: 1200, games: 0, ruleset: 1 }),
            6 => {
                for dt in [70, 60] {
                    let w = r.next(2) == 0;
                    let res = score(&mut r, w);
                    push(&mut out, own, end + dt, Body::ResultRevised { match_id: mid.clone(), rev: 1, result: res });
                }
            }
            7 => push(&mut out, p[1], end + 9, Body::CommentAdded { match_id: mid, text: "hay \"quá\" 🏸\n".into() }),
            _ => {}
        }
    }
    (who, out)
}

/// Dấu vân tay của mọi mắt xích ELO.
fn elo_print(s: &State) -> String {
    let mut h = blake3::Hasher::new();
    for ((who, kind), links) in &s.ledgers {
        for l in links {
            h.update(format!("{who} {kind:?} {} {} {} {}\n", l.match_id, l.before, l.after, l.games_after).as_bytes());
        }
    }
    h.finalize().to_hex()[..32].to_string()
}

/// Bản chụp bằng bản web 199e150. Test này đỏ nghĩa là chữ ký hoặc ELO của lịch sử cũ đã đổi: KHÔNG sửa số,
/// phải sửa code.
#[test]
fn old_history_keeps_ids_signatures_and_elo() {
    let (_, evs) = history(9, 400);
    let mut h = blake3::Hasher::new();
    for e in &evs {
        h.update(serde_json::to_string(e).unwrap().as_bytes());
    }
    let s = State::build(&evs);
    let got = (evs.len(), h.finalize().to_hex()[..32].to_string(), s.rejected, s.ledgers.values().map(Vec::len).sum::<usize>(), elo_print(&s));
    println!("{got:?}");
    assert_eq!(got, old_app());
}

fn old_app() -> (usize, String, usize, usize, String) {
    (1979, "de5da0e84b5da0856c81d22c89280595".into(), 95, 878, "20785514db2bc91f704ce2fba433d12d".into())
}

#[test]
fn any_order_and_duplicates_give_the_same_elo() {
    let (_, mut evs) = history(9, 150);
    let want = elo_print(&State::build(&evs));
    let mut r = Rng(3);
    for _ in 0..8 {
        let extra: Vec<Event> = (0..40).map(|_| evs[r.next(evs.len() as u64) as usize].clone()).collect();
        let mut mix: Vec<Event> = evs.iter().cloned().chain(extra).collect();
        for i in (1..mix.len()).rev() {
            mix.swap(i, r.next(i as u64 + 1) as usize);
        }
        assert_eq!(elo_print(&State::build(&mix)), want);
        evs = mix;
        evs.sort_by(|a, b| a.id.cmp(&b.id));
        evs.dedup_by(|a, b| a.id == b.id);
    }
}

/// Sự kiện có số lẻ (giây trong video, số đo) ghi ra JSON rồi đọc lại phải còn đúng chữ ký.
#[test]
fn fractional_numbers_survive_storage() {
    let me = person(1);
    let mut r = Rng(11);
    let mut bad = 0;
    for i in 0..3000u64 {
        let t = (r.next(1 << 30) as f64 * (1 << 20) as f64 + r.next(1 << 20) as f64) / (1u64 << 50) as f64 * 3600.0;
        let e = sign(&me, i, T0, Body::PhotosPublished { match_id: "m".into(), photos: vec![PhotoRef { hash: "h".into(), t, caption: String::new() }] });
        let back: Event = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        bad += !back.verify() as u32;
    }
    assert_eq!(bad, 0, "số sự kiện hỏng chữ ký sau khi lưu");
}

/// Trận bị báo sai ở bản cũ chờ chủ trận "sửa hoặc xoá": xoá phải có tác dụng dù đã quá 24 giờ.
#[test]
fn owner_can_delete_a_disputed_match_after_24h() {
    let (who, mut log) = history(2, 0);
    let mid = "a".repeat(32);
    let ids = [who[0].account(), who[1].account()];
    let t = T0 + 1000;
    for (i, (p, dt, b)) in [
        (0, 0, Body::MatchCreated { match_id: mid.clone(), kind: Kind::Singles, ranked: true, mode: Mode::Referee, format: Format::bwf(Kind::Singles), invited: vec![ids[1]], owner_plays: true }),
        (0, 1, Body::TeamsSet { match_id: mid.clone(), team_a: vec![ids[0]], team_b: vec![ids[1]], first_server: Team::A, server_player: 0, receiver_player: 0 }),
        (0, 2, Body::MatchStarted { match_id: mid.clone() }),
        (0, 3, Body::MatchFinished { match_id: mid.clone(), result: score(&mut Rng(1), true) }),
        (1, 4, Body::ResultDisputed { match_id: mid.clone(), result_rev: 0, reason: "sai".into() }),
    ]
    .into_iter()
    .enumerate()
    {
        log.push(sign(&who[p], 100 + i as u64, t + dt, b));
    }
    let late = t + 3 * FIX_MS;
    let s = State::build(&log);
    assert_eq!(s.matches[&mid].phase, Phase::Disputed);
    assert!(s.matches[&mid].can_fix(late), "giao diện cho bấm Xoá trận");
    log.push(sign(&who[0], 200, late, Body::MatchCancelled { match_id: mid.clone() }));
    let s = State::build(&log);
    assert_eq!((s.matches[&mid].phase, s.rejected), (Phase::Cancelled, 0));
    // Người khác thì không xoá được.
    log.pop();
    log.push(sign(&who[1], 200, late, Body::MatchCancelled { match_id: mid.clone() }));
    assert_eq!(State::build(&log).matches[&mid].phase, Phase::Disputed);
}

/// Bạn bè dùng app bị sửa có thể gửi số vô lý; không máy nào được sập vì nó.
#[test]
fn absurd_numbers_do_not_crash() {
    let (who, mut log) = history(2, 0);
    let ids = [who[0].account(), who[1].account()];
    let mid = "b".repeat(32);
    let max = u64::MAX;
    for (i, b) in [
        Body::MatchCreated { match_id: mid.clone(), kind: Kind::Singles, ranked: true, mode: Mode::Referee, format: Format { cap: 255, points_to_win: 0, ..Format::bwf(Kind::Singles) }, invited: vec![ids[1]], owner_plays: true },
        Body::TeamsSet { match_id: mid.clone(), team_a: vec![ids[0]], team_b: vec![ids[1]], first_server: Team::A, server_player: 0, receiver_player: 0 },
        Body::MatchStarted { match_id: mid.clone() },
        Body::MatchFinished { match_id: mid.clone(), result: MatchResult { games: vec![(255, 253), (255, 253)], winner: Team::A, rallies: None } },
        Body::ResultRevised { match_id: mid.clone(), rev: u32::MAX, result: MatchResult { games: vec![(0, 0)], winner: Team::A, rallies: None } },
        Body::ResultDisputed { match_id: mid.clone(), result_rev: u32::MAX, reason: String::new() },
        Body::MatchCancelled { match_id: mid.clone() },
    ]
    .into_iter()
    .enumerate()
    {
        log.push(sign(&who[0], max - i as u64, max, b));
    }
    State::build(&log);
    for (cap, games_to_win) in [(0, 0), (30, 255)] {
        let f = Format { cap, games_to_win, ..Format::bwf(Kind::Singles) };
        badminton_core::state::valid_result(&f, &MatchResult { games: vec![(1, 0)], winner: Team::A, rallies: None });
    }
}

/// Đo thời gian: `cargo test --release -p badminton-core --test solid -- --ignored --nocapture long`
#[test]
#[ignore = "đo thời gian"]
fn long_history_timing() {
    for n in [100, 500, 1000, 2500] {
        let (_, evs) = history(9, n);
        State::build(&evs); // lần đầu có kiểm chữ ký
        let t = std::time::Instant::now();
        for _ in 0..5 {
            std::hint::black_box(State::build(&evs));
        }
        let full = t.elapsed() / 5;
        let t = std::time::Instant::now();
        for _ in 0..5 {
            std::hint::black_box(State::build_stored(&evs));
        }
        println!("{n} trận, {} sự kiện: build {full:?}, build_stored {:?}", evs.len(), t.elapsed() / 5);
    }
}
