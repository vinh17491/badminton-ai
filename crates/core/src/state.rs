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
    /// Chờ chủ trận xếp đội.
    NeedTeams,
    /// Đã xếp đội, chưa bắt đầu.
    Ready,
    Playing,
    /// Bị báo sai ở bản app cũ (luật trước D23): không tính ELO tới khi chủ trận sửa kết quả.
    Disputed,
    /// Trận xếp hạng đã tính ELO.
    Settled,
    /// Trận giao hữu đã có kết quả.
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
    pub teams: Option<Teams>,
    pub started: bool,
    pub cancelled: bool,
    pub result: Option<MatchResult>,
    pub result_rev: u32,
    /// Giờ chủ trận lưu kết quả: thứ tự tính ELO.
    pub finished_ms: u64,
    pub disputes: BTreeMap<AccountId, String>,
    pub video: Option<VideoInfo>,
    pub analysis: Option<serde_json::Value>,
    pub photos: Vec<PhotoRef>,
    pub note: String,
    pub reactions: BTreeMap<AccountId, String>,
    pub comments: Vec<Comment>,
    /// Thay đổi ELO khi trận đã tính (theo người chơi).
    pub elo: BTreeMap<AccountId, Link>,
    pub phase: Phase,
}

/// Thời gian chủ trận được sửa kết quả sau khi lưu.
pub const FIX_MS: u64 = 24 * 3600 * 1000;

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
    /// Chủ trận còn sửa kết quả / huỷ trận được không: chưa có kết quả, đang bị báo sai, hoặc
    /// trong 24 giờ sau khi lưu. Sau đó tỷ số khoá.
    pub fn can_fix(&self, at_ms: u64) -> bool {
        self.result.is_none() || !self.disputes.is_empty() || at_ms <= self.finished_ms.saturating_add(FIX_MS)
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
        Body::ResultRevised { rev, .. } => rev.saturating_mul(2),
        Body::ResultConfirmed { result_rev, .. } | Body::ResultDisputed { result_rev, .. } => {
            result_rev.saturating_mul(2).saturating_add(1)
        }
        _ => 0,
    }
}

impl State {
    /// Tính trạng thái từ tập sự kiện bất kỳ thứ tự. Sự kiện sai chữ ký/không có quyền bị bỏ.
    pub fn build<'a>(events: impl IntoIterator<Item = &'a Event>) -> State {
        let mut bad = 0;
        let good: Vec<&Event> = events.into_iter().filter(|e| e.verify() || { bad += 1; false }).collect();
        let mut s = Self::build_stored(good);
        s.rejected += bad;
        s
    }

    /// Như `build` nhưng không kiểm lại chữ ký: chỉ dùng cho sự kiện lấy từ kho của máy này, vì kho chỉ
    /// nhận sự kiện đã kiểm (`Store::insert`). Lịch sử dài thì nhanh hơn nhiều lần.
    pub fn build_stored<'a>(events: impl IntoIterator<Item = &'a Event>) -> State {
        let mut evs: Vec<(u8, u32, &Event)> = events.into_iter().map(|e| (phase_of(e), sub_order(e), e)).collect();
        evs.sort_unstable_by(|(pa, sa, a), (pb, sb, b)| (pa, sa, a.data.time_ms, &a.id).cmp(&(pb, sb, b.data.time_ms, &b.id)));
        evs.dedup_by(|a, b| a.2.id == b.2.id);
        let mut s = State::default();
        // Pha 0 cần làm 2 lượt: DeviceAdded (ký bằng khoá gốc) trước, rồi mọi thứ khác.
        let by_root = |p: u8, e: &Event| p == 0 && e.data.signer == e.data.author;
        for &(p, _, e) in &evs {
            if by_root(p, e) {
                s.apply_account(e);
            }
        }
        let mut late: Vec<&Event> = Vec::new();
        for &(p, _, e) in &evs {
            if by_root(p, e) {
                continue;
            }
            if s.authorized(e) && s.apply(e) {
                continue;
            }
            s.rejected += 1;
            if matches!(e.body(), Body::MatchCancelled { .. }) {
                late.push(e);
            }
        }
        // Lời báo sai được xử lý sau lệnh xoá nên phải xét lại: trận còn treo vì bị báo sai thì chủ trận
        // xoá lúc nào cũng được. Trận đó chưa tính ELO nên không số nào đổi.
        for e in late {
            if !s.authorized(e) {
                continue;
            }
            let Some(m) = e.body().match_id().and_then(|id| s.matches.get_mut(id)) else { continue };
            if m.phase == Phase::Disputed && m.owner == e.author() {
                m.cancelled = true;
                recompute_phase(m);
                s.rejected -= 1;
            }
        }
        s.settle_all();
        s
    }

    /// Chỉ tài khoản và bạn bè, bỏ qua trận: đủ cho `are_friends`, `may_enlist` mà không phải tính ELO.
    pub fn build_friends<'a>(events: impl IntoIterator<Item = &'a Event>) -> State {
        Self::build_stored(events.into_iter().filter(|e| phase_of(e) <= 1))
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
                        teams: None,
                        started: false,
                        cancelled: false,
                        result: None,
                        result_rev: 0,
                        finished_ms: 0,
                        disputes: BTreeMap::new(),
                        video: None,
                        analysis: None,
                        photos: Vec::new(),
                        note: String::new(),
                        reactions: BTreeMap::new(),
                        comments: Vec::new(),
                        elo: BTreeMap::new(),
                        phase: Phase::NeedTeams,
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

    /// `player` có chịu để `owner` ghi tên mình vào trận tạo lúc `at` không: phải là bạn lúc đó.
    pub fn may_enlist(&self, owner: &AccountId, player: &AccountId, at: u64) -> bool {
        let once = |x: &AccountId, y: &AccountId| self.accepts.contains_key(&(*x, *y)) && self.requests.contains_key(&(*y, *x));
        owner == player
            || self.are_friends(owner, player)
            || (once(owner, player) || once(player, owner)) && self.unfriends.get(&pair(*owner, *player)).is_some_and(|&u| at < u)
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

    /// Tính ELO cho mọi trận xếp hạng đã có kết quả, theo thứ tự (giờ lưu, id). Trận của máy
    /// offline về muộn thì chen đúng chỗ, các trận sau tính lại: máy nào đủ dữ liệu cũng ra cùng số.
    fn settle_all(&mut self) {
        let rules = Ruleset::v1();
        let mut order: Vec<(u64, MatchId)> =
            self.matches.values().filter(|m| m.phase == Phase::Settled).map(|m| (m.finished_ms, m.id.clone())).collect();
        order.sort();
        for (_, mid) in order {
            let m = &self.matches[&mid];
            let teams = m.teams.clone().expect("trận có kết quả luôn có đội");
            let winner = m.result.as_ref().expect("có kết quả").winner;
            let kind = m.kind;
            let entry = |p: &AccountId| {
                let h = self.head(p, kind, &rules);
                Entry { rating: h.rating, games: h.games }
            };
            let ea: Vec<Entry> = teams.a.iter().map(entry).collect();
            let eb: Vec<Entry> = teams.b.iter().map(entry).collect();
            let (ca, cb) = rating::settle(&rules, &ea, &eb, winner == Team::A);
            let mut links = BTreeMap::new();
            for (p, c) in teams.a.iter().zip(ca).chain(teams.b.iter().zip(cb)) {
                let ledger = self.ledgers.entry((*p, kind.into())).or_default();
                let games_after = ledger.last().map_or(0, |l| l.games_after) + 1;
                let link = Link { match_id: mid.clone(), before: c.before, after: c.after, delta: c.delta, games_after };
                ledger.push(link.clone());
                links.insert(*p, link);
            }
            self.matches.get_mut(&mid).expect("có").elo = links;
        }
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
        } else if m.ranked {
            Phase::Settled
        } else {
            Phase::Confirmed
        }
    } else if m.started {
        Phase::Playing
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
        let ok = w == f.cap && l == f.cap.wrapping_sub(1)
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
    let open = m.can_fix(t);
    use Body::*;
    let ok = match e.body() {
        // Luật D23: một máy lo hết trận. Tham gia/xác nhận chỉ còn trong dữ liệu cũ, không ảnh hưởng gì.
        InviteAccepted { .. } | InviteDeclined { .. } | ResultConfirmed { .. } => is_player,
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
            if is_owner && m.teams.is_some() && !m.cancelled =>
        {
            m.started = true;
            true
        }
        MatchFinished { result, .. }
            if is_owner && m.started && m.result.is_none() && !m.cancelled =>
        {
            if valid_result(&m.format, result) {
                m.result = Some(result.clone());
                m.finished_ms = t;
                true
            } else {
                false
            }
        }
        MatchCancelled { .. } if is_owner && open => {
            m.cancelled = true;
            true
        }
        ResultRevised { result, rev, .. }
            if is_owner
                && m.result.is_some()
                && *rev == m.result_rev + 1
                && open
                && !m.cancelled =>
        {
            if valid_result(&m.format, result) {
                m.result = Some(result.clone());
                m.result_rev += 1;
                m.disputes.clear();
                true
            } else {
                false
            }
        }
        ResultDisputed {
            result_rev, reason, ..
        } if is_player
            && m.result.is_some()
            && *result_rev == m.result_rev
            && !m.cancelled =>
        {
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
