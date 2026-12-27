//! Trạng thái được TÍNH từ tập sự kiện. Kết quả không phụ thuộc thứ tự nhận sự kiện:
//! sự kiện được xử lý theo từng pha (tài khoản → bạn bè → trận → nội dung), trong mỗi pha
//! sắp theo (giờ ký, id). Hai máy có cùng tập sự kiện luôn ra cùng trạng thái.

use crate::event::{Body, Card, Event, EventId, MatchId, MatchResult, MediaRef, Mode, PhotoRef};
use crate::identity::{AccountId, DeviceId};
use rating::{Entry, Ruleset};
use scoring::{Format, Kind, Team};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Serialize)]
pub struct Account {
    pub id: AccountId,
    pub name: String,
    pub avatar: String,
    pub devices: BTreeMap<DeviceId, DeviceInfo>,
    profile_time: (u64, EventId),
    pub card: Card,
    card_time: (u64, EventId),
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceInfo {
    pub label: String,
    pub revoked_at: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FriendStatus {
    None,
    /// Mình đã gửi lời mời, chờ bên kia.
    Outgoing,
    /// Bên kia gửi lời mời cho mình.
    Incoming,
    Friends,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Teams {
    pub a: Vec<AccountId>,
    pub b: Vec<AccountId>,
    pub first_server: Team,
    pub server_player: u8,
    pub receiver_player: u8,
}

impl Teams {
    pub fn team_of(&self, p: &AccountId) -> Option<Team> {
        if self.a.contains(p) {
            Some(Team::A)
        } else if self.b.contains(p) {
            Some(Team::B)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Confirmation {
    pub based_on: Option<MatchId>,
    pub rating: i32,
    pub games: u32,
    pub ruleset: u32,
    pub time_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comment {
    pub author: AccountId,
    pub text: String,
    pub time_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VideoInfo {
    pub hash: String,
    pub duration_s: f64,
    pub source: String,
}

/// Một mắt xích trong sổ ELO.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    pub match_id: MatchId,
    pub before: i32,
    pub after: i32,
    pub delta: i32,
    pub games_after: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Phase {
    /// Chờ người được mời bấm Tham gia.
    Lobby,
    /// Đủ người, chờ chủ trận xếp đội.
    NeedTeams,
    /// Đã xếp đội, chưa bắt đầu.
    Ready,
    Playing,
    /// Có kết quả, chờ mọi người xác nhận.
    WaitingConfirm,
    Disputed,
    /// Trận xếp hạng đã tính ELO (khoá tỷ số).
    Settled,
    /// Trận giao hữu đã được mọi người xác nhận.
    Confirmed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Match {
    pub id: MatchId,
    pub owner: AccountId,
    pub created_ms: u64,
    pub kind: Kind,
    pub ranked: bool,
    pub mode: Mode,
    pub format: Format,
    pub invited: Vec<AccountId>,
    pub owner_plays: bool,
    pub accepted: BTreeSet<AccountId>,
    pub declined: BTreeSet<AccountId>,
    pub teams: Option<Teams>,
    pub started: bool,
    pub cancelled: bool,
    pub result: Option<MatchResult>,
    pub result_rev: u32,
    /// Mọi lời xác nhận của từng người cho kết quả hiện tại (có thể xác nhận lại).
    pub confirmations: BTreeMap<AccountId, Vec<Confirmation>>,
    pub disputes: BTreeMap<AccountId, String>,
    pub video: Option<VideoInfo>,
    pub analysis: Option<serde_json::Value>,
    pub photos: Vec<PhotoRef>,
    pub note: String,
    pub reactions: BTreeMap<AccountId, String>,
    pub comments: Vec<Comment>,
    /// Thay đổi ELO khi trận đã tính (theo người chơi).
    pub elo: BTreeMap<AccountId, Link>,
    /// Người chơi có lời xác nhận không khớp đầu chuỗi ELO (cần xác nhận lại).
    pub stale: BTreeSet<AccountId>,
    pub phase: Phase,
}

impl Match {
    /// Người chơi (không gồm trọng tài không chơi).
    pub fn players(&self) -> Vec<AccountId> {
        let mut v = Vec::new();
        if self.owner_plays {
            v.push(self.owner);
        }
        v.extend(self.invited.iter().copied());
        v
    }
    pub fn required_players(kind: Kind) -> usize {
        if kind == Kind::Singles { 2 } else { 4 }
    }
    pub fn everyone_joined(&self) -> bool {
        self.invited.iter().all(|p| self.accepted.contains(p))
    }
    /// Ai còn thiếu xác nhận.
    pub fn missing_confirmations(&self) -> Vec<AccountId> {
        self.players()
            .into_iter()
            .filter(|p| self.confirmations.get(p).is_none_or(|v| v.is_empty()))
            .collect()
    }
    /// Kết quả đã được tất cả người chơi xác nhận → khoá, không sửa/tranh chấp được nữa.
    pub fn result_frozen(&self) -> bool {
        self.result.is_some() && self.disputes.is_empty() && self.missing_confirmations().is_empty()
    }
    pub fn has_video(&self) -> bool {
        self.video.is_some()
    }
    pub fn analyzed(&self) -> bool {
        self.analysis.is_some()
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Head<'a> {
    pub last: Option<&'a MatchId>,
    pub rating: i32,
    pub games: u32,
}

#[derive(Debug, Default)]
pub struct State {
    pub accounts: BTreeMap<AccountId, Account>,
    pub matches: BTreeMap<MatchId, Match>,
    /// (người gửi, người nhận) → giờ gửi lời mời mới nhất.
    requests: HashMap<(AccountId, AccountId), u64>,
    /// (người chấp nhận, người gửi) → giờ chấp nhận mới nhất.
    accepts: HashMap<(AccountId, AccountId), u64>,
    declines: HashMap<(AccountId, AccountId), u64>,
    /// Cặp (nhỏ, lớn) → giờ huỷ kết bạn mới nhất.
    unfriends: HashMap<(AccountId, AccountId), u64>,
    pub ledgers: BTreeMap<(AccountId, KindKey), Vec<Link>>,
    pub rejected: usize,
}

/// Khoá loại trận dùng cho BTreeMap (Kind chưa có Ord).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum KindKey {
    Singles,
    Doubles,
}
impl From<Kind> for KindKey {
    fn from(k: Kind) -> Self {
        match k {
            Kind::Singles => KindKey::Singles,
            Kind::Doubles => KindKey::Doubles,
        }
    }
}

fn pair(a: AccountId, b: AccountId) -> (AccountId, AccountId) {
    if a < b { (a, b) } else { (b, a) }
}

fn phase_of(e: &Event) -> u8 {
    use Body::*;
    match e.body() {
        AccountCreated { .. }
        | ProfileUpdated { .. }
        | DeviceAdded { .. }
        | DeviceRevoked { .. } => 0,
        FriendRequested { .. }
        | FriendAccepted { .. }
        | FriendDeclined { .. }
        | Unfriended { .. } => 1,
        MatchCreated { .. } => 2,
        InviteAccepted { .. } | InviteDeclined { .. } => 3,
        TeamsSet { .. } => 4,
        MatchStarted { .. } => 5,
        MatchFinished { .. } | MatchCancelled { .. } => 6,
        ResultRevised { .. } | ResultConfirmed { .. } | ResultDisputed { .. } => 7,
        _ => 8,
    }
}

/// Trong pha kết quả: xử lý theo phiên bản kết quả (sửa kết quả r trước, rồi các xác nhận
/// cho phiên bản r) — không phụ thuộc đồng hồ các máy có lệch nhau.
fn sub_order(e: &Event) -> u32 {
    match e.body() {
        Body::ResultRevised { rev, .. } => rev * 2,
        Body::ResultConfirmed { result_rev, .. } | Body::ResultDisputed { result_rev, .. } => {
            result_rev * 2 + 1
        }
        _ => 0,
    }
}

impl State {
    /// Tính trạng thái từ tập sự kiện bất kỳ thứ tự. Sự kiện sai chữ ký/không có quyền bị bỏ.
    pub fn build<'a>(events: impl IntoIterator<Item = &'a Event>) -> State {
        let mut evs: Vec<&Event> = events.into_iter().collect();
        evs.sort_by(|a, b| {
            (phase_of(a), sub_order(a), a.data.time_ms, &a.id).cmp(&(
                phase_of(b),
                sub_order(b),
                b.data.time_ms,
                &b.id,
            ))
        });
        evs.dedup_by(|a, b| a.id == b.id);
        let mut s = State::default();
        // Pha 0 cần làm 2 lượt: DeviceAdded (ký bằng khoá gốc) trước, rồi mọi thứ khác.
        for e in &evs {
            if !e.verify() {
                s.rejected += 1;
                continue;
            }
            if phase_of(e) == 0 && e.data.signer == e.data.author {
                s.apply_account(e);
            }
        }
        for e in &evs {
            if !e.verify() || (phase_of(e) == 0 && e.data.signer == e.data.author) {
                continue;
            }
            if !s.authorized(e) {
                s.rejected += 1;
                continue;
            }
            if !s.apply(e) {
                s.rejected += 1;
            }
        }
        s.settle_all();
        s
    }

    /// Khoá ký có được đại diện tài khoản tại thời điểm ký không.
    fn authorized(&self, e: &Event) -> bool {
        let d = &e.data;
        if d.signer == d.author {
            return true;
        }
        match self
            .accounts
            .get(&d.author)
            .and_then(|a| a.devices.get(&d.signer))
        {
            Some(dev) => dev.revoked_at.is_none_or(|t| d.time_ms < t),
            None => false,
        }
    }

    fn account_mut(&mut self, id: AccountId) -> &mut Account {
        self.accounts.entry(id).or_insert_with(|| Account {
            id,
            name: format!("Người chơi {}", &id.to_hex()[..4]),
            avatar: "🏸".into(),
            devices: BTreeMap::new(),
            profile_time: (0, String::new()),
            card: Card::default(),
            card_time: (0, String::new()),
        })
    }

    fn set_profile(&mut self, e: &Event, name: &str, avatar: &str, card: Option<&Card>) {
        let key = (e.data.time_ms, e.id.clone());
        let a = self.account_mut(e.author());
        if key > a.profile_time {
            a.name = clean_name(name);
            a.avatar = avatar.chars().take(4).collect();
            a.profile_time = key.clone();
        }
        if let Some(c) = card.filter(|_| key > a.card_time) {
            let cut = |s: &str, n: usize| s.trim().chars().take(n).collect::<String>();
            a.card = Card {
                banner: cut(&c.banner, 24),
                motto: cut(&c.motto, 60),
                hand: cut(&c.hand, 24),
                style: cut(&c.style, 24),
                skills: c.skills.map(|v| v.map(|x| x.clamp(1, 99))),
            };
            a.card_time = key;
        }
    }

    fn apply_account(&mut self, e: &Event) {
        match e.body() {
            Body::AccountCreated { name, avatar } => self.set_profile(e, name, avatar, None),
            Body::ProfileUpdated { name, avatar, card } => self.set_profile(e, name, avatar, card.as_ref()),
            Body::DeviceAdded { device, label } => {
                self.account_mut(e.author())
                    .devices
                    .entry(*device)
                    .or_insert(DeviceInfo {
                        label: label.clone(),
                        revoked_at: None,
                    });
            }
            Body::DeviceRevoked { device } => {
                let t = e.data.time_ms;
                let a = self.account_mut(e.author());
                let d = a.devices.entry(*device).or_insert(DeviceInfo {
                    label: "?".into(),
                    revoked_at: None,
                });
                d.revoked_at = Some(d.revoked_at.map_or(t, |x| x.min(t)));
            }
            _ => {}
        }
    }

    fn apply(&mut self, e: &Event) -> bool {
        let me = e.author();
        let t = e.data.time_ms;
        use Body::*;
        match e.body() {
            ProfileUpdated { name, avatar, card } => {
                self.set_profile(e, name, avatar, card.as_ref());
                true
            }
            AccountCreated { .. } | DeviceAdded { .. } | DeviceRevoked { .. } => false, // chỉ khoá gốc
            FriendRequested { to } => {
                if *to == me {
                    return false;
                }
                let v = self.requests.entry((me, *to)).or_insert(0);
                *v = (*v).max(t);
                true
            }
            FriendAccepted { from } => {
                if *from == me {
                    return false;
                }
                let v = self.accepts.entry((me, *from)).or_insert(0);
                *v = (*v).max(t);
                true
            }
            FriendDeclined { from } => {
                let v = self.declines.entry((me, *from)).or_insert(0);
                *v = (*v).max(t);
                true
            }
            Unfriended { other } => {
                let v = self.unfriends.entry(pair(me, *other)).or_insert(0);
                *v = (*v).max(t);
                true
            }
            MatchCreated {
                match_id,
                kind,
                ranked,
                mode,
                format,
                invited,
                owner_plays,
            } => {
                if self.matches.contains_key(match_id) || format.kind != *kind {
                    return false;
                }
                let mut uniq: BTreeSet<AccountId> = invited.iter().copied().collect();
                if uniq.len() != invited.len() || uniq.contains(&me) {
                    return false;
                }
                if *owner_plays {
                    uniq.insert(me);
                }
                if uniq.len() != Match::required_players(*kind) {
                    return false;
                }
                self.matches.insert(
                    match_id.clone(),
                    Match {
                        id: match_id.clone(),
                        owner: me,
                        created_ms: t,
                        kind: *kind,
                        ranked: *ranked,
                        mode: *mode,
                        format: *format,
                        invited: invited.clone(),
                        owner_plays: *owner_plays,
                        accepted: BTreeSet::new(),
                        declined: BTreeSet::new(),
                        teams: None,
                        started: false,
                        cancelled: false,
                        result: None,
                        result_rev: 0,
                        confirmations: BTreeMap::new(),
                        disputes: BTreeMap::new(),
                        video: None,
                        analysis: None,
                        photos: Vec::new(),
                        note: String::new(),
                        reactions: BTreeMap::new(),
                        comments: Vec::new(),
                        elo: BTreeMap::new(),
                        stale: BTreeSet::new(),
                        phase: Phase::Lobby,
                    },
                );
                true
            }
            other => {
                let Some(mid) = other.match_id() else {
                    return false;
                };
                let Some(m) = self.matches.get_mut(mid) else {
                    return false;
                };
                apply_match(m, e)
            }
        }
    }

    pub fn friend_status(&self, me: &AccountId, other: &AccountId) -> FriendStatus {
        if me == other {
            return FriendStatus::None;
        }
        let unf = self.unfriends.get(&pair(*me, *other)).copied().unwrap_or(0);
        // Chấp nhận chỉ có hiệu lực khi bên kia thật sự đã gửi lời mời (kiểm tra ở đây, không phải
        // lúc nhận sự kiện, để không phụ thuộc thứ tự/đồng hồ).
        let acc = |x: &AccountId, y: &AccountId| {
            self.accepts.get(&(*x, *y)).copied().filter(|&t| t > unf && self.requests.contains_key(&(*y, *x)))
        };
        if acc(me, other).is_some() || acc(other, me).is_some() {
            return FriendStatus::Friends;
        }
        let pending = |from: &AccountId, to: &AccountId| {
            self.requests.get(&(*from, *to)).is_some_and(|&t| {
                t > unf && self.declines.get(&(*to, *from)).is_none_or(|&d| d < t)
            })
        };
        if pending(me, other) {
            FriendStatus::Outgoing
        } else if pending(other, me) {
            FriendStatus::Incoming
        } else {
            FriendStatus::None
        }
    }

    pub fn are_friends(&self, a: &AccountId, b: &AccountId) -> bool {
        self.friend_status(a, b) == FriendStatus::Friends
    }

    pub fn friends_of(&self, me: &AccountId) -> Vec<AccountId> {
        self.accounts
            .keys()
            .filter(|o| self.are_friends(me, o))
            .copied()
            .collect()
    }

    pub fn incoming_requests(&self, me: &AccountId) -> Vec<AccountId> {
        let mut v: Vec<AccountId> = self
            .requests
            .keys()
            .filter(|(_, to)| to == me)
            .map(|(from, _)| *from)
            .filter(|f| self.friend_status(me, f) == FriendStatus::Incoming)
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// Người chơi trong trận + trọng tài + bạn bè của bất kỳ ai trong số đó (LOCAL_FIRST 10.5).
    pub fn can_view(&self, viewer: &AccountId, mid: &MatchId) -> bool {
        let Some(m) = self.matches.get(mid) else {
            return false;
        };
        let mut people = m.invited.clone();
        people.push(m.owner);
        people.contains(viewer) || people.iter().any(|p| self.are_friends(viewer, p))
    }

    pub fn name(&self, id: &AccountId) -> String {
        self.accounts
            .get(id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| format!("Người chơi {}", &id.to_hex()[..4]))
    }

    pub fn display(&self, id: &AccountId) -> String {
        crate::identity::display_name(&self.name(id), id)
    }

    pub fn avatar(&self, id: &AccountId) -> String {
        self.accounts
            .get(id)
            .map(|a| a.avatar.clone())
            .unwrap_or_else(|| "🏸".into())
    }

    /// Đầu chuỗi ELO hiện tại (dùng khi xác nhận trận mới).
    pub fn head(&self, who: &AccountId, kind: Kind, rules: &Ruleset) -> Head<'_> {
        match self
            .ledgers
            .get(&(*who, kind.into()))
            .and_then(|l| l.last())
        {
            Some(l) => Head {
                last: Some(&l.match_id),
                rating: l.after,
                games: l.games_after,
            },
            None => Head {
                last: None,
                rating: rules.initial,
                games: 0,
            },
        }
    }

    pub fn ledger(&self, who: &AccountId, kind: Kind) -> &[Link] {
        self.ledgers
            .get(&(*who, kind.into()))
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Trận người xem được, mới nhất trước.
    pub fn feed(&self, viewer: &AccountId) -> Vec<&Match> {
        let mut v: Vec<&Match> = self
            .matches
            .values()
            .filter(|m| self.can_view(viewer, &m.id))
            .collect();
        v.sort_by(|a, b| (b.created_ms, &b.id).cmp(&(a.created_ms, &a.id)));
        v
    }

    /// Lời mời vào trận đang chờ mình trả lời.
    pub fn pending_invites(&self, me: &AccountId) -> Vec<&Match> {
        self.matches
            .values()
            .filter(|m| {
                !m.cancelled
                    && !m.started
                    && m.invited.contains(me)
                    && !m.accepted.contains(me)
                    && !m.declined.contains(me)
            })
            .collect()
    }

    /// Bảng xếp hạng bạn bè (gồm mình) theo loại trận.
    pub fn leaderboard(
        &self,
        me: &AccountId,
        kind: Kind,
        rules: &Ruleset,
    ) -> Vec<(AccountId, i32, u32)> {
        let mut people: BTreeSet<AccountId> = self.friends_of(me).into_iter().collect();
        people.insert(*me);
        let mut v: Vec<(AccountId, i32, u32)> = people
            .into_iter()
            .map(|p| {
                let h = self.head(&p, kind, rules);
                (p, h.rating, h.games)
            })
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        v
    }

    /// Tính ELO cho mọi trận đủ điều kiện, lặp tới khi không còn trận nào tính thêm được.
    /// Trong số các trận sẵn sàng, trận có id nhỏ nhất được tính trước → tất định.
    fn settle_all(&mut self) {
        let rules = Ruleset::v1();
        loop {
            let mut ready: Option<MatchId> = None;
            for m in self.matches.values() {
                if m.phase != Phase::WaitingConfirm || !m.ranked || !m.elo.is_empty() {
                    continue;
                }
                if m.missing_confirmations().is_empty() && self.chain_ok(m, &rules).0.is_empty() {
                    ready = Some(m.id.clone());
                    break; // BTreeMap duyệt theo id tăng dần
                }
            }
            let Some(mid) = ready else { break };
            let m = &self.matches[&mid];
            let teams = m.teams.clone().expect("trận có kết quả luôn có đội");
            let winner = m.result.as_ref().expect("có kết quả").winner;
            let picked = self.chain_ok(m, &rules).1;
            let entry = |p: &AccountId| {
                let c = &picked[p];
                Entry {
                    rating: c.rating,
                    games: c.games,
                }
            };
            let ea: Vec<Entry> = teams.a.iter().map(entry).collect();
            let eb: Vec<Entry> = teams.b.iter().map(entry).collect();
            let (ca, cb) = rating::settle(&rules, &ea, &eb, winner == Team::A);
            let kind = m.kind;
            let mut links = BTreeMap::new();
            for (p, c) in teams.a.iter().zip(ca).chain(teams.b.iter().zip(cb)) {
                let games_after = picked[p].games + 1;
                let link = Link {
                    match_id: mid.clone(),
                    before: c.before,
                    after: c.after,
                    delta: c.delta,
                    games_after,
                };
                self.ledgers
                    .entry((*p, kind.into()))
                    .or_default()
                    .push(link.clone());
                links.insert(*p, link);
            }
            let m = self.matches.get_mut(&mid).expect("có");
            m.elo = links;
            m.phase = Phase::Settled;
        }
        // Đánh dấu lời xác nhận lệch chuỗi cho các trận còn chờ.
        let mut stale_marks = Vec::new();
        for m in self.matches.values() {
            if m.phase == Phase::WaitingConfirm && m.ranked {
                stale_marks.push((m.id.clone(), self.chain_ok(m, &rules).0));
            }
        }
        for (mid, st) in stale_marks {
            self.matches.get_mut(&mid).expect("có").stale = st;
        }
    }

    /// Với mỗi người chơi, tìm một lời xác nhận khớp đầu chuỗi ELO mình biết.
    /// Trả về (người không có lời nào khớp, lời được chọn của từng người).
    /// Nếu `based_on` là trận mình không biết (không xem được) thì tin lời xác nhận có chữ ký.
    fn chain_ok(
        &self,
        m: &Match,
        rules: &Ruleset,
    ) -> (BTreeSet<AccountId>, BTreeMap<AccountId, Confirmation>) {
        let mut bad = BTreeSet::new();
        let mut picked = BTreeMap::new();
        for (p, list) in &m.confirmations {
            let h = self.head(p, m.kind, rules);
            let known = |id: &MatchId| self.matches.contains_key(id);
            let ok = |c: &Confirmation| {
                c.ruleset == rules.version
                    && match (&c.based_on, h.last) {
                        (None, None) => c.rating == rules.initial && c.games == 0,
                        (Some(b), Some(last)) if b == last => {
                            c.rating == h.rating && c.games == h.games
                        }
                        (Some(b), _) if !known(b) => true,
                        _ => false,
                    }
            };
            // Ưu tiên lời mới nhất khớp chuỗi; thứ tự (giờ, giá trị) để tất định.
            let mut cands: Vec<&Confirmation> = list.iter().filter(|c| ok(c)).collect();
            cands.sort_by_key(|c| (c.time_ms, c.rating, c.games));
            match cands.last() {
                Some(c) => {
                    picked.insert(*p, (*c).clone());
                }
                None => {
                    bad.insert(*p);
                }
            }
        }
        (bad, picked)
    }
}

fn clean_name(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| !c.is_control() && *c != '#')
        .take(24)
        .collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        "Người chơi".into()
    } else {
        t
    }
}

fn recompute_phase(m: &mut Match) {
    m.phase = if m.cancelled {
        Phase::Cancelled
    } else if m.result.is_some() {
        if !m.disputes.is_empty() {
            Phase::Disputed
        } else if !m.ranked && m.missing_confirmations().is_empty() {
            Phase::Confirmed
        } else {
            Phase::WaitingConfirm
        }
    } else if m.started {
        Phase::Playing
    } else if !m.everyone_joined() {
        Phase::Lobby
    } else if m.teams.is_none() {
        Phase::NeedTeams
    } else {
        Phase::Ready
    };
}

/// Tỷ số có hợp lệ theo thể thức không (ván kết thúc đúng luật, đúng số ván, đúng bên thắng).
pub fn valid_result(f: &Format, r: &MatchResult) -> bool {
    let f = *f;
    let (mut ga, mut gb) = (0u8, 0u8);
    if r.games.is_empty() || r.games.len() > f.max_games() as usize {
        return false;
    }
    for (i, &(a, b)) in r.games.iter().enumerate() {
        let (w, l) = if a > b { (a, b) } else { (b, a) };
        let ok = w == f.cap && l == f.cap - 1
            || (w >= f.points_to_win
                && w <= f.cap
                && w - l >= 2
                && (w == f.points_to_win || w - l == 2));
        if !ok {
            return false;
        }
        if a > b {
            ga += 1
        } else {
            gb += 1
        }
        let done = ga == f.games_to_win || gb == f.games_to_win;
        if done != (i == r.games.len() - 1) {
            return false;
        }
    }
    let w = if ga > gb { Team::A } else { Team::B };
    w == r.winner
}

fn apply_match(m: &mut Match, e: &Event) -> bool {
    let me = e.author();
    let t = e.data.time_ms;
    let is_owner = me == m.owner;
    let is_player = m.players().contains(&me);
    let frozen = m.result_frozen();
    use Body::*;
    let ok = match e.body() {
        InviteAccepted { .. } if m.invited.contains(&me) && !m.started && !m.cancelled => {
            m.declined.remove(&me);
            m.accepted.insert(me)
        }
        InviteDeclined { .. } if m.invited.contains(&me) && !m.started && !m.cancelled => {
            m.accepted.remove(&me);
            m.declined.insert(me)
        }
        TeamsSet {
            team_a,
            team_b,
            first_server,
            server_player,
            receiver_player,
            ..
        } if is_owner && !m.started && !m.cancelled => {
            let n = Match::required_players(m.kind) / 2;
            let mut all: Vec<AccountId> = team_a.iter().chain(team_b).copied().collect();
            all.sort();
            let mut players = m.players();
            players.sort();
            let maxp = (n - 1) as u8;
            if team_a.len() == n
                && team_b.len() == n
                && all == players
                && *server_player <= maxp
                && *receiver_player <= maxp
            {
                m.teams = Some(Teams {
                    a: team_a.clone(),
                    b: team_b.clone(),
                    first_server: *first_server,
                    server_player: *server_player,
                    receiver_player: *receiver_player,
                });
                true
            } else {
                false
            }
        }
        MatchStarted { .. }
            if is_owner && m.everyone_joined() && m.teams.is_some() && !m.cancelled =>
        {
            m.started = true;
            true
        }
        MatchFinished { result, .. }
            if is_owner && m.started && m.result.is_none() && !m.cancelled =>
        {
            if valid_result(&m.format, result) {
                m.result = Some(result.clone());
                true
            } else {
                false
            }
        }
        MatchCancelled { .. } if is_owner && !frozen => {
            m.cancelled = true;
            true
        }
        ResultRevised { result, rev, .. }
            if is_owner
                && m.result.is_some()
                && *rev == m.result_rev + 1
                && !frozen
                && !m.cancelled =>
        {
            if valid_result(&m.format, result) {
                m.result = Some(result.clone());
                m.result_rev += 1;
                m.confirmations.clear();
                m.disputes.clear();
                true
            } else {
                false
            }
        }
        ResultConfirmed {
            result_rev,
            based_on,
            rating,
            games,
            ruleset,
            ..
        } if is_player && m.result.is_some() && *result_rev == m.result_rev && !m.cancelled => {
            m.disputes.remove(&me);
            m.confirmations.entry(me).or_default().push(Confirmation {
                based_on: based_on.clone(),
                rating: *rating,
                games: *games,
                ruleset: *ruleset,
                time_ms: t,
            });
            true
        }
        ResultDisputed {
            result_rev, reason, ..
        } if is_player
            && m.result.is_some()
            && *result_rev == m.result_rev
            && !frozen
            && !m.cancelled =>
        {
            m.confirmations.remove(&me);
            m.disputes.insert(me, reason.chars().take(200).collect());
            true
        }
        VideoAttached {
            hash,
            duration_s,
            source,
            ..
        } if is_owner => {
            m.video = Some(VideoInfo {
                hash: hash.clone(),
                duration_s: *duration_s,
                source: source.clone(),
            });
            true
        }
        AnalysisCompleted { summary, .. } if is_owner => {
            m.analysis = Some(summary.clone());
            true
        }
        PhotosPublished { photos, .. } if is_owner => {
            for p in photos {
                if !m.photos.iter().any(|x| x.hash == p.hash) {
                    m.photos.push(p.clone());
                }
            }
            true
        }
        MediaDeleted { media, .. } if is_owner => {
            match media {
                MediaRef::Video => m.video = None,
                MediaRef::Photo(h) => m.photos.retain(|p| &p.hash != h),
            }
            true
        }
        MatchNoteEdited { note, .. } if is_owner => {
            m.note = note.chars().take(1000).collect();
            true
        }
        // Cảm xúc/bình luận: không kiểm tra quan hệ bạn bè ở đây vì máy nhận có thể không biết
        // bạn bè của người khác. ID trận (128 bit ngẫu nhiên) chỉ người xem được mới biết, và máy
        // chỉ chuyển tiếp cho người có quyền xem.
        ReactionSet { emoji, .. } => {
            match emoji {
                Some(x) => m.reactions.insert(me, x.chars().take(4).collect()),
                None => m.reactions.remove(&me),
            };
            true
        }
        CommentAdded { text, .. } if !text.trim().is_empty() => {
            m.comments.push(Comment {
                author: me,
                text: text.chars().take(500).collect(),
                time_ms: t,
            });
            true
        }
        _ => false,
    };
    if ok {
        recompute_phase(m);
    }
    ok
}
