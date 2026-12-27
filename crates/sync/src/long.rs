//! Đo lịch sử dài và làm dữ liệu cho bộ thử trình duyệt. Không chạy trong `cargo test` thường.
//! `PACK=<group.json giả> PASS=<mật khẩu giả> MATCHES=1000 OUT=<file> cargo test --release -p sync long -- --ignored --nocapture`
//! `OUT` là danh sách khối như trạm đang giữ (dùng làm seed cho trạm giả).

use super::*;
use badminton_core::event::{MatchResult, Mode, make_at};
use badminton_core::group::Pack;
use badminton_core::identity::{AccountId, Keypair, root_from_phrase};
use scoring::{Format, Kind, Team};
use std::time::Instant;
use store::Store;

#[test]
#[ignore = "đo thời gian, cần gói tài khoản giả"]
fn long_history() {
    let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("đặt {k}"));
    let pack: Pack = serde_json::from_str(&std::fs::read_to_string(env("PACK")).unwrap()).unwrap();
    let n: usize = env("MATCHES").parse().unwrap();
    let names = env("NAMES");
    let logins: Vec<_> = names.split(',').map(|m| pack.login(m, &env("PASS")).expect("đăng nhập")).collect();
    let who: Vec<Identity> = logins.iter().map(|l| Identity { root: root_from_phrase(&l.phrase).unwrap(), device: Keypair::generate() }).collect();
    let k = Keys::new(&logins[0].net).unwrap();
    let dir = std::env::temp_dir().join(format!("badminton-long-{}", std::process::id()));
    let mut s = Store::open(&dir).unwrap();
    logins[0].events.iter().for_each(|e| assert!(s.insert(e).unwrap()));
    let t0 = badminton_core::event::now_ms() - n as u64 * 1_800_000;
    let mut frames: Vec<Value> = Vec::new();
    let mut send = |evs: Vec<Event>, at: u64| {
        let f: Value = serde_json::from_str(&k.pack(&evs.iter().collect::<Vec<_>>(), at / 1000).unwrap().1).unwrap();
        frames.push(f[1].clone());
        evs
    };
    let mut all: Vec<Event> = Vec::new();
    for w in &who {
        all.extend(send(vec![make_at(w, 1000, t0, Body::DeviceAdded { device: w.device_id(), label: "Điện thoại".into() })], t0));
    }
    for i in 0..n {
        let (kind, need) = if i % 2 == 0 { (Kind::Singles, 2) } else { (Kind::Doubles, 4) };
        let p: Vec<_> = (0..need).map(|j| &who[(i + j) % who.len()]).collect();
        let id: Vec<AccountId> = p.iter().map(|x| x.account()).collect();
        let (mid, t) = (format!("{i:032x}"), t0 + i as u64 * 1_800_000 + 60_000);
        let win = i % 3 != 0;
        let rallies = (0..72).map(|r| if (r * 7 + i) % 5 < 3 { Team::A } else { Team::B }).collect();
        let e = [
            Body::MatchCreated { match_id: mid.clone(), kind, ranked: true, mode: Mode::Referee, format: Format::bwf(kind), invited: id[1..].to_vec(), owner_plays: true },
            Body::TeamsSet { match_id: mid.clone(), team_a: id[..need / 2].to_vec(), team_b: id[need / 2..].to_vec(), first_server: Team::A, server_player: 0, receiver_player: 0 },
            Body::MatchStarted { match_id: mid.clone() },
            Body::MatchFinished { match_id: mid, result: MatchResult { games: if win { vec![(21, 15), (21, 15)] } else { vec![(15, 21), (15, 21)] }, winner: if win { Team::A } else { Team::B }, rallies: Some(rallies) } },
        ];
        let e: Vec<Event> = e.into_iter().enumerate().map(|(j, b)| make_at(p[0], 1001 + (i * 4 + j) as u64, t + j as u64, b)).collect();
        let fin = e[3..].to_vec();
        all.extend(send(e[..3].to_vec(), t));
        all.extend(send(fin, t + 900_000));
    }
    std::fs::write(env("OUT"), serde_json::to_string(&frames).unwrap()).unwrap();

    let me = who[0].account();
    let members: Vec<AccountId> = who.iter().map(|w| w.account()).collect();
    let time = |what: &str, f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        println!("{what}: {:?}", t.elapsed());
    };
    println!("{n} trận, {} sự kiện, {} khối", all.len(), frames.len());
    // Trạm trả mới nhất trước, từng khối một.
    let chunks: Vec<Vec<Event>> = frames.iter().rev().map(|f| k.unpack(f["content"].as_str().unwrap()).unwrap()).collect();
    time("cất từng khối vào kho", &mut || chunks.iter().for_each(|c| { crate::accept(&mut s, &me, c.clone()).unwrap(); }));
    time("đọc hết sự kiện", &mut || { s.events().unwrap(); });
    time("tính trạng thái từ kho", &mut || { std::hint::black_box(s.state().unwrap()); });
    time("tính phần đưa lên kênh", &mut || assert!(crate::offer(&s, &me, &members).unwrap().len() >= all.len()));
}
