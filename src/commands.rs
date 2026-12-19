use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::{Config, Profile};
use crate::db;
use crate::extract;
use crate::llm::{AuditOutcome, LlmClient, LlmOutcome};
use crate::model::{Facts, Fetched, Job, PortalPage, Status};
use crate::portals;
use crate::simplify;
use crate::verdict::{judge_row, Verdict};

pub fn host_of(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(parsed) => parsed.host_str().unwrap_or("").to_ascii_lowercase(),
        Err(_) => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    Synced {
        total: usize,
        inserted: usize,
        requeued: usize,
    },
    NothingToScan,
    ScanStarted {
        total: usize,
    },
    Scanned {
        done: usize,
        total: usize,
        status: Status,
        company: String,
        title: String,
    },
    ScanJoinError(String),
    ScanFinished {
        rules_done: usize,
        unreadable: usize,
        gone: usize,
        error: usize,
    },
    LlmSkippedFlag,
    LlmNotConfigured,
    LlmClientError(String),
    LlmStarted {
        total: usize,
    },
    LlmSettled {
        done: usize,
        total: usize,
        company: String,
        title: String,
        changes: Vec<(String, String)>,
    },
    LlmSaveError {
        job_id: i64,
        error: String,
    },
    LlmQuota {
        detail: String,
        settled: usize,
    },
    LlmError {
        job_id: i64,
        error: String,
    },
    AuditStarted {
        total: usize,
    },
    AuditChecked {
        done: usize,
        total: usize,
        company: String,
        title: String,
        flag: Option<String>,
    },
    AuditQuota {
        detail: String,
        checked: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecheckAction {
    Touch,
    Save(crate::model::PortalPage),
    MarkGone,
}

pub fn decide_recheck(
    old_page: Option<&crate::model::PortalPage>,
    fetched: &anyhow::Result<Fetched>,
) -> RecheckAction {
    match fetched {
        Ok(Fetched::Gone) => RecheckAction::MarkGone,
        Ok(Fetched::Page(new_page)) => {
            if let Some(old) = old_page {
                if old == new_page {
                    RecheckAction::Touch
                } else {
                    RecheckAction::Save(new_page.clone())
                }
            } else {
                RecheckAction::Save(new_page.clone())
            }
        }
        Ok(Fetched::Unreadable(_)) | Err(_) => RecheckAction::Touch,
    }
}

pub fn rules_changed(stored: Option<&Facts>, new: &Facts) -> bool {
    match stored {
        Some(s) => s != new,
        None => true,
    }
}

pub type Reporter = std::sync::Arc<dyn Fn(Progress) + Send + Sync>;

pub fn format_progress(p: &Progress) -> Option<(bool, String)> {
    match p {
        Progress::Synced {
            total,
            inserted,
            requeued,
        } => Some((
            false,
            format!("synced {total} jobs: {inserted} new, {requeued} updated"),
        )),
        Progress::NothingToScan => Some((false, "no new job pages to fetch".to_string())),
        Progress::ScanStarted { .. } => None,
        Progress::Scanned {
            done,
            total,
            status,
            company,
            title,
        } => Some((
            false,
            format!(
                "[{done}/{total}] {:<10} {company} \u{2014} {title}",
                status.as_str()
            ),
        )),
        Progress::ScanJoinError(e) => Some((true, format!("task join error: {e}"))),
        Progress::ScanFinished {
            rules_done,
            unreadable,
            gone,
            error,
        } => Some((
            false,
            format!(
                "Scan complete: {rules_done} rules_done, {unreadable} unreadable, {gone} gone, {error} error"
            ),
        )),
        Progress::LlmSkippedFlag => Some((false, "LLM skipped (--no-llm)".to_string())),
        Progress::LlmNotConfigured => Some((
            false,
            "LLM not configured; unknown facts stay \"maybe\"".to_string(),
        )),
        Progress::LlmClientError(e) => Some((true, e.clone())),
        Progress::LlmStarted { .. } => None,
        Progress::LlmSettled {
            done,
            total,
            company,
            title,
            changes,
        } => {
            if changes.is_empty() {
                Some((
                    false,
                    format!("[LLM {done}/{total}] {company} \u{2014} {title}: no answer"),
                ))
            } else {
                let changes_str = changes
                    .iter()
                    .map(|(k, v)| format!("{k} {v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                Some((
                    false,
                    format!(
                        "[LLM {done}/{total}] {company} \u{2014} {title}: LLM says {changes_str}"
                    ),
                ))
            }
        }
        Progress::LlmSaveError { job_id, error } => Some((
            true,
            format!("failed to save LLM facts for job {job_id}: {error}"),
        )),
        Progress::LlmQuota { detail, settled } => {
            if detail.is_empty() {
                Some((
                    false,
                    format!("LLM daily limit reached. Settled {settled} job(s) this run; run scan again later"),
                ))
            } else {
                Some((
                    false,
                    format!("LLM daily limit reached ({detail}). Settled {settled} job(s) this run; run scan again later"),
                ))
            }
        }
        Progress::LlmError { job_id, error } => {
            Some((true, format!("LLM error for job {job_id}: {error}")))
        }
        Progress::AuditStarted { .. } => None,
        Progress::AuditChecked {
            done,
            total,
            company,
            title,
            flag,
        } => match flag {
            Some(f) => Some((
                false,
                format!("[Audit {done}/{total}] {company} \u{2014} {title}: AI flag: {f}"),
            )),
            None => Some((
                false,
                format!("[Audit {done}/{total}] {company} \u{2014} {title}: ok"),
            )),
        },
        Progress::AuditQuota { detail, checked } => {
            if detail.is_empty() {
                Some((
                    false,
                    format!("LLM daily limit reached during double-check. Checked {checked} job(s) this run; run scan again later"),
                ))
            } else {
                Some((
                    false,
                    format!("LLM daily limit reached during double-check ({detail}). Checked {checked} job(s) this run; run scan again later"),
                ))
            }
        }
    }
}

pub fn audit_candidates(
    conn: &rusqlite::Connection,
    profile: &Profile,
    season_year: u16,
    max_age_days: u32,
    cap: usize,
    now: i64,
) -> anyhow::Result<Vec<(Job, PortalPage)>> {
    if cap == 0 {
        return Ok(Vec::new());
    }
    let rows = db::list_jobs(conn)?;
    let mut pages = db::unaudited_pages(conn, max_age_days, now)?;
    let mut matched: Vec<db::Row> = rows
        .into_iter()
        .filter(|row| {
            pages.contains_key(&row.job.id)
                && judge_row(row, profile, season_year).verdict == Verdict::Apply
        })
        .collect();
    matched.sort_by_key(|row| {
        (
            !row.marks.starred,
            std::cmp::Reverse(row.date_posted),
            std::cmp::Reverse(row.job.id),
        )
    });
    matched.truncate(cap);
    Ok(matched
        .into_iter()
        .filter_map(|row| pages.remove(&row.job.id).map(|page| (row.job, page)))
        .collect())
}

pub fn print_progress(p: &Progress) {
    if let Some((is_stderr, msg)) = format_progress(p) {
        if is_stderr {
            eprintln!("{msg}");
        } else {
            println!("{msg}");
        }
    }
}

pub async fn sync_with(
    cfg: &Config,
    db_path: &Path,
    report: Reporter,
) -> anyhow::Result<db::SyncStats> {
    let client = portals::client()?;
    let raw = simplify::download(&client, cfg.season_year).await?;
    let jobs = simplify::filter_and_normalize(&raw);

    if jobs.is_empty() {
        anyhow::bail!("no jobs matched filter rules; refusing to sync empty list");
    }

    let mut conn = db::open(db_path)?;
    let stats = db::upsert_jobs(&mut conn, &jobs)?;
    report(Progress::Synced {
        total: stats.total,
        inserted: stats.inserted,
        requeued: stats.requeued,
    });
    Ok(stats)
}

pub async fn sync(cfg: &Config, db_path: &Path) -> anyhow::Result<()> {
    sync_with(cfg, db_path, Arc::new(|p| print_progress(&p))).await?;
    Ok(())
}

pub async fn scan_with(
    cfg: &Config,
    db_path: &Path,
    limit: Option<usize>,
    no_llm: bool,
    report: Reporter,
) -> anyhow::Result<()> {
    let conn = db::open(db_path)?;
    let pending = db::pending_jobs(&conn, limit)?;
    let now = db::now_unix();
    let recheck_limit = match limit {
        Some(l) => l.saturating_sub(pending.len()).min(cfg.scan.recheck_max),
        None => cfg.scan.recheck_max,
    };
    let recheck = if recheck_limit > 0 && cfg.scan.recheck_days > 0 {
        db::recheck_jobs(&conn, cfg.scan.recheck_days, recheck_limit, now)?
    } else {
        Vec::new()
    };
    let pending_ids: std::collections::HashSet<i64> = pending.iter().map(|j| j.id).collect();
    let recheck_filtered: Vec<crate::model::Job> = recheck
        .into_iter()
        .filter(|j| !pending_ids.contains(&j.id))
        .collect();

    let work_items: Vec<(crate::model::Job, bool)> = pending
        .into_iter()
        .map(|j| (j, false))
        .chain(recheck_filtered.into_iter().map(|j| (j, true)))
        .collect();

    let db_conn = Arc::new(Mutex::new(conn));

    if work_items.is_empty() {
        report(Progress::NothingToScan);
    } else {
        let total = work_items.len();
        report(Progress::ScanStarted { total });

        let global_sem = Arc::new(tokio::sync::Semaphore::new(cfg.scan.concurrency));
        let mut host_sems = HashMap::new();
        for (job, _) in &work_items {
            let host = host_of(&job.url);
            host_sems
                .entry(host)
                .or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(cfg.scan.per_host)));
        }

        let done_counter = Arc::new(AtomicUsize::new(0));
        let client = portals::client()?;

        let mut set = tokio::task::JoinSet::new();

        for (job, is_recheck) in work_items {
            let host = host_of(&job.url);
            let host_sem = host_sems.get(&host).expect("host semaphore exists").clone();
            let global_sem = global_sem.clone();
            let db_conn = db_conn.clone();
            let client = client.clone();
            let done_counter = done_counter.clone();
            let season_year = cfg.season_year;
            let report = report.clone();

            set.spawn(async move {
                // host first: waiting on a busy host must not hold a global slot
                let _host_permit = host_sem.acquire_owned().await.expect("semaphore valid");
                let _global_permit = global_sem.acquire_owned().await.expect("semaphore valid");

                let fetch_res = portals::fetch(&client, &job).await;
                drop(_global_permit);
                drop(_host_permit);

                let status = if !is_recheck {
                    match fetch_res {
                        Ok(Fetched::Page(p)) => {
                            let facts = extract::extract(&job.title, &p, season_year);
                            let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
                            match db::save_page(&conn, job.id, &p, &facts) {
                                Ok(()) => Status::RulesDone,
                                Err(e) => {
                                    let err_str = format!("{e:#}");
                                    let _ = db::mark(&conn, job.id, Status::Error, Some(&err_str));
                                    Status::Error
                                }
                            }
                        }
                        Ok(Fetched::Gone) => {
                            let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
                            match db::mark(&conn, job.id, Status::Gone, None) {
                                Ok(()) => Status::Gone,
                                Err(e) => {
                                    let err_str = format!("{e:#}");
                                    let _ = db::mark(&conn, job.id, Status::Error, Some(&err_str));
                                    Status::Error
                                }
                            }
                        }
                        Ok(Fetched::Unreadable(why)) => {
                            let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
                            match db::mark(&conn, job.id, Status::Unreadable, Some(&why)) {
                                Ok(()) => Status::Unreadable,
                                Err(e) => {
                                    let err_str = format!("{e:#}");
                                    let _ = db::mark(&conn, job.id, Status::Error, Some(&err_str));
                                    Status::Error
                                }
                            }
                        }
                        Err(e) => {
                            let err_str = format!("{e:#}");
                            let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
                            let _ = db::mark(&conn, job.id, Status::Error, Some(&err_str));
                            Status::Error
                        }
                    }
                } else {
                    let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
                    let old_page = if matches!(fetch_res, Ok(Fetched::Page(_))) {
                        db::stored_page(&conn, job.id).unwrap_or(None)
                    } else {
                        None
                    };
                    let action = decide_recheck(old_page.as_ref(), &fetch_res);
                    match action {
                        RecheckAction::MarkGone => {
                            let _ = db::mark(&conn, job.id, Status::Gone, None);
                            Status::Gone
                        }
                        RecheckAction::Save(p) => {
                            let facts = extract::extract(&job.title, &p, season_year);
                            let stored = db::stored_facts(&conn, job.id).ok().flatten();
                            if !rules_changed(stored.as_ref(), &facts) {
                                let _ = db::touch_scanned(&conn, job.id, now);
                                conn.query_row("SELECT status FROM jobs WHERE id = ?1", rusqlite::params![job.id], |r| r.get::<_, String>(0))
                                    .ok()
                                    .as_deref()
                                    .map(Status::parse)
                                    .unwrap_or(Status::RulesDone)
                            } else {
                                let _ = db::save_page(&conn, job.id, &p, &facts);
                                Status::RulesDone
                            }
                        }
                        RecheckAction::Touch => {
                            let _ = db::touch_scanned(&conn, job.id, now);
                            let current_status: Option<String> = conn
                                .query_row(
                                    "SELECT status FROM jobs WHERE id = ?1",
                                    rusqlite::params![job.id],
                                    |r| r.get(0),
                                )
                                .ok();
                            current_status
                                .as_deref()
                                .map(Status::parse)
                                .unwrap_or(Status::RulesDone)
                        }
                    }
                };

                let done = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
                report(Progress::Scanned {
                    done,
                    total,
                    status,
                    company: job.company,
                    title: job.title,
                });
                status
            });
        }

        let mut rules_done_count = 0usize;
        let mut unreadable_count = 0usize;
        let mut gone_count = 0usize;
        let mut error_count = 0usize;

        while let Some(res) = set.join_next().await {
            match res {
                Ok(status) => match status {
                    // A touched llm_done row keeps its status and counts in the rules_done bucket in ScanFinished
                    Status::RulesDone | Status::LlmDone => rules_done_count += 1,
                    Status::Unreadable => unreadable_count += 1,
                    Status::Gone => gone_count += 1,
                    Status::Error => error_count += 1,
                    _ => {}
                },
                Err(join_err) => {
                    let err_str = format!("{join_err:#}");
                    report(Progress::ScanJoinError(err_str));
                    error_count += 1;
                }
            }
        }

        report(Progress::ScanFinished {
            rules_done: rules_done_count,
            unreadable: unreadable_count,
            gone: gone_count,
            error: error_count,
        });
    }

    // LLM phase
    if no_llm {
        report(Progress::LlmSkippedFlag);
        return Ok(());
    }

    let llm_cfg = match &cfg.llm {
        Some(c) => c,
        None => {
            report(Progress::LlmNotConfigured);
            return Ok(());
        }
    };

    let llm_client = match LlmClient::from_config(llm_cfg) {
        Ok(c) => c,
        Err(e) => {
            report(Progress::LlmClientError(format!("{e:#}")));
            return Ok(());
        }
    };

    let candidates = {
        let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
        db::llm_candidates(&conn, limit, llm_cfg.max_age_days, db::now_unix())?
    };

    let total = candidates.len();
    report(Progress::LlmStarted { total });

    let mut done = 0;
    let mut settle_quota_exhausted = false;
    for (job, page, facts) in candidates {
        match llm_client
            .settle(&job.title, &page, &facts, cfg.season_year)
            .await
        {
            Ok(LlmOutcome::Facts(f)) => {
                let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
                if let Err(e) = db::save_llm(&conn, job.id, &f.llm_part()) {
                    report(Progress::LlmSaveError {
                        job_id: job.id,
                        error: format!("{e:#}"),
                    });
                }
                done += 1;
                let changes = crate::llm::fact_changes(&facts, &f);
                report(Progress::LlmSettled {
                    done,
                    total,
                    company: job.company,
                    title: job.title,
                    changes,
                });
            }
            Ok(LlmOutcome::QuotaExhausted(detail)) => {
                settle_quota_exhausted = true;
                report(Progress::LlmQuota { detail, settled: done });
                break;
            }
            Err(e) => {
                report(Progress::LlmError {
                    job_id: job.id,
                    error: format!("{e:#}"),
                });
                done += 1;
                report(Progress::LlmSettled {
                    done,
                    total,
                    company: job.company,
                    title: job.title,
                    changes: Vec::new(),
                });
            }
        }
    }

    let audit_cap = match limit {
        Some(n) => n.min(llm_cfg.double_check_per_scan),
        None => llm_cfg.double_check_per_scan,
    };

    if !settle_quota_exhausted && audit_cap > 0 {
        let audit_list = {
            let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
            audit_candidates(
                &conn,
                &cfg.profile,
                cfg.season_year,
                llm_cfg.max_age_days,
                audit_cap,
                db::now_unix(),
            )?
        };
        let audit_total = audit_list.len();
        report(Progress::AuditStarted { total: audit_total });

        let mut audit_done = 0;
        for (job, page) in audit_list {
            match llm_client
                .audit(&job.title, &page, &cfg.profile, cfg.season_year)
                .await
            {
                Ok(AuditOutcome::Requirements(reqs)) => {
                    let save_res = {
                        let conn = db_conn.lock().unwrap_or_else(|e| e.into_inner());
                        db::save_audit(&conn, job.id, &reqs, db::now_unix())
                    };
                    audit_done += 1;
                    if let Err(e) = save_res {
                        report(Progress::LlmError {
                            job_id: job.id,
                            error: format!("double-check save: {e:#}"),
                        });
                        report(Progress::AuditChecked {
                            done: audit_done,
                            total: audit_total,
                            company: job.company,
                            title: job.title,
                            flag: None,
                        });
                    } else {
                        let flag = reqs
                            .iter()
                            .find(|r| crate::verdict::audit_req_applies(r))
                            .map(|r| r.reason.clone());
                        report(Progress::AuditChecked {
                            done: audit_done,
                            total: audit_total,
                            company: job.company,
                            title: job.title,
                            flag,
                        });
                    }
                }
                Ok(AuditOutcome::QuotaExhausted(detail)) => {
                    report(Progress::AuditQuota {
                        detail,
                        checked: audit_done,
                    });
                    break;
                }
                Err(e) => {
                    report(Progress::LlmError {
                        job_id: job.id,
                        error: format!("double-check: {e:#}"),
                    });
                    audit_done += 1;
                    report(Progress::AuditChecked {
                        done: audit_done,
                        total: audit_total,
                        company: job.company,
                        title: job.title,
                        flag: None,
                    });
                }
            }
        }
    }

    Ok(())
}

pub async fn scan(
    cfg: &Config,
    db_path: &Path,
    limit: Option<usize>,
    no_llm: bool,
) -> anyhow::Result<()> {
    scan_with(cfg, db_path, limit, no_llm, Arc::new(|p| print_progress(&p))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Citizenship, Facts, Gpa, Sponsorship};

    #[test]
    fn host_of_cases() {
        assert_eq!(host_of("https://Jobs.Lever.co/a/b"), "jobs.lever.co");
        assert_eq!(host_of("garbage"), "");
    }

    #[test]
    fn extract_fixture_sevenresearch() {
        let page = crate::portals::greenhouse::parse(include_str!(
            "../tests/fixtures/gh_sevenresearch.json"
        ))
        .unwrap();
        let f = crate::extract::extract("Algorithmic Developer - Summer Intern", &page, 2027);
        assert_eq!(f.sponsorship.value, Sponsorship::Asked);
        assert_eq!(f.gpa.value, Gpa::Asked);
        assert_eq!(f.citizenship.value, Citizenship::NotMentioned);
    }

    #[test]
    fn extract_fixture_clarity_clearance() {
        let page = crate::portals::greenhouse::parse(include_str!(
            "../tests/fixtures/gh_clarity.json"
        ))
        .unwrap();
        assert_eq!(
            crate::extract::extract("Software Intern", &page, 2027)
                .citizenship
                .value,
            Citizenship::Required
        );
    }

    #[tokio::test]
    #[ignore]
    async fn live_sync_and_scan_small() {
        let dir = std::env::temp_dir().join(format!(
            "test_live_sync_scan_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("test.db");
        let cfg = crate::config::parse(include_str!("../scraper.example.toml")).unwrap();
        sync(&cfg, &db_path).await.unwrap();
        scan(&cfg, &db_path, Some(5), true).await.unwrap();
        let conn = crate::db::open(&db_path).unwrap();
        let rows = crate::db::list_jobs(&conn).unwrap();
        let non_pending = rows
            .iter()
            .filter(|r| r.status != crate::model::Status::Pending)
            .count();
        assert!(non_pending >= 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cli_strings_unchanged() {
        assert_eq!(
            format_progress(&Progress::Synced {
                total: 1801,
                inserted: 3,
                requeued: 0,
            }),
            Some((false, "synced 1801 jobs: 3 new, 0 updated".into()))
        );
        assert_eq!(
            format_progress(&Progress::NothingToScan),
            Some((false, "no new job pages to fetch".into()))
        );
        assert_eq!(
            format_progress(&Progress::ScanStarted { total: 10 }),
            None
        );
        assert_eq!(
            format_progress(&Progress::Scanned {
                done: 4,
                total: 60,
                status: Status::RulesDone,
                company: "Acme".into(),
                title: "SWE Intern".into(),
            }),
            Some((false, "[4/60] rules_done Acme \u{2014} SWE Intern".into()))
        );
        assert_eq!(
            format_progress(&Progress::ScanJoinError("boom".into())),
            Some((true, "task join error: boom".into()))
        );
        assert_eq!(
            format_progress(&Progress::ScanFinished {
                rules_done: 28,
                unreadable: 32,
                gone: 0,
                error: 0,
            }),
            Some((
                false,
                "Scan complete: 28 rules_done, 32 unreadable, 0 gone, 0 error".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::LlmSkippedFlag),
            Some((false, "LLM skipped (--no-llm)".into()))
        );
        assert_eq!(
            format_progress(&Progress::LlmNotConfigured),
            Some((
                false,
                "LLM not configured; unknown facts stay \"maybe\"".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::LlmClientError("invalid auth".into())),
            Some((true, "invalid auth".into()))
        );
        assert_eq!(
            format_progress(&Progress::LlmStarted { total: 15 }),
            None
        );
        assert_eq!(
            format_progress(&Progress::LlmSettled {
                done: 1,
                total: 2,
                company: "Acme".into(),
                title: "Intern".into(),
                changes: vec![
                    ("class_years".into(), "2027-2028".into()),
                    ("sponsorship".into(), "not_offered".into()),
                ],
            }),
            Some((
                false,
                "[LLM 1/2] Acme \u{2014} Intern: LLM says class_years 2027-2028, sponsorship not_offered".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::LlmSettled {
                done: 1,
                total: 2,
                company: "Acme".into(),
                title: "Intern".into(),
                changes: vec![],
            }),
            Some((
                false,
                "[LLM 1/2] Acme \u{2014} Intern: no answer".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::LlmSettled {
                done: 3,
                total: 5,
                company: "CornerStone Partners".into(),
                title: "AI and Automation Intern".into(),
                changes: vec![("class_years".into(), "any".into())],
            }),
            Some((
                false,
                "[LLM 3/5] CornerStone Partners \u{2014} AI and Automation Intern: LLM says class_years any".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::LlmSaveError {
                job_id: 12,
                error: "write failed".into(),
            }),
            Some((
                true,
                "failed to save LLM facts for job 12: write failed".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::LlmQuota {
                detail: "".into(),
                settled: 0,
            }),
            Some((false, "LLM daily limit reached. Settled 0 job(s) this run; run scan again later".into()))
        );
        assert_eq!(
            format_progress(&Progress::LlmError {
                job_id: 7,
                error: "boom".into(),
            }),
            Some((true, "LLM error for job 7: boom".into()))
        );
    }

    #[test]
    fn busy_timeout_set() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let db_path = std::env::temp_dir().join(format!("test_busy_timeout_{}_{}.db", std::process::id(), nanos));
        let conn = crate::db::open(&db_path).unwrap();
        let timeout: i64 = conn
            .query_row("PRAGMA busy_timeout;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(timeout, 5000);
        drop(conn);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn recheck_failure_keeps_data() {
        let page = crate::model::PortalPage {
            description: "desc".to_string(),
            questions: vec![],
        };
        let err: anyhow::Result<Fetched> = Err(anyhow::anyhow!("timeout or 403"));
        assert_eq!(decide_recheck(Some(&page), &err), RecheckAction::Touch);

        let unreadable: anyhow::Result<Fetched> = Ok(Fetched::Unreadable("blocked".into()));
        assert_eq!(decide_recheck(Some(&page), &unreadable), RecheckAction::Touch);

        assert_eq!(decide_recheck(None, &err), RecheckAction::Touch);
    }

    #[test]
    fn recheck_unchanged_keeps_llm() {
        let page = crate::model::PortalPage {
            description: "same desc".to_string(),
            questions: vec![],
        };
        let fetched: anyhow::Result<Fetched> = Ok(Fetched::Page(page.clone()));
        assert_eq!(decide_recheck(Some(&page), &fetched), RecheckAction::Touch);
    }

    #[test]
    fn recheck_changed_saves() {
        let old_page = crate::model::PortalPage {
            description: "old desc".to_string(),
            questions: vec![],
        };
        let new_page = crate::model::PortalPage {
            description: "new desc".to_string(),
            questions: vec![],
        };
        let fetched: anyhow::Result<Fetched> = Ok(Fetched::Page(new_page.clone()));
        assert_eq!(
            decide_recheck(Some(&old_page), &fetched),
            RecheckAction::Save(new_page.clone())
        );

        assert_eq!(
            decide_recheck(None, &fetched),
            RecheckAction::Save(new_page)
        );
    }

    #[test]
    fn recheck_gone_marks_gone() {
        let old_page = crate::model::PortalPage {
            description: "desc".to_string(),
            questions: vec![],
        };
        let fetched: anyhow::Result<Fetched> = Ok(Fetched::Gone);
        assert_eq!(
            decide_recheck(Some(&old_page), &fetched),
            RecheckAction::MarkGone
        );
    }

    #[test]
    fn rules_changed_cases() {
        let f = Facts::unknown();
        let mut g = Facts::unknown();
        g.gpa.value = Gpa::Asked;
        assert!(rules_changed(None, &f));
        assert!(!rules_changed(Some(&f), &f));
        assert!(rules_changed(Some(&f), &g));
    }

    #[test]
    fn test_format_progress_llm_quota() {
        let p_with_detail = Progress::LlmQuota {
            detail: "on tokens per day (TPD): Limit 200000. Please try again in 6h12m".into(),
            settled: 3,
        };
        assert_eq!(
            format_progress(&p_with_detail),
            Some((
                false,
                "LLM daily limit reached (on tokens per day (TPD): Limit 200000. Please try again in 6h12m). Settled 3 job(s) this run; run scan again later".into()
            ))
        );

        let p_empty = Progress::LlmQuota {
            detail: "".into(),
            settled: 0,
        };
        assert_eq!(
            format_progress(&p_empty),
            Some((
                false,
                "LLM daily limit reached. Settled 0 job(s) this run; run scan again later".into()
            ))
        );
    }

    #[test]
    fn format_progress_audit_variants() {
        assert_eq!(
            format_progress(&Progress::AuditStarted { total: 5 }),
            None
        );
        assert_eq!(
            format_progress(&Progress::AuditChecked {
                done: 1,
                total: 5,
                company: "Acme".into(),
                title: "SWE".into(),
                flag: None,
            }),
            Some((false, "[Audit 1/5] Acme \u{2014} SWE: ok".into()))
        );
        assert_eq!(
            format_progress(&Progress::AuditChecked {
                done: 2,
                total: 5,
                company: "Beta".into(),
                title: "ML".into(),
                flag: Some("Master's required".into()),
            }),
            Some((
                false,
                "[Audit 2/5] Beta \u{2014} ML: AI flag: Master's required".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::AuditQuota {
                detail: "TPD limit".into(),
                checked: 4,
            }),
            Some((
                false,
                "LLM daily limit reached during double-check (TPD limit). Checked 4 job(s) this run; run scan again later".into()
            ))
        );
        assert_eq!(
            format_progress(&Progress::AuditQuota {
                detail: "".into(),
                checked: 0,
            }),
            Some((
                false,
                "LLM daily limit reached during double-check. Checked 0 job(s) this run; run scan again later".into()
            ))
        );
    }

    #[test]
    fn audit_candidates_filters_orders_and_caps() {
        use crate::model::{ClassYears, Experience, Fact, NewJob, Provider};

        let mut conn = db::open_in_memory().unwrap();
        let now = 10_000_000i64;
        let old_date = now - 40 * 86400;
        let recent_old = now - 2 * 86400;
        let recent_new = now - 1 * 86400;

        let nj = |id: &str, posted: i64| NewJob {
            simplify_id: id.into(),
            company: format!("Co_{id}"),
            title: format!("Title_{id}"),
            category: "Software".into(),
            url: format!("https://example.com/{id}"),
            provider: Provider::Other,
            locations: vec![],
            date_posted: posted,
            date_updated: posted,
        };

        // 1..=11
        db::upsert_jobs(
            &mut conn,
            &[
                nj("apply_old", recent_old),          // id 1: eligible
                nj("apply_new", recent_new),          // id 2: eligible (newer)
                nj("apply_starred_expired", old_date), // id 3: starred & expired -> exempt & sorted first
                nj("no_rule", recent_new),            // id 4: No verdict (citizenship required)
                nj("maybe_unknown", recent_new),      // id 5: Maybe verdict (unknown gpa)
                nj("noted", recent_new),              // id 6: note makes it No
                nj("already_audited", recent_new),    // id 7: audited_at set
                nj("hidden_job", recent_new),         // id 8: hidden
                nj("applied_job", recent_new),        // id 9: applied
                nj("no_page", recent_new),            // id 10: status rules_done but page NULL
                nj("expired_unstarred", old_date),    // id 11: expired & unstarred
                nj("inactive", recent_new),           // id 12: active = 0
                nj("llm_done_unknown", recent_new),   // id 13: llm_done with unknown rules facts -> judge_row says Maybe
            ],
        )
        .unwrap();

        let page = PortalPage {
            description: "Clean internship".into(),
            questions: vec![],
        };
        let clean_facts = Facts {
            class_years: Fact { value: ClassYears::Any, evidence: None },
            gpa: Fact { value: Gpa::NotMentioned, evidence: None },
            sponsorship: Fact { value: Sponsorship::NotMentioned, evidence: None },
            citizenship: Fact { value: Citizenship::NotMentioned, evidence: None },
            experience: Fact { value: Experience::NotMentioned, evidence: None },
        };

        for id in [1, 2, 3, 6, 7, 8, 9, 11, 12] {
            db::save_page(&conn, id, &page, &clean_facts).unwrap();
        }
        let mut no_facts = clean_facts.clone();
        no_facts.citizenship.value = Citizenship::Required;
        db::save_page(&conn, 4, &page, &no_facts).unwrap();

        let mut maybe_facts = clean_facts.clone();
        maybe_facts.gpa.value = Gpa::Unknown;
        db::save_page(&conn, 5, &page, &maybe_facts).unwrap();
        db::save_page(&conn, 13, &page, &maybe_facts).unwrap();
        db::save_llm(&conn, 13, &clean_facts).unwrap();

        db::set_marks(&conn, 3, db::Marks { starred: true, hidden: false, applied_at: None }).unwrap();
        db::set_note(&conn, 6, Some("skip me")).unwrap();
        db::save_audit(&conn, 7, &[], now).unwrap();
        db::set_marks(&conn, 8, db::Marks { starred: false, hidden: true, applied_at: None }).unwrap();
        db::set_marks(&conn, 9, db::Marks { starred: false, hidden: false, applied_at: Some(now) }).unwrap();
        conn.execute("UPDATE jobs SET status = 'rules_done' WHERE id = 10", []).unwrap();
        conn.execute("UPDATE jobs SET active = 0 WHERE id = 12", []).unwrap();

        let profile = Profile {
            class_year: 1,
            expected_graduation: None,
            gpa: None,
            needs_sponsorship: true,
            has_prior_internship: false,
        };

        let all = audit_candidates(&conn, &profile, 2027, 30, 25, now).unwrap();
        let ids: Vec<i64> = all.iter().map(|(j, _)| j.id).collect();
        assert_eq!(ids, vec![3, 2, 1]);

        let capped = audit_candidates(&conn, &profile, 2027, 30, 2, now).unwrap();
        let capped_ids: Vec<i64> = capped.iter().map(|(j, _)| j.id).collect();
        assert_eq!(capped_ids, vec![3, 2]);

        let off = audit_candidates(&conn, &profile, 2027, 30, 0, now).unwrap();
        assert!(off.is_empty());
    }
}
