//! Recurring availability (study windows) and protected time (sleep, commute,
//! work, classes, gym, breaks), defined in local wall-clock time, plus one-off
//! date exceptions. Resolved to UTC intervals by the scheduling engine.

use crate::domain::clock::{new_id, Clock};
use crate::domain::time::{parse_date, parse_tz};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use rusqlite::params;
use serde::{Deserialize, Serialize};

pub const RULE_KINDS: [&str; 8] = ["study_window", "sleep", "commute", "work", "class", "gym", "break", "other_busy"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityRule {
    pub id: String,
    pub kind: String,
    pub label: String,
    /// Bit 0 = Monday … bit 6 = Sunday.
    pub weekdays: i64,
    pub start_minute: i64,
    /// Exclusive; `end_minute <= start_minute` means the window crosses midnight.
    pub end_minute: i64,
    pub timezone: String,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityRuleInput {
    pub kind: String,
    pub label: Option<String>,
    pub weekdays: i64,
    pub start_minute: i64,
    pub end_minute: i64,
    pub timezone: String,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityException {
    pub id: String,
    pub date: String,
    /// busy | available | day_off
    pub kind: String,
    pub start_minute: Option<i64>,
    pub end_minute: Option<i64>,
    pub label: String,
    pub timezone: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityExceptionInput {
    pub date: String,
    pub kind: String,
    pub start_minute: Option<i64>,
    pub end_minute: Option<i64>,
    pub label: Option<String>,
    pub timezone: String,
}

fn validate_rule(i: &AvailabilityRuleInput) -> AppResult<()> {
    if !RULE_KINDS.contains(&i.kind.as_str()) {
        return Err(AppError::invalid("Unknown availability type."));
    }
    if !(1..=127).contains(&i.weekdays) {
        return Err(AppError::invalid("Choose at least one weekday."));
    }
    if !(0..=1439).contains(&i.start_minute) || !(1..=1440).contains(&i.end_minute) || i.start_minute == i.end_minute {
        return Err(AppError::invalid("Choose a start and end time that differ."));
    }
    parse_tz(&i.timezone)?;
    for d in [&i.valid_from, &i.valid_until].into_iter().flatten() {
        parse_date(d)?;
    }
    if let (Some(a), Some(b)) = (&i.valid_from, &i.valid_until) {
        if b < a {
            return Err(AppError::invalid("The rule must end after it starts."));
        }
    }
    if i.label.as_deref().map(|l| l.chars().count() > 80).unwrap_or(false) {
        return Err(AppError::invalid("Labels must be at most 80 characters."));
    }
    Ok(())
}

pub fn list_rules(db: &Db) -> AppResult<Vec<AvailabilityRule>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT id, kind, label, weekdays, start_minute, end_minute, timezone, valid_from, valid_until
             FROM availability_rule WHERE archived_at IS NULL ORDER BY kind, start_minute, id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(AvailabilityRule {
                id: r.get(0)?,
                kind: r.get(1)?,
                label: r.get(2)?,
                weekdays: r.get(3)?,
                start_minute: r.get(4)?,
                end_minute: r.get(5)?,
                timezone: r.get(6)?,
                valid_from: r.get(7)?,
                valid_until: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

pub fn create_rule(db: &Db, clock: &dyn Clock, i: AvailabilityRuleInput) -> AppResult<String> {
    validate_rule(&i)?;
    let id = new_id();
    db.tx(|tx| {
        tx.execute(
            "INSERT INTO availability_rule(id, kind, label, weekdays, start_minute, end_minute, timezone, valid_from, valid_until, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![id, i.kind, i.label.unwrap_or_default().trim(), i.weekdays, i.start_minute, i.end_minute, i.timezone, i.valid_from, i.valid_until, clock.now_ms()],
        )?;
        crate::services::planning_revision::bump(tx, "availability changed")?;
        Ok(())
    })?;
    Ok(id)
}

pub fn update_rule(db: &Db, clock: &dyn Clock, id: &str, i: AvailabilityRuleInput) -> AppResult<()> {
    validate_rule(&i)?;
    db.tx(|tx| {
        let n = tx.execute(
            "UPDATE availability_rule SET kind = ?2, label = ?3, weekdays = ?4, start_minute = ?5, end_minute = ?6, timezone = ?7,
                    valid_from = ?8, valid_until = ?9, updated_at = ?10 WHERE id = ?1 AND archived_at IS NULL",
            params![id, i.kind, i.label.unwrap_or_default().trim(), i.weekdays, i.start_minute, i.end_minute, i.timezone, i.valid_from, i.valid_until, clock.now_ms()],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Availability rule"));
        }
        crate::services::planning_revision::bump(tx, "availability changed")?;
        Ok(())
    })
}

pub fn delete_rule(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let n = tx.execute("UPDATE availability_rule SET archived_at = ?2 WHERE id = ?1 AND archived_at IS NULL", params![id, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Availability rule"));
        }
        crate::services::planning_revision::bump(tx, "availability changed")?;
        Ok(())
    })
}

pub fn list_exceptions(db: &Db, from_date: &str) -> AppResult<Vec<AvailabilityException>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT id, date, kind, start_minute, end_minute, label, timezone FROM availability_exception WHERE date >= ?1 ORDER BY date, start_minute",
        )?;
        let rows = st.query_map([from_date], |r| {
            Ok(AvailabilityException {
                id: r.get(0)?,
                date: r.get(1)?,
                kind: r.get(2)?,
                start_minute: r.get(3)?,
                end_minute: r.get(4)?,
                label: r.get(5)?,
                timezone: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

pub fn create_exception(db: &Db, clock: &dyn Clock, i: AvailabilityExceptionInput) -> AppResult<String> {
    parse_date(&i.date)?;
    parse_tz(&i.timezone)?;
    if !matches!(i.kind.as_str(), "busy" | "available" | "day_off") {
        return Err(AppError::invalid("Unknown exception type."));
    }
    if i.kind != "day_off" {
        match (i.start_minute, i.end_minute) {
            (Some(s), Some(e)) if (0..=1439).contains(&s) && (1..=1440).contains(&e) && e > s => {}
            _ => return Err(AppError::invalid("Choose a start and end time on that day.")),
        }
    }
    let id = new_id();
    db.tx(|tx| {
        tx.execute(
            "INSERT INTO availability_exception(id, date, kind, start_minute, end_minute, label, timezone, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, i.date, i.kind, i.start_minute, i.end_minute, i.label.unwrap_or_default(), i.timezone, clock.now_ms()],
        )?;
        crate::services::planning_revision::bump(tx, "availability changed")?;
        Ok(())
    })?;
    Ok(id)
}

pub fn delete_exception(db: &Db, id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let n = tx.execute("DELETE FROM availability_exception WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(AppError::not_found("Exception"));
        }
        crate::services::planning_revision::bump(tx, "availability changed")?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;

    #[test]
    fn rule_validation_and_revision_bump() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        let bad = AvailabilityRuleInput { kind: "study_window".into(), label: None, weekdays: 0, start_minute: 540, end_minute: 1020, timezone: "UTC".into(), valid_from: None, valid_until: None };
        assert!(create_rule(&db, &clock, bad).is_err());
        let rev0 = db.with(|c| crate::services::planning_revision::current(c)).unwrap();
        let sleep = AvailabilityRuleInput { kind: "sleep".into(), label: Some("Sleep".into()), weekdays: 127, start_minute: 23 * 60 + 30, end_minute: 7 * 60, timezone: "Europe/Amsterdam".into(), valid_from: None, valid_until: None };
        let id = create_rule(&db, &clock, sleep).unwrap();
        let rev1 = db.with(|c| crate::services::planning_revision::current(c)).unwrap();
        assert_eq!(rev1, rev0 + 1);
        assert_eq!(list_rules(&db).unwrap()[0].id, id);
        delete_rule(&db, &clock, &id).unwrap();
        assert!(list_rules(&db).unwrap().is_empty());
    }
}
