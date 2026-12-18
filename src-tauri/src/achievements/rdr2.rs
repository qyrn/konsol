use super::rdr2_catalog::ACHIEVEMENTS;
use super::{Achievement, AchievementList};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub const PROGRESS_FILE: &str = "rdr2-100-progress.json";
const FULL_COMPLETION: f64 = 100.0;

pub enum Rule {
    Goal(&'static str),
    Mission(&'static str),
    FullCompletion,
    StatAtLeast(&'static str, i64),
    Untracked,
}

pub struct Rdr2Achievement {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub rule: Rule,
}

fn goal_complete(report: &Value, name: &str) -> Option<bool> {
    report
        .get("achievementGoals")?
        .as_array()?
        .iter()
        .find(|goal| goal.get("name").and_then(Value::as_str) == Some(name))?
        .get("complete")?
        .as_bool()
}

fn mission_completed(report: &Value, code: &str) -> Option<bool> {
    report
        .get("missions")?
        .as_array()?
        .iter()
        .find(|mission| mission.get("code").and_then(Value::as_str) == Some(code))?
        .get("completed")?
        .as_bool()
}

fn unlock_state(report: &Value, rule: &Rule) -> Option<bool> {
    match rule {
        Rule::Goal(name) => goal_complete(report, name),
        Rule::Mission(code) => mission_completed(report, code),
        Rule::FullCompletion => report
            .get("totalProgress")?
            .as_f64()
            .map(|progress| progress >= FULL_COMPLETION),
        Rule::StatAtLeast(stat, minimum) => report
            .get("stats")?
            .get(stat)?
            .as_i64()
            .map(|value| value >= *minimum),
        Rule::Untracked => None,
    }
}

fn achievements_from(report: &Value) -> Vec<Achievement> {
    ACHIEVEMENTS
        .iter()
        .map(|entry| {
            let state = unlock_state(report, &entry.rule);
            Achievement {
                id: entry.id.to_string(),
                name: entry.name.to_string(),
                description: entry.description.to_string(),
                icon_url: None,
                unlocked: state == Some(true),
                untracked: state.is_none(),
                unlocked_at: None,
                rarity_tenths: None,
            }
        })
        .collect()
}

pub fn read(path: &Path) -> Option<AchievementList> {
    let report: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    Some(AchievementList {
        achievements: achievements_from(&report),
        total_known: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn find<'a>(achievements: &'a [Achievement], id: &str) -> &'a Achievement {
        achievements
            .iter()
            .find(|achievement| achievement.id == id)
            .expect("achievement in catalog")
    }

    #[test]
    fn reads_goals_missions_and_stats_from_the_mod_report() {
        let report = json!({
            "totalProgress": 67.06,
            "stats": { "/HORSES_REACHED_MAX_BOND": 1 },
            "achievementGoals": [
                { "name": "ACH_CHP1", "complete": true, "progress": 1 },
                { "name": "ACH_CHP2", "complete": false, "progress": 0 }
            ],
            "missions": [
                { "code": "WNT2", "completed": true },
                { "code": "FIN1", "completed": false }
            ]
        });
        let achievements = achievements_from(&report);
        assert_eq!(achievements.len(), 51);
        assert!(find(&achievements, "ACH_CHP1").unlocked);
        assert!(!find(&achievements, "ACH_CHP2").unlocked);
        assert!(!find(&achievements, "ACH_CHP2").untracked);
        assert!(find(&achievements, "just-a-scratch").unlocked);
        assert!(!find(&achievements, "redemption").unlocked);
        assert!(find(&achievements, "trusty-steed").unlocked);
        assert!(!find(&achievements, "best-in-the-west").unlocked);
        assert!(find(&achievements, "breakout").untracked);
    }

    #[test]
    fn goals_are_untracked_until_the_mod_reports_them() {
        let achievements = achievements_from(&json!({ "missions": [] }));
        assert!(find(&achievements, "ACH_CHP1").untracked);
        assert!(!find(&achievements, "ACH_CHP1").unlocked);
    }
}
