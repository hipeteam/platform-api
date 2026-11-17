//! Deterministic rank-tier progression (port of `calculate_rank` in
//! `app/routes/slither_arena.py`). Mirrors the frontend `getRankTier`.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct RankTier {
    pub title: String,
    pub tier: String,
    pub level: i32,
    pub color: String,
    pub exp: i64,
    pub next_exp: i64,
    pub progress: i64,
}

/// Compute rank tier from `highest_score` and `total_kills`.
pub fn calculate_rank(highest_score: i64, total_kills: i64) -> RankTier {
    let exp = highest_score + total_kills * 80;

    if exp >= 5000 {
        RankTier {
            title: "Huyền Thoại Vô Địch".into(),
            tier: "👑 Grandmaster".into(),
            level: 5,
            color: "#f59e0b".into(),
            exp,
            next_exp: 5000,
            progress: 100,
        }
    } else if exp >= 2500 {
        RankTier {
            title: "Bá Chủ Không Gian".into(),
            tier: "💎 Diamond".into(),
            level: 4,
            color: "#38bdf8".into(),
            exp,
            next_exp: 5000,
            progress: (((exp - 2500) as f64 / 2500.0) * 100.0) as i64,
        }
    } else if exp >= 1200 {
        RankTier {
            title: "Chúa Tể Đầm Lầy".into(),
            tier: "🥇 Gold".into(),
            level: 3,
            color: "#eab308".into(),
            exp,
            next_exp: 2500,
            progress: (((exp - 1200) as f64 / 1300.0) * 100.0) as i64,
        }
    } else if exp >= 500 {
        RankTier {
            title: "Chiến Xà Săn Mồi".into(),
            tier: "🥈 Silver".into(),
            level: 2,
            color: "#94a3b8".into(),
            exp,
            next_exp: 1200,
            progress: (((exp - 500) as f64 / 700.0) * 100.0) as i64,
        }
    } else {
        RankTier {
            title: "Tân Thủ Tập Bò".into(),
            tier: "🥉 Bronze".into(),
            level: 1,
            color: "#d97706".into(),
            exp,
            next_exp: 500,
            progress: ((exp as f64 / 500.0) * 100.0) as i64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bronze_at_zero() {
        let r = calculate_rank(0, 0);
        assert_eq!(r.level, 1);
        assert_eq!(r.tier, "🥉 Bronze");
        assert_eq!(r.progress, 0);
    }

    #[test]
    fn silver_at_500_exp() {
        let r = calculate_rank(500, 0);
        assert_eq!(r.level, 2);
        assert_eq!(r.exp, 500);
    }

    #[test]
    fn gold_at_1200_exp() {
        let r = calculate_rank(400, 10); // 400 + 800 = 1200
        assert_eq!(r.level, 3);
        assert_eq!(r.exp, 1200);
    }

    #[test]
    fn diamond_at_2500_exp() {
        let r = calculate_rank(900, 20); // 900 + 1600 = 2500
        assert_eq!(r.level, 4);
    }

    #[test]
    fn grandmaster_caps_progress() {
        let r = calculate_rank(5000, 0);
        assert_eq!(r.level, 5);
        assert_eq!(r.progress, 100);
        assert_eq!(r.next_exp, 5000);
    }

    #[test]
    fn progress_monotonic_in_tier() {
        let low = calculate_rank(600, 0);
        let high = calculate_rank(1000, 0);
        assert!(high.progress >= low.progress);
    }
}
