//! Usage numbers for the dashboard, computed from the stored lines.

use crate::Store;
use lingua_types::{AppResult, DailyUsage, UsageStatistics};

impl Store {
    /// Totals of all sessions, and the last 14 days up to `now`. A session counts for
    /// the local day on which it started.
    pub fn statistics(&self, now: i64) -> AppResult<UsageStatistics> {
        self.read(|db| {
            let totals = db
                .prepare_cached(
                    "SELECT (SELECT count(*) FROM sessions), coalesce(sum(length), 0), coalesce(sum(lines), 0),
                        coalesce(sum(words), 0), coalesce(sum(voiced), 0),
                        CAST(round(sum(delay) * 1.0 / sum(delays)) AS INTEGER)
                     FROM (SELECT max(end_ms) AS length, count(*) AS lines, sum(word_count) AS words,
                            sum(voice_status = 'played') AS voiced, sum(subtitle_delay_ms) AS delay,
                            count(subtitle_delay_ms) AS delays
                         FROM segments GROUP BY session_id)",
                )?
                .query_row([], |row| {
                    Ok(UsageStatistics {
                        sessions: row.get(0)?,
                        listening_ms: row.get(1)?,
                        lines: row.get(2)?,
                        words: row.get(3)?,
                        voiced_lines: row.get(4)?,
                        average_subtitle_delay_ms: row.get(5)?,
                        daily: vec![],
                    })
                })?;
            let mut statement = db.prepare_cached(
                "WITH RECURSIVE
                 ago (n) AS (VALUES (0) UNION ALL SELECT n + 1 FROM ago WHERE n < 13),
                 days AS (SELECT date(?1 / 1000, 'unixepoch', 'localtime', -n || ' days') AS day FROM ago),
                 usage AS (
                    SELECT date(s.started_at / 1000, 'unixepoch', 'localtime') AS day, max(g.end_ms) AS length,
                        count(g.session_id) AS lines
                    FROM sessions s LEFT JOIN segments g ON g.session_id = s.id
                    WHERE s.started_at > ?1 - 15 * 86400000 GROUP BY s.id)
                 SELECT days.day, coalesce(sum(length), 0), coalesce(sum(lines), 0)
                 FROM days LEFT JOIN usage ON usage.day = days.day GROUP BY days.day ORDER BY days.day",
            )?;
            let daily = statement.query_map([now], |row| {
                Ok(DailyUsage { date: row.get(0)?, listening_ms: row.get(1)?, lines: row.get(2)? })
            })?;
            Ok(UsageStatistics { daily: daily.collect::<Result<_, _>>()?, ..totals })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{line, sample_session};
    use lingua_types::{SegmentLatency, Session, TranscriptSegment, VoiceStatus};

    /// Unix time of a local date and time, whatever the time zone of this computer is.
    fn local(store: &Store, time: &str) -> i64 {
        let sql = "SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER) * 1000";
        store.read(|db| Ok(db.query_row(sql, [time], |row| row.get(0))?)).unwrap()
    }

    #[test]
    fn an_empty_database_has_fourteen_empty_days() {
        let store = Store::in_memory().unwrap();
        let s = store.statistics(local(&store, "2026-03-01 08:00:00")).unwrap();
        assert_eq!((s.sessions, s.lines, s.words, s.listening_ms, s.average_subtitle_delay_ms), (0, 0, 0, 0, None));
        assert_eq!(s.daily.len(), 14);
        assert_eq!((s.daily[0].date.as_str(), s.daily[13].date.as_str()), ("2026-02-16", "2026-03-01"));
        assert!(s.daily.iter().all(|d| d.lines == 0 && d.listening_ms == 0));
    }

    #[test]
    fn days_without_sessions_leave_no_gap() {
        let store = Store::in_memory().unwrap();
        for (id, start, lines) in [
            ("long ago", "2026-01-05 12:00:00", 1),
            ("just too old", "2026-02-15 23:59:59", 1),
            ("first day", "2026-02-16 00:00:00", 2),
            ("late", "2026-02-27 23:59:59", 3),
            ("today a", "2026-03-01 00:00:00", 1),
            ("today b", "2026-03-01 07:00:00", 2),
            ("today, silent", "2026-03-01 07:30:00", 0),
        ] {
            store.save_session(&Session { started_at: local(&store, start), ..sample_session(id) }).unwrap();
            for n in 1..=lines {
                store.save_segment(&line(id, n)).unwrap();
            }
        }
        let s = store.statistics(local(&store, "2026-03-01 08:00:00")).unwrap();
        let used: Vec<_> =
            s.daily.iter().filter(|d| d.lines > 0).map(|d| (d.date.as_str(), d.lines, d.listening_ms)).collect();
        assert_eq!(used, [("2026-02-16", 2, 3_000), ("2026-02-27", 3, 4_000), ("2026-03-01", 3, 5_000)]);
        assert_eq!(s.daily.len(), 14);
        assert!(s.daily.windows(2).all(|d| d[0].date < d[1].date));
        assert_eq!((s.sessions, s.lines, s.words, s.listening_ms), (7, 10, 20, 16_000));
    }

    #[test]
    fn averages_use_only_lines_with_a_measurement() {
        let store = Store::in_memory().unwrap();
        store.save_session(&sample_session("s")).unwrap();
        let delay = |ms| SegmentLatency { subtitle_delay_ms: ms, ..Default::default() };
        for (n, latency, voice_status) in [
            (1, delay(Some(1_000)), VoiceStatus::Played),
            (2, delay(None), VoiceStatus::Played),
            (3, delay(Some(2_001)), VoiceStatus::Skipped),
        ] {
            store.save_segment(&TranscriptSegment { latency, voice_status, ..line("s", n) }).unwrap();
        }
        let s = store.statistics(0).unwrap();
        assert_eq!((s.average_subtitle_delay_ms, s.voiced_lines), (Some(1_501), 2));
    }
}
