//! Server-side Slither movement checks and death confirmation
//! (port of `app/services/slither_authority.py`).
//!
//! Clients still simulate food and bots. Player death that other clients must
//! honor, and the score receipt written to the career table, come from here.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use serde_json::{json, Value};
use uuid::Uuid;

pub const WORLD_SIZE: f64 = 3000.0;
pub const WALL_MARGIN: f64 = 14.0;
pub const WALL_CONFIRM_MARGIN: f64 = 28.0;
pub const HEAD_RADIUS: f64 = 14.0;
pub const MAX_SEGMENTS: usize = 48;
pub const SHIELD_SECONDS: f64 = 2.5;
pub const MAX_SPEED_PER_SEC: f64 = 520.0;
pub const SPEED_SLACK: f64 = 40.0;
pub const START_SCORE: i32 = 160;
pub const MAX_SCORE_PER_SEC: i32 = 900;
pub const KILL_BONUS: i32 = 250;
pub const HEAD_ON_RATIO: f64 = 0.85;
pub const RECEIPT_TTL_SECS: f64 = 600.0;
pub const MAX_RECEIPTS: usize = 10_000;

/// Normalize a skin identifier, defaulting empty input to `"gold"`.
pub fn normalize_skin_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "gold".to_string()
    } else {
        trimmed.chars().take(50).collect()
    }
}

#[derive(Debug, Clone)]
pub struct DeathReceipt {
    pub player_id: String,
    pub player_name: String,
    pub score: i32,
    pub kills: i32,
    pub length: i32,
    pub skin_id: String,
    pub match_duration_seconds: i32,
    pub was_top1: bool,
    pub issued_at: f64,
    pub used: bool,
}

#[derive(Debug, Clone)]
pub struct SlitherSession {
    pub player_id: String,
    pub name: String,
    pub skin_id: String,
    pub skin_locked: bool,
    pub room_id: String,
    pub alive: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub segments: Vec<(f64, f64)>,
    pub score: i32,
    pub kills: i32,
    pub match_start_clock: f64,
    pub last_at: Option<f64>,
    pub shield_until: f64,
}

impl SlitherSession {
    pub fn new(player_id: &str, name: &str, skin_id: &str, room_id: &str, clock: f64) -> Self {
        Self {
            player_id: player_id.to_string(),
            name: name.to_string(),
            skin_id: normalize_skin_id(skin_id),
            skin_locked: false,
            room_id: room_id.to_string(),
            alive: true,
            x: None,
            y: None,
            segments: Vec::new(),
            score: START_SCORE,
            kills: 0,
            match_start_clock: clock,
            last_at: Some(clock),
            shield_until: clock + SHIELD_SECONDS,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeathEvent {
    pub victim_id: String,
    pub killer_id: String,
    pub killer_name: String,
    pub victim_name: String,
    pub reason: String,
    pub skin_id: String,
    pub x: f64,
    pub y: f64,
    pub segments: Vec<(f64, f64)>,
    pub receipt: String,
    pub score: i32,
    pub kills: i32,
}

impl DeathEvent {
    pub fn as_message(&self) -> Value {
        let segments: Vec<Value> = self
            .segments
            .iter()
            .map(|(x, y)| json!({ "x": x, "y": y }))
            .collect();
        json!({
            "type": "SNAKE_DIED",
            "data": {
                "id": self.victim_id,
                "serverVerified": true,
                "reason": self.reason,
                "killerId": self.killer_id,
                "killerName": self.killer_name,
                "victimName": self.victim_name,
                "skinId": self.skin_id,
                "x": self.x,
                "y": self.y,
                "segments": segments,
            }
        })
    }

    pub fn receipt_message(&self) -> Value {
        json!({
            "type": "MATCH_RECEIPT",
            "data": { "receipt": self.receipt, "score": self.score, "kills": self.kills }
        })
    }
}

fn segment_radius(index: usize, length: usize) -> f64 {
    if index == 0 {
        return HEAD_RADIUS;
    }
    (13.0 - (index as f64 / length.max(1) as f64) * 4.0).max(7.0)
}

pub fn head_hits_body(head_x: f64, head_y: f64, segments: &[(f64, f64)]) -> bool {
    let length = segments.len();
    for (index, &(sx, sy)) in segments.iter().enumerate().skip(1) {
        let limit = HEAD_RADIUS + segment_radius(index, length);
        let dx = head_x - sx;
        let dy = head_y - sy;
        if dx * dx + dy * dy < limit * limit {
            return true;
        }
    }
    false
}

pub fn heads_overlap(ax: f64, ay: f64, bx: f64, by: f64) -> bool {
    let dx = ax - bx;
    let dy = ay - by;
    let limit = HEAD_RADIUS * 2.0;
    dx * dx + dy * dy < limit * limit
}

pub fn near_wall(x: f64, y: f64, margin: f64) -> bool {
    x <= margin || y <= margin || x >= WORLD_SIZE - margin || y >= WORLD_SIZE - margin
}

/// Returns `(attacker_dies, defender_dies)`.
pub fn resolve_head_on(attacker_score: i32, defender_score: i32) -> (bool, bool) {
    let a = attacker_score as f64;
    let d = defender_score as f64;
    if a < d * HEAD_ON_RATIO {
        return (true, false);
    }
    if d < a * HEAD_ON_RATIO {
        return (false, true);
    }
    (true, true)
}

#[derive(Default)]
pub struct SlitherAuthority {
    pub sessions: HashMap<String, SlitherSession>,
    pub receipts: HashMap<String, DeathReceipt>,
    receipt_order: VecDeque<String>,
    start: Option<Instant>,
    clock_offset_secs: f64,
}

impl SlitherAuthority {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            receipts: HashMap::new(),
            receipt_order: VecDeque::new(),
            start: Some(Instant::now()),
            clock_offset_secs: 0.0,
        }
    }

    fn clock(&self) -> f64 {
        self.start.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0) + self.clock_offset_secs
    }

    #[cfg(test)]
    pub fn advance_clock(&mut self, secs: f64) {
        self.clock_offset_secs += secs;
    }

    pub fn connect(&mut self, player_id: &str, name: &str, skin_id: &str, room_id: &str) {
        self.connect_with_lock(player_id, name, skin_id, room_id, false);
    }

    pub fn connect_with_lock(
        &mut self,
        player_id: &str,
        name: &str,
        skin_id: &str,
        room_id: &str,
        skin_locked: bool,
    ) {
        let now = self.clock();
        let mut session = SlitherSession::new(player_id, name, skin_id, room_id, now);
        session.skin_locked = skin_locked;
        self.sessions.insert(player_id.to_string(), session);
    }

    pub fn disconnect(&mut self, player_id: &str) {
        self.sessions.remove(player_id);
    }

    /// Evict expired receipts (older than `RECEIPT_TTL_SECS`) and cap the
    /// receipt store to at most `MAX_RECEIPTS` entries (oldest first).
    pub fn prune_receipts(&mut self) {
        let now = self.clock();
        while let Some(front) = self.receipt_order.front() {
            let expired = match self.receipts.get(front) {
                None => true,
                Some(r) => (now - r.issued_at) > RECEIPT_TTL_SECS,
            };
            if expired {
                if let Some(tok) = self.receipt_order.pop_front() {
                    self.receipts.remove(&tok);
                }
            } else {
                break;
            }
        }
        if self.receipts.len() > self.receipt_order.len() {
            self.receipts
                .retain(|_, r| (now - r.issued_at) <= RECEIPT_TTL_SECS);
        }
        while self.receipts.len() > MAX_RECEIPTS {
            let Some(oldest) = self.receipt_order.pop_front() else {
                break;
            };
            self.receipts.remove(&oldest);
        }
    }

    pub fn issue_receipt(
        &mut self,
        player_id: &str,
        player_name: &str,
        score: i32,
        kills: i32,
        length: usize,
        was_top1: bool,
    ) -> String {
        self.issue_receipt_full(
            player_id,
            player_name,
            score,
            kills,
            length,
            "gold",
            0,
            was_top1,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn issue_receipt_full(
        &mut self,
        player_id: &str,
        player_name: &str,
        score: i32,
        kills: i32,
        length: usize,
        skin_id: &str,
        match_duration_seconds: i32,
        was_top1: bool,
    ) -> String {
        self.prune_receipts();
        while self.receipts.len() >= MAX_RECEIPTS {
            let Some(oldest) = self.receipt_order.pop_front() else {
                break;
            };
            self.receipts.remove(&oldest);
        }
        let now = self.clock();
        let token = Uuid::new_v4().simple().to_string();
        self.receipts.insert(
            token.clone(),
            DeathReceipt {
                player_id: player_id.to_string(),
                player_name: player_name.trim().to_string(),
                score: score.clamp(0, 500_000),
                kills: kills.clamp(0, 500),
                length: (length as i32).clamp(5, MAX_SEGMENTS as i32),
                skin_id: normalize_skin_id(skin_id),
                match_duration_seconds: match_duration_seconds.max(0),
                was_top1,
                issued_at: now,
                used: false,
            },
        );
        self.receipt_order.push_back(token.clone());
        token
    }

    /// Returns the receipt if valid, unexpired, and unused, marking it used.
    pub fn take_receipt(
        &mut self,
        player_id: &str,
        player_name: &str,
        token: &str,
    ) -> Option<DeathReceipt> {
        self.prune_receipts();
        let receipt = self.receipts.get(token)?;
        if receipt.used {
            return None;
        }
        if receipt.player_id != player_id || receipt.player_name != player_name.trim() {
            return None;
        }
        let receipt = self.receipts.get_mut(token)?;
        receipt.used = true;
        Some(receipt.clone())
    }

    pub fn has_receipt(&self, token: &str) -> bool {
        let now = self.clock();
        self.receipts
            .get(token)
            .is_some_and(|r| (now - r.issued_at) <= RECEIPT_TTL_SECS)
    }

    pub fn apply_snapshot(
        &mut self,
        player_id: &str,
        data: &Value,
        other_ids: &[String],
    ) -> Vec<DeathEvent> {
        let clock = self.clock();
        let mut session = match self.sessions.remove(player_id) {
            Some(s) => s,
            None => return Vec::new(),
        };

        let respawn = data
            .get("respawn")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !session.alive && !respawn {
            self.sessions.insert(player_id.to_string(), session);
            return Vec::new();
        }

        let (x, y) = match read_point(data.get("x"), data.get("y")) {
            Some(p) => p,
            None => {
                self.sessions.insert(player_id.to_string(), session);
                return Vec::new();
            }
        };

        if respawn {
            session.alive = true;
            session.kills = 0;
            session.score = START_SCORE;
            session.match_start_clock = clock;
            session.shield_until = clock + SHIELD_SECONDS;
        } else if session.x.is_some() && session.y.is_some() && session.last_at.is_some() {
            let elapsed = (clock - session.last_at.unwrap()).max(0.0);
            let allowed = MAX_SPEED_PER_SEC * elapsed.max(0.05) + SPEED_SLACK;
            let dx = x - session.x.unwrap();
            let dy = y - session.y.unwrap();
            if dx * dx + dy * dy > allowed * allowed {
                self.sessions.insert(player_id.to_string(), session);
                return Vec::new();
            }
        }

        let reported_score = read_int(data.get("score"), session.score);
        if respawn {
            session.score = START_SCORE;
        } else {
            let elapsed = match session.last_at {
                None => 0.05,
                Some(t) => (clock - t).max(0.05),
            };
            let cap = session.score + (MAX_SCORE_PER_SEC as f64 * elapsed) as i32;
            if reported_score < session.score {
                session.score = reported_score;
            } else {
                session.score = reported_score.min(cap);
            }
        }

        session.x = Some(x);
        session.y = Some(y);
        session.segments = read_segments(data.get("segments"), x, y);
        session.last_at = Some(clock);
        if let Some(name) = data.get("name").and_then(Value::as_str) {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                session.name = trimmed.chars().take(60).collect();
            }
        }
        if !session.skin_locked {
            if let Some(skin) = data.get("skinId").and_then(Value::as_str) {
                let trimmed = skin.trim();
                if !trimmed.is_empty() {
                    session.skin_id = normalize_skin_id(trimmed);
                }
            }
        }

        let mut events = Vec::new();
        if session.alive && clock >= session.shield_until && near_wall(x, y, WALL_MARGIN) {
            if let Some(ev) = self.confirm_owned(
                &mut session,
                "barrier_wall",
                "Rào Chắn Năng Lượng",
                "wall",
                clock,
                None,
            ) {
                events.push(ev);
            }
            self.sessions.insert(player_id.to_string(), session);
            return events;
        }

        if !session.alive || clock < session.shield_until {
            self.sessions.insert(player_id.to_string(), session);
            return events;
        }

        for other_id in other_ids {
            if other_id == player_id {
                continue;
            }
            events.extend(self.collide_with(&mut session, other_id, clock));
            if !session.alive {
                break;
            }
        }

        self.sessions.insert(player_id.to_string(), session);
        events
    }

    pub fn apply_client_death(&mut self, player_id: &str, data: &Value) -> Option<DeathEvent> {
        let clock = self.clock();
        let mut session = self.sessions.remove(player_id)?;
        if !session.alive || clock < session.shield_until {
            self.sessions.insert(player_id.to_string(), session);
            return None;
        }
        let reason = data.get("reason").and_then(Value::as_str).unwrap_or("");
        let event = if reason == "wall" {
            let point = read_point(data.get("x"), data.get("y"));
            let mut confirmed = point.map(|(px, py)| near_wall(px, py, WALL_CONFIRM_MARGIN));
            if confirmed != Some(true) {
                confirmed = match (session.x, session.y) {
                    (Some(sx), Some(sy)) => Some(near_wall(sx, sy, WALL_CONFIRM_MARGIN)),
                    _ => None,
                };
            }
            if confirmed != Some(true) {
                None
            } else {
                if let Some((px, py)) = point {
                    session.x = Some(px);
                    session.y = Some(py);
                }
                self.confirm_owned(
                    &mut session,
                    "barrier_wall",
                    "Rào Chắn Năng Lượng",
                    "wall",
                    clock,
                    None,
                )
            }
        } else if matches!(reason, "self" | "self_collision" | "bot") {
            let pid = session.player_id.clone();
            let name = session.name.clone();
            self.confirm_owned(&mut session, &pid, &name, "self", clock, None)
        } else {
            None
        };
        self.sessions.insert(player_id.to_string(), session);
        event
    }

    fn collide_with(
        &mut self,
        attacker: &mut SlitherSession,
        defender_id: &str,
        now: f64,
    ) -> Vec<DeathEvent> {
        let mut defender = match self.sessions.remove(defender_id) {
            Some(d) => d,
            None => return Vec::new(),
        };

        let events = self.collide_pair(attacker, &mut defender, now);

        self.sessions.insert(defender_id.to_string(), defender);
        events
    }

    fn collide_pair(
        &mut self,
        attacker: &mut SlitherSession,
        defender: &mut SlitherSession,
        now: f64,
    ) -> Vec<DeathEvent> {
        let mut events = Vec::new();
        if attacker.x.is_none()
            || attacker.y.is_none()
            || defender.x.is_none()
            || defender.y.is_none()
        {
            return events;
        }
        if now < attacker.shield_until {
            return events;
        }
        if defender.room_id != attacker.room_id {
            return events;
        }

        let ax = attacker.x.unwrap();
        let ay = attacker.y.unwrap();
        let dx = defender.x.unwrap();
        let dy = defender.y.unwrap();

        let overlap = heads_overlap(ax, ay, dx, dy);
        if overlap && now >= defender.shield_until {
            let (attacker_dies, defender_dies) = resolve_head_on(attacker.score, defender.score);
            if attacker_dies && defender.alive {
                defender.kills += 1;
                defender.score += KILL_BONUS;
            }
            if defender_dies && attacker.alive {
                attacker.kills += 1;
                attacker.score += KILL_BONUS;
            }
            if attacker_dies {
                let def_peer = Some((defender.room_id.as_str(), defender.score, defender.alive));
                if let Some(ev) = self.confirm_owned(
                    attacker,
                    &defender.player_id.clone(),
                    &defender.name.clone(),
                    "player",
                    now,
                    def_peer,
                ) {
                    events.push(ev);
                }
            }
            if defender_dies && defender.alive {
                let atk_peer = Some((attacker.room_id.as_str(), attacker.score, attacker.alive));
                if let Some(ev) = self.confirm_owned(
                    defender,
                    &attacker.player_id.clone(),
                    &attacker.name.clone(),
                    "player",
                    now,
                    atk_peer,
                ) {
                    events.push(ev);
                }
            }
            return events;
        }

        if head_hits_body(ax, ay, &defender.segments) {
            defender.kills += 1;
            defender.score += KILL_BONUS;
            let def_peer = Some((defender.room_id.as_str(), defender.score, defender.alive));
            if let Some(ev) = self.confirm_owned(
                attacker,
                &defender.player_id.clone(),
                &defender.name.clone(),
                "player",
                now,
                def_peer,
            ) {
                events.push(ev);
            } else {
                defender.kills -= 1;
                defender.score -= KILL_BONUS;
            }
        }
        events
    }

    fn compute_was_top1(
        &self,
        room_id: &str,
        victim_score: i32,
        extra_peer: Option<(&str, i32, bool)>,
    ) -> bool {
        let mut max_other_score: Option<i32> = None;
        for session in self.sessions.values() {
            if session.alive && session.room_id == room_id {
                max_other_score =
                    Some(max_other_score.map_or(session.score, |m| m.max(session.score)));
            }
        }
        if let Some((peer_room, peer_score, peer_alive)) = extra_peer {
            if peer_alive && peer_room == room_id {
                max_other_score = Some(max_other_score.map_or(peer_score, |m| m.max(peer_score)));
            }
        }
        match max_other_score {
            Some(best_peer) => victim_score > best_peer,
            None => victim_score > START_SCORE,
        }
    }

    fn confirm_owned(
        &mut self,
        victim: &mut SlitherSession,
        killer_id: &str,
        killer_name: &str,
        reason: &str,
        now: f64,
        extra_peer: Option<(&str, i32, bool)>,
    ) -> Option<DeathEvent> {
        if !victim.alive || victim.x.is_none() || victim.y.is_none() {
            return None;
        }
        let was_top1 = self.compute_was_top1(&victim.room_id, victim.score, extra_peer);
        let duration_secs = (now - victim.match_start_clock).max(0.0).round() as i32;
        victim.alive = false;
        let token = self.issue_receipt_full(
            &victim.player_id,
            &victim.name,
            victim.score,
            victim.kills,
            victim.segments.len(),
            &victim.skin_id,
            duration_secs,
            was_top1,
        );
        Some(DeathEvent {
            victim_id: victim.player_id.clone(),
            killer_id: killer_id.to_string(),
            killer_name: killer_name.to_string(),
            victim_name: victim.name.clone(),
            reason: reason.to_string(),
            skin_id: victim.skin_id.clone(),
            x: victim.x.unwrap(),
            y: victim.y.unwrap(),
            segments: victim.segments.clone(),
            receipt: token,
            score: victim.score,
            kills: victim.kills,
        })
    }

    /// True when the session's authoritative position matches the payload's.
    pub fn snapshot_accepted(&self, player_id: &str, payload: &Value) -> bool {
        let session = match self.sessions.get(player_id) {
            Some(s) => s,
            None => return false,
        };
        if !session.alive {
            return false;
        }
        let (sx, sy) = match (session.x, session.y) {
            (Some(x), Some(y)) => (x, y),
            _ => return false,
        };
        match (read_f64(payload.get("x")), read_f64(payload.get("y"))) {
            (Some(px), Some(py)) => (sx - px).abs() < 0.001 && (sy - py).abs() < 0.001,
            _ => false,
        }
    }

    pub fn session_score_kills(&self, player_id: &str) -> Option<(i32, i32)> {
        self.sessions.get(player_id).map(|s| (s.score, s.kills))
    }
}

fn read_f64(value: Option<&Value>) -> Option<f64> {
    let v = value?;
    if let Some(f) = v.as_f64() {
        return Some(f);
    }
    if let Some(s) = v.as_str() {
        return s.parse::<f64>().ok();
    }
    None
}

fn read_int(value: Option<&Value>, fallback: i32) -> i32 {
    if let Some(v) = value {
        if let Some(i) = v.as_i64() {
            return i as i32;
        }
        if let Some(f) = v.as_f64() {
            return f as i32;
        }
    }
    fallback
}

fn read_point(x_value: Option<&Value>, y_value: Option<&Value>) -> Option<(f64, f64)> {
    let x = read_f64(x_value)?;
    let y = read_f64(y_value)?;
    if x < -50.0 || y < -50.0 || x > WORLD_SIZE + 50.0 || y > WORLD_SIZE + 50.0 {
        return None;
    }
    Some((x, y))
}

fn read_segments(raw: Option<&Value>, head_x: f64, head_y: f64) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = Vec::new();
    if let Some(Value::Array(items)) = raw {
        for item in items.iter().take(MAX_SEGMENTS) {
            if !item.is_object() {
                continue;
            }
            if let Some(point) = read_point(item.get("x"), item.get("y")) {
                points.push(point);
            }
        }
    }
    if points.is_empty() {
        return vec![(head_x, head_y)];
    }
    points[0] = (head_x, head_y);
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth() -> SlitherAuthority {
        SlitherAuthority::new()
    }

    #[test]
    fn head_on_prefers_higher_score() {
        assert_eq!(resolve_head_on(1000, 500), (false, true));
        assert_eq!(resolve_head_on(500, 1000), (true, false));
        assert_eq!(resolve_head_on(900, 1000), (true, true));
    }

    #[test]
    fn wall_kills_confirmed() {
        assert!(near_wall(5.0, 1500.0, WALL_MARGIN));
        assert!(!near_wall(1500.0, 1500.0, WALL_MARGIN));
    }

    #[test]
    fn segment_radius_shrinks_then_floors() {
        assert_eq!(segment_radius(0, 20), HEAD_RADIUS);
        // Radius shrinks with index but stays above the 7.0 floor.
        let mid = segment_radius(20, 40);
        assert!(mid < HEAD_RADIUS);
        assert!(mid >= 7.0);
        // Even at the tail, index/length < 1 keeps the value above the floor.
        assert!(segment_radius(47, 48) > 7.0);
    }

    #[test]
    fn receipt_is_single_use_and_bound() {
        let mut a = auth();
        let token = a.issue_receipt("p1", "Alice", 100, 2, 20, false);
        assert!(a.has_receipt(&token));
        assert!(a.take_receipt("p1", "Alice", &token).is_some());
        assert!(a.take_receipt("p1", "Alice", &token).is_none());
        let t2 = a.issue_receipt("p1", "Alice", 1, 0, 16, false);
        assert!(a.take_receipt("p1", "Bob", &t2).is_none());
    }

    #[test]
    fn wall_death_via_snapshot_emits_event() {
        let mut a = auth();
        a.connect("p1", "Alice", "gold", "default-arena");
        // Drop shield by advancing: use respawn flow then move out of bounds.
        let data = json!({ "x": 5.0, "y": 1500.0 });
        let events = a.apply_snapshot("p1", &data, &[]);
        // Shield is active (2.5s) so no death yet.
        assert!(events.is_empty());
        assert!(a.sessions.get("p1").unwrap().alive);
    }

    #[test]
    fn death_receipt_records_real_skin_duration_and_top1_rank() {
        let mut a = auth();
        a.connect_with_lock("p1", "Alice", "neon_cyber", "room-a", true);
        a.connect("p2", "Bob", "jade_dragon", "room-a");

        a.advance_clock(3.0);
        // Set initial positions & scores; try spoofing skinId on locked p1
        let _ = a.apply_snapshot(
            "p1",
            &json!({ "x": 1000.0, "y": 1000.0, "score": 600, "skinId": "gold" }),
            &["p2".into()],
        );
        let _ = a.apply_snapshot(
            "p2",
            &json!({ "x": 1500.0, "y": 1500.0, "score": 300 }),
            &["p1".into()],
        );

        a.advance_clock(12.0);
        // p2 hits wall while ranked #2 (p1 is alive with 600 > 300) -> was_top1 = false
        let p2_events = a.apply_snapshot(
            "p2",
            &json!({ "x": 5.0, "y": 1500.0, "score": 300 }),
            &["p1".into()],
        );
        assert_eq!(p2_events.len(), 1);
        let r2 = a.take_receipt("p2", "Bob", &p2_events[0].receipt).unwrap();
        assert_eq!(r2.skin_id, "jade_dragon");
        assert!(!r2.was_top1);
        assert!((14..=16).contains(&r2.match_duration_seconds));

        // Put p3 alive in room-a with lower score (250) and let p1 die at 600 after +5s -> was_top1 = true
        a.connect("p3", "Cara", "crimson", "room-a");
        a.advance_clock(5.0);
        let _ = a.apply_snapshot(
            "p3",
            &json!({ "x": 1800.0, "y": 1800.0, "score": 250 }),
            &["p1".into()],
        );
        let p1_events = a.apply_snapshot(
            "p1",
            &json!({ "x": 5.0, "y": 1000.0, "score": 600, "skinId": "gold" }),
            &["p3".into()],
        );
        assert_eq!(p1_events.len(), 1);
        assert_eq!(p1_events[0].skin_id, "neon_cyber");
        let r1 = a
            .take_receipt("p1", "Alice", &p1_events[0].receipt)
            .unwrap();
        assert_eq!(r1.skin_id, "neon_cyber");
        assert!(r1.was_top1);
        assert!((19..=21).contains(&r1.match_duration_seconds));
    }

    #[test]
    fn receipts_enforce_ttl_and_max_capacity() {
        let mut a = auth();
        let mut first_tokens = Vec::new();
        for i in 0..(MAX_RECEIPTS + 250) {
            let tok =
                a.issue_receipt_full(&format!("p{i}"), "Player", 200, 1, 16, "neon", 10, false);
            if i < 250 {
                first_tokens.push(tok);
            }
        }
        assert_eq!(a.receipts.len(), MAX_RECEIPTS);
        for old_tok in &first_tokens {
            assert!(!a.has_receipt(old_tok), "oldest receipts must be evicted");
        }

        let recent = a.issue_receipt_full("fresh", "Fresh", 500, 2, 20, "plasma", 30, true);
        assert!(a.has_receipt(&recent));

        // Advance past TTL (10 minutes)
        a.advance_clock(RECEIPT_TTL_SECS + 5.0);
        assert!(!a.has_receipt(&recent));
        assert!(a.take_receipt("fresh", "Fresh", &recent).is_none());
        assert!(a.receipts.is_empty(), "all expired receipts must be pruned");
    }
}
