use badminton_core::event::{self, Body, Event, MatchResult, MediaRef, Mode};
use badminton_core::identity::{self, Identity, Keypair};
use badminton_core::state::{FriendStatus, Phase, State};
use rating::Ruleset;
use scoring::{Format, Kind, Team};

struct Actor {
    id: Identity,
    seq: u64,
    clock: u64,
}

impl Actor {
    fn new(name: &str) -> (Actor, Vec<Event>) {
        let root = identity::root_from_phrase(&identity::new_phrase()).unwrap();
        let mut a = Actor {
            id: Identity {
                root,
                device: Keypair::generate(),
            },
            seq: 0,
            clock: 1_000,
        };
        let e1 = a.ev(Body::AccountCreated {
            name: name.into(),
            avatar: "🏸".into(),
        });
        let e2 = a.ev(Body::DeviceAdded {
            device: a.id.device_id(),
            label: "phone".into(),
        });
        (a, vec![e1, e2])
    }
    fn acc(&self) -> identity::AccountId {
        self.id.account()
    }
    /// Sự kiện với giờ giả tăng dần để test tất định.
    fn ev(&mut self, body: Body) -> Event {
        self.seq += 1;
        self.clock += 10;
        let root_only = matches!(
            body,
            Body::DeviceAdded { .. } | Body::DeviceRevoked { .. } | Body::AccountCreated { .. }
        );
        let key = if root_only {
            &self.id.root
        } else {
            &self.id.device
        };
        Event::sign(
            event::Unsigned {
                author: self.acc(),
                signer: key.public(),
                seq: self.seq,
                time_ms: self.clock,
                body,
            },
            key,
        )
    }
}

fn befriend(a: &mut Actor, b: &mut Actor, log: &mut Vec<Event>) {
    log.push(a.ev(Body::FriendRequested { to: b.acc() }));
    log.push(b.ev(Body::FriendAccepted { from: a.acc() }));
}

/// Tạo trận đơn xếp hạng owner vs other, chơi xong owner thắng 21-10 21-12.
fn singles_match(
    owner: &mut Actor,
    other: &mut Actor,
    log: &mut Vec<Event>,
    mid: &str,
    owner_wins: bool,
) {
    let m = mid.to_string();
    log.push(owner.ev(Body::MatchCreated {
        match_id: m.clone(),
        kind: Kind::Singles,
        ranked: true,
        mode: Mode::Referee,
        format: Format::bwf(Kind::Singles),
        invited: vec![other.acc()],
        owner_plays: true,
    }));
    log.push(owner.ev(Body::TeamsSet {
        match_id: m.clone(),
        team_a: vec![owner.acc()],
        team_b: vec![other.acc()],
        first_server: Team::A,
        server_player: 0,
        receiver_player: 0,
    }));
    log.push(owner.ev(Body::MatchStarted {
        match_id: m.clone(),
    }));
    let result = if owner_wins {
        MatchResult {
            games: vec![(21, 10), (21, 12)],
            winner: Team::A,
            rallies: None,
        }
    } else {
        MatchResult {
            games: vec![(10, 21), (12, 21)],
            winner: Team::B,
            rallies: None,
        }
    };
    log.push(owner.ev(Body::MatchFinished {
        match_id: m,
        result,
    }));
}

#[test]
fn accounts_devices_and_profile() {
    let (mut a, mut log) = Actor::new("Minh");
    log.push(a.ev(Body::ProfileUpdated {
        name: "Minh Pro".into(),
        avatar: "🔥".into(),
        card: Some(event::Card { banner: "lindan".into(), skills: Some([0, 50, 200, 1, 99, 70]), ..Default::default() }),
    }));
    // Đổi tên sau đó mà không gửi thẻ thì thẻ giữ nguyên; JSON không có khoá `card` (chữ ký bản cũ vẫn khớp).
    let plain = a.ev(Body::ProfileUpdated { name: "Minh Pro".into(), avatar: "🔥".into(), card: None });
    assert!(!serde_json::to_string(&plain).unwrap().contains("card"));
    log.push(plain);
    // Thiết bị lạ ký thay tài khoản → bị bỏ.
    let rogue = Keypair::generate();
    let fake = Event::sign(
        event::Unsigned {
            author: a.acc(),
            signer: rogue.public(),
            seq: 1,
            time_ms: 99_999,
            body: Body::ProfileUpdated {
                name: "Hacked".into(),
                avatar: "".into(),
                card: None,
            },
        },
        &rogue,
    );
    log.push(fake);
    let s = State::build(log.iter());
    assert_eq!(s.name(&a.acc()), "Minh Pro");
    let card = &s.accounts[&a.acc()].card;
    assert_eq!(card.banner, "lindan");
    assert_eq!(card.skills, Some([1, 50, 99, 1, 99, 70]));
    assert_eq!(s.rejected, 1);
    assert!(s.display(&a.acc()).starts_with("Minh Pro#"));
}

#[test]
fn friends_lifecycle() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    log.extend(lb);
    log.push(a.ev(Body::FriendRequested { to: b.acc() }));
    let s = State::build(log.iter());
    assert_eq!(s.friend_status(&a.acc(), &b.acc()), FriendStatus::Outgoing);
    assert_eq!(s.incoming_requests(&b.acc()), vec![a.acc()]);
    log.push(b.ev(Body::FriendAccepted { from: a.acc() }));
    let s = State::build(log.iter());
    assert!(s.are_friends(&a.acc(), &b.acc()));
    log.push(a.ev(Body::Unfriended { other: b.acc() }));
    assert_eq!(
        State::build(log.iter()).friend_status(&b.acc(), &a.acc()),
        FriendStatus::None
    );
    // Không thể tự "chấp nhận" khi chưa có lời mời.
    let (mut c, lc) = Actor::new("C");
    log.extend(lc);
    log.push(c.ev(Body::FriendAccepted { from: a.acc() }));
    assert!(!State::build(log.iter()).are_friends(&a.acc(), &c.acc()));
}

#[test]
fn ranked_singles_full_flow_and_order_independence() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    log.extend(lb);
    befriend(&mut a, &mut b, &mut log);
    // Chỉ máy chủ trận bấm: B không phải làm gì.
    singles_match(&mut a, &mut b, &mut log, "m1", true);
    let s = State::build(log.iter());
    let m = &s.matches["m1"];
    assert_eq!(m.phase, Phase::Settled);
    assert_eq!(m.elo[&a.acc()].after, 1220);
    assert_eq!(m.elo[&b.acc()].after, 1180);
    assert_eq!(s.head(&a.acc(), Kind::Singles, &Ruleset::v1()).games, 1);
    assert_eq!(
        s.head(&a.acc(), Kind::Doubles, &Ruleset::v1()).rating,
        1200,
        "ELO đôi tách riêng"
    );

    // Đảo thứ tự sự kiện → cùng kết quả.
    let mut rev = log.clone();
    rev.reverse();
    let s2 = State::build(rev.iter());
    assert_eq!(s2.matches["m1"].elo[&a.acc()].after, 1220);
    let lb = s2.leaderboard(&a.acc(), Kind::Singles, &Ruleset::v1());
    assert_eq!(lb[0].0, a.acc());
}

#[test]
fn only_owner_edits_and_invalid_results_rejected() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    log.extend(lb);
    befriend(&mut a, &mut b, &mut log);
    singles_match(&mut a, &mut b, &mut log, "m1", true);
    log.push(b.ev(Body::VideoAttached {
        match_id: "m1".into(),
        hash: "x".into(),
        duration_s: 1.0,
        source: "b".into(),
    }));
    log.push(b.ev(Body::MatchNoteEdited {
        match_id: "m1".into(),
        note: "hack".into(),
    }));
    let s = State::build(log.iter());
    assert!(s.matches["m1"].video.is_none());
    assert!(s.matches["m1"].note.is_empty());
    log.push(a.ev(Body::VideoAttached {
        match_id: "m1".into(),
        hash: "v".into(),
        duration_s: 60.0,
        source: "phone".into(),
    }));
    assert!(State::build(log.iter()).matches["m1"].has_video());
    log.push(a.ev(Body::MediaDeleted {
        match_id: "m1".into(),
        media: MediaRef::Video,
    }));
    assert!(!State::build(log.iter()).matches["m1"].has_video());

    // 21-20 không phải tỷ số thắng hợp lệ.
    let (mut c, lc) = Actor::new("C");
    log.extend(lc);
    befriend(&mut a, &mut c, &mut log);
    log.push(a.ev(Body::MatchCreated {
        match_id: "m2".into(),
        kind: Kind::Singles,
        ranked: false,
        mode: Mode::Referee,
        format: Format::bwf(Kind::Singles),
        invited: vec![c.acc()],
        owner_plays: true,
    }));
    log.push(a.ev(Body::TeamsSet {
        match_id: "m2".into(),
        team_a: vec![a.acc()],
        team_b: vec![c.acc()],
        first_server: Team::A,
        server_player: 0,
        receiver_player: 0,
    }));
    log.push(a.ev(Body::MatchStarted {
        match_id: "m2".into(),
    }));
    log.push(a.ev(Body::MatchFinished {
        match_id: "m2".into(),
        result: MatchResult {
            games: vec![(21, 20), (21, 5)],
            winner: Team::A,
            rallies: None,
        },
    }));
    assert!(State::build(log.iter()).matches["m2"].result.is_none());
}

/// Bấm nhầm thì chủ trận sửa hoặc huỷ được trong 24 giờ; ELO tự tính lại. Sau đó khoá.
#[test]
fn owner_can_fix_for_a_day_then_locked() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    log.extend(lb);
    befriend(&mut a, &mut b, &mut log);
    singles_match(&mut a, &mut b, &mut log, "m1", true);
    singles_match(&mut a, &mut b, &mut log, "m2", true);
    let fix = |rev| Body::ResultRevised {
        match_id: "m1".into(),
        rev,
        result: MatchResult { games: vec![(10, 21), (10, 21)], winner: Team::B, rallies: None },
    };
    let elo = |log: &Vec<Event>, m: &str, who| State::build(log.iter()).matches[m].elo[&who].clone();
    assert_eq!(elo(&log, "m1", a.acc()).after, 1220);

    // Người không phải chủ trận thì không sửa được.
    log.push(b.ev(fix(1)));
    assert_eq!(elo(&log, "m1", a.acc()).after, 1220);
    log.push(a.ev(fix(1)));
    assert_eq!(elo(&log, "m1", a.acc()).after, 1180);
    assert_eq!(elo(&log, "m2", a.acc()).before, 1180, "trận sau tính lại theo kết quả đã sửa");

    // Quá 24 giờ: sửa và huỷ đều bị bỏ qua.
    a.clock += badminton_core::state::FIX_MS + 1000;
    log.push(a.ev(Body::ResultRevised {
        match_id: "m1".into(),
        rev: 2,
        result: MatchResult { games: vec![(21, 0), (21, 0)], winner: Team::A, rallies: None },
    }));
    log.push(a.ev(Body::MatchCancelled { match_id: "m2".into() }));
    let s = State::build(log.iter());
    assert_eq!(s.matches["m1"].elo[&a.acc()].after, 1180);
    assert_eq!(s.matches["m2"].phase, Phase::Settled);
}

#[test]
fn cancelled_after_finish_gives_elo_back() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    log.extend(lb);
    befriend(&mut a, &mut b, &mut log);
    singles_match(&mut a, &mut b, &mut log, "m1", true);
    log.push(a.ev(Body::MatchCancelled { match_id: "m1".into() }));
    let s = State::build(log.iter());
    assert_eq!(s.matches["m1"].phase, Phase::Cancelled);
    assert_eq!(s.head(&b.acc(), Kind::Singles, &Ruleset::v1()).games, 0);
}

/// Hai máy cùng lưu trận của một người khi mất mạng: về đủ dữ liệu thì máy nào cũng ra cùng ELO,
/// theo giờ lưu trận chứ không theo thứ tự nhận.
#[test]
fn offline_matches_merge_in_time_order_on_every_device() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    let (mut c, lc) = Actor::new("C");
    log.extend(lb);
    log.extend(lc);
    befriend(&mut a, &mut b, &mut log);
    befriend(&mut c, &mut b, &mut log);
    let (mut l1, mut l2) = (Vec::new(), Vec::new());
    a.clock = 50_000;
    singles_match(&mut a, &mut b, &mut l1, "z-truoc", true);
    c.clock = 90_000;
    singles_match(&mut c, &mut b, &mut l2, "a-sau", false);
    let x = State::build(log.iter().chain(&l1).chain(&l2));
    let y = State::build(l2.iter().chain(&log).chain(&l1));
    let led = x.ledger(&b.acc(), Kind::Singles);
    assert_eq!(led.iter().map(|l| l.match_id.as_str()).collect::<Vec<_>>(), ["z-truoc", "a-sau"]);
    assert_eq!((led[0].after, led[1].before), (1180, 1180));
    for p in [a.acc(), b.acc(), c.acc()] {
        assert_eq!(x.ledger(&p, Kind::Singles), y.ledger(&p, Kind::Singles));
    }
}

/// Chỉ bạn bè mới ghi được tên mình vào trận; trận cũ với người đã huỷ kết bạn vẫn giữ.
#[test]
fn only_friends_may_enlist() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    let (x, lx) = Actor::new("X");
    log.extend(lb);
    log.extend(lx);
    befriend(&mut a, &mut b, &mut log);
    let s = State::build(log.iter());
    assert!(s.may_enlist(&a.acc(), &b.acc(), 9_000));
    assert!(!s.may_enlist(&x.acc(), &b.acc(), 9_000));
    b.clock = 5_000;
    log.push(b.ev(Body::Unfriended { other: a.acc() }));
    let s = State::build(log.iter());
    assert!(s.may_enlist(&a.acc(), &b.acc(), 4_000));
    assert!(!s.may_enlist(&a.acc(), &b.acc(), 9_000));
}

#[test]
fn visibility_friends_of_players_only() {
    let (mut a, mut log) = Actor::new("A");
    let (mut b, lb) = Actor::new("B");
    let (mut f, lf) = Actor::new("FriendOfB");
    let (stranger, ls) = Actor::new("Stranger");
    log.extend(lb);
    log.extend(lf);
    log.extend(ls);
    befriend(&mut a, &mut b, &mut log);
    befriend(&mut f, &mut b, &mut log);
    singles_match(&mut a, &mut b, &mut log, "m1", true);
    let s = State::build(log.iter());
    assert!(s.can_view(&f.acc(), &"m1".into()));
    assert!(!s.can_view(&stranger.acc(), &"m1".into()));
    assert_eq!(s.feed(&f.acc()).len(), 1);
    assert!(s.feed(&stranger.acc()).is_empty());
}

#[test]
fn friendly_doubles_with_referee_owner() {
    let (mut r, mut log) = Actor::new("Ref");
    let mut ps = Vec::new();
    for n in ["P1", "P2", "P3", "P4"] {
        let (mut p, lp) = Actor::new(n);
        log.extend(lp);
        befriend(&mut r, &mut p, &mut log);
        ps.push(p);
    }
    let ids: Vec<_> = ps.iter().map(|p| p.acc()).collect();
    log.push(r.ev(Body::MatchCreated {
        match_id: "d1".into(),
        kind: Kind::Doubles,
        ranked: false,
        mode: Mode::Referee,
        format: Format::bwf(Kind::Doubles),
        invited: ids.clone(),
        owner_plays: false,
    }));
    log.push(r.ev(Body::TeamsSet {
        match_id: "d1".into(),
        team_a: ids[..2].to_vec(),
        team_b: ids[2..].to_vec(),
        first_server: Team::B,
        server_player: 1,
        receiver_player: 0,
    }));
    log.push(r.ev(Body::MatchStarted {
        match_id: "d1".into(),
    }));
    log.push(r.ev(Body::MatchFinished {
        match_id: "d1".into(),
        result: MatchResult {
            games: vec![(30, 29), (21, 23), (21, 19)],
            winner: Team::A,
            rallies: None,
        },
    }));
    let s = State::build(log.iter());
    let m = &s.matches["d1"];
    assert_eq!(m.phase, Phase::Confirmed);
    assert!(m.elo.is_empty(), "giao hữu không tính ELO");
}

/// Trận đôi xếp hạng: ELO tính theo trung bình đội, cả 4 người có mắt xích riêng; trận thứ hai
/// đội mạnh hơn (trung bình cao hơn) thua → mất nhiều điểm hơn trận đầu.
#[test]
fn ranked_doubles_team_average() {
    let (mut p1, mut log) = Actor::new("P1");
    let mut others = Vec::new();
    for n in ["P2", "P3", "P4"] {
        let (mut p, lp) = Actor::new(n);
        log.extend(lp);
        befriend(&mut p1, &mut p, &mut log);
        others.push(p);
    }
    let ids: Vec<_> = std::iter::once(p1.acc()).chain(others.iter().map(|p| p.acc())).collect();
    let play = |mid: &str, team_a_wins: bool, p1: &mut Actor, log: &mut Vec<Event>| {
        log.push(p1.ev(Body::MatchCreated {
            match_id: mid.into(),
            kind: Kind::Doubles,
            ranked: true,
            mode: Mode::Referee,
            format: Format::bwf(Kind::Doubles),
            invited: ids[1..].to_vec(),
            owner_plays: true,
        }));
        log.push(p1.ev(Body::TeamsSet {
            match_id: mid.into(),
            team_a: vec![ids[0], ids[1]],
            team_b: vec![ids[2], ids[3]],
            first_server: Team::A,
            server_player: 0,
            receiver_player: 0,
        }));
        log.push(p1.ev(Body::MatchStarted { match_id: mid.into() }));
        let (games, winner) =
            if team_a_wins { (vec![(21, 15), (21, 17)], Team::A) } else { (vec![(15, 21), (17, 21)], Team::B) };
        log.push(p1.ev(Body::MatchFinished { match_id: mid.into(), result: MatchResult { games, winner, rallies: None } }));
    };
    play("dd1", true, &mut p1, &mut log);
    let s = State::build(log.iter());
    assert_eq!(s.matches["dd1"].phase, Phase::Settled);
    let d: Vec<i32> = ids.iter().map(|i| s.matches["dd1"].elo[i].delta).collect();
    assert_eq!(d, vec![20, 20, -20, -20]);

    // Trận 2: đội A (TB 1220) thua đội B (TB 1180) → khớp rating::settle.
    play("dd2", false, &mut p1, &mut log);
    let s = State::build(log.iter());
    let m = &s.matches["dd2"];
    assert_eq!(m.phase, Phase::Settled);
    let e = |r| rating::Entry { rating: r, games: 1 };
    let (ca, cb) = rating::settle(&Ruleset::v1(), &[e(1220), e(1220)], &[e(1180), e(1180)], false);
    let got: Vec<i32> = ids.iter().map(|i| m.elo[i].delta).collect();
    assert_eq!(got, vec![ca[0].delta, ca[1].delta, cb[0].delta, cb[1].delta]);
    assert!(ca[0].delta < -20, "đội mạnh hơn thua phải mất nhiều hơn 20: {}", ca[0].delta);
    // Bảng đơn không bị ảnh hưởng.
    assert_eq!(s.head(&ids[0], Kind::Singles, &Ruleset::v1()).rating, 1200);
    assert_eq!(s.head(&ids[0], Kind::Doubles, &Ruleset::v1()).rating, 1220 + ca[0].delta);
}
