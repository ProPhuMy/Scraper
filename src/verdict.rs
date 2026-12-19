#![allow(dead_code)]

use std::io::IsTerminal;
use std::path::Path;
use ratatui::crossterm::style::Stylize;
use serde::Serialize;
use crate::config::{Config, Profile};
use crate::db;
use crate::model::{
    AuditKind, AuditReq, Citizenship, ClassYears, Experience, Facts, Gpa,
    Sponsorship, Status,
};
use crate::text::{snippet, truncate_chars};
use crate::views::{self, Tab};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Apply,
    Maybe,
    No,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    pub verdict: Verdict,
    pub reason: String,
    pub year_confirmed: bool,
}

static FIRST_NUMBER_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"\d+(?:\.\d+)?").expect("valid regex")
});

fn first_number_in_quote(s: &str) -> Option<f32> {
    FIRST_NUMBER_RE.find(s).and_then(|m| m.as_str().parse::<f32>().ok())
}

fn audit_req_applies(req: &AuditReq, profile: &Profile) -> bool {
    match req.kind {
        AuditKind::CitizenshipOrAuthorization => profile.needs_sponsorship,
        AuditKind::Gpa => match (profile.gpa, first_number_in_quote(&req.quote)) {
            (Some(g), Some(x)) => x > g,
            _ => true,
        },
        AuditKind::Experience => !profile.has_prior_internship,
        AuditKind::DegreeLevel
        | AuditKind::Graduation
        | AuditKind::ClassStanding
        | AuditKind::Other => true,
    }
}

pub fn judge_row(
    row: &db::Row,
    profile: &Profile,
    season_year: u16,
) -> Judgement {
    if let Some(ref note) = row.note {
        let trimmed = note.trim();
        if !trimmed.is_empty() {
            return Judgement {
                verdict: Verdict::No,
                reason: format!("your note: {trimmed}"),
                year_confirmed: false,
            };
        }
    }
    let j = judge(row.status, row.facts.as_ref(), profile, season_year);
    if j.verdict == Verdict::Apply {
        if let Some(ref reqs) = row.audit {
            if let Some(req) = reqs.iter().find(|r| audit_req_applies(r, profile)) {
                return Judgement {
                    verdict: Verdict::Maybe,
                    reason: format!(r#"AI flag: {}: "{}""#, req.reason, snippet(&req.quote)),
                    year_confirmed: j.year_confirmed,
                };
            }
        }
    }
    j
}

pub fn shows_unchecked_star(row: &db::Row, j: &Judgement) -> bool {
    !row.form_checked
        && matches!(j.verdict, Verdict::Apply | Verdict::Maybe)
        && matches!(row.status, Status::RulesDone | Status::LlmDone)
        && row.note.as_deref().map(|s| s.trim()).unwrap_or("").is_empty()
}

pub fn judge(
    status: Status,
    facts: Option<&Facts>,
    profile: &Profile,
    season_year: u16,
) -> Judgement {
    let g = profile.grad_year(season_year);

    // 1. Gone -> No, posting closed.
    if status == Status::Gone {
        return Judgement {
            verdict: Verdict::No,
            reason: "posting closed".to_string(),
            year_confirmed: false,
        };
    }

    // 2. Pending -> Maybe, not scanned yet. Unreadable -> Maybe, page unreadable. Error -> Maybe, fetch failed. facts None -> Maybe, no facts.
    match status {
        Status::Pending => {
            return Judgement {
                verdict: Verdict::Maybe,
                reason: "not scanned yet".to_string(),
                year_confirmed: false,
            };
        }
        Status::Unreadable => {
            return Judgement {
                verdict: Verdict::Maybe,
                reason: "page unreadable".to_string(),
                year_confirmed: false,
            };
        }
        Status::Error => {
            return Judgement {
                verdict: Verdict::Maybe,
                reason: "fetch failed".to_string(),
                year_confirmed: false,
            };
        }
        _ => {}
    }

    let facts = match facts {
        Some(f) => f,
        None => {
            return Judgement {
                verdict: Verdict::Maybe,
                reason: "no facts".to_string(),
                year_confirmed: false,
            };
        }
    };

    // year_confirmed = Grad(set) containing g, or Any with evidence.is_some()
    let year_confirmed = match &facts.class_years.value {
        ClassYears::Grad(set) => set.contains(&g),
        ClassYears::HighSchool | ClassYears::GradSchool => false,
        ClassYears::Any => facts.class_years.evidence.is_some(),
        ClassYears::Unknown => false,
    };

    // 3. No rules, in this order:
    // - citizenship Required -> US citizenship/clearance required: "{snippet}"
    if matches!(facts.citizenship.value, Citizenship::Required) {
        let snippet = facts
            .citizenship
            .evidence
            .as_ref()
            .map(|e| e.snippet.as_str())
            .unwrap_or("");
        return Judgement {
            verdict: Verdict::No,
            reason: format!(r#"US citizenship/clearance required: "{snippet}""#),
            year_confirmed,
        };
    }

    // - sponsorship NotOffered and needs_sponsorship -> no sponsorship: "{snippet}"
    if profile.needs_sponsorship && matches!(facts.sponsorship.value, Sponsorship::NotOffered) {
        let snippet = facts
            .sponsorship
            .evidence
            .as_ref()
            .map(|e| e.snippet.as_str())
            .unwrap_or("");
        return Judgement {
            verdict: Verdict::No,
            reason: format!(r#"no sponsorship: "{snippet}""#),
            year_confirmed,
        };
    }

    // - class_years HighSchool -> high school students only: "{snippet}"
    if matches!(facts.class_years.value, ClassYears::HighSchool) {
        let snippet = facts
            .class_years
            .evidence
            .as_ref()
            .map(|e| e.snippet.as_str())
            .unwrap_or("");
        return Judgement {
            verdict: Verdict::No,
            reason: format!(r#"high school students only: "{snippet}""#),
            year_confirmed,
        };
    }

    // - class_years GradSchool -> grad students only: "{snippet}"
    if matches!(facts.class_years.value, ClassYears::GradSchool) {
        let snippet = facts
            .class_years
            .evidence
            .as_ref()
            .map(|e| e.snippet.as_str())
            .unwrap_or("");
        return Judgement {
            verdict: Verdict::No,
            reason: format!(r#"grad students only: "{snippet}""#),
            year_confirmed,
        };
    }

    // - class_years Grad(set) without g -> class years {min}-{max} (you: {g})
    if let ClassYears::Grad(ref set) = facts.class_years.value {
        if !set.contains(&g) {
            let min = set.first().copied().unwrap_or(0);
            let max = set.last().copied().unwrap_or(0);
            return Judgement {
                verdict: Verdict::No,
                reason: format!("class years {min}-{max} (you: {g})"),
                year_confirmed,
            };
        }
    }

    // - gpa Min(x) and profile.gpa == Some(p) with p < x -> GPA min {x} (you: {p})
    if let Gpa::Min(x) = facts.gpa.value {
        if let Some(p) = profile.gpa {
            if p < x {
                return Judgement {
                    verdict: Verdict::No,
                    reason: format!("GPA min {x} (you: {p})"),
                    year_confirmed,
                };
            }
        }
    }

    // - experience Required and not has_prior_internship -> prior experience required: "{snippet}"
    if !profile.has_prior_internship && matches!(facts.experience.value, Experience::Required) {
        let snippet = facts
            .experience
            .evidence
            .as_ref()
            .map(|e| e.snippet.as_str())
            .unwrap_or("");
        return Judgement {
            verdict: Verdict::No,
            reason: format!(r#"prior experience required: "{snippet}""#),
            year_confirmed,
        };
    }

    // 4. Maybe reasons:
    let mut reasons = Vec::new();

    // - any Unknown -> couldn't read the job page (if all 5) or unclear: {unknown_names joined ", "}
    let unknown = facts.unknown_names();
    if unknown.len() == 5 {
        reasons.push("couldn't read the job page".to_string());
    } else if !unknown.is_empty() {
        reasons.push(format!("unclear: {}", unknown.join(", ")));
    }

    // - sponsorship Asked and needs_sponsorship -> asks about sponsorship
    if profile.needs_sponsorship && matches!(facts.sponsorship.value, Sponsorship::Asked) {
        reasons.push("asks about sponsorship".to_string());
    }

    // - gpa Asked with no profile GPA -> asks for GPA
    if profile.gpa.is_none() && matches!(facts.gpa.value, Gpa::Asked) {
        reasons.push("asks for GPA".to_string());
    }

    // - gpa Min(x) with no profile GPA -> GPA min {x} (you have none yet)
    if let Gpa::Min(x) = facts.gpa.value {
        if profile.gpa.is_none() {
            reasons.push(format!("GPA min {x} (you have none yet)"));
        }
    }

    // - experience Preferred and no prior internship -> prior experience preferred
    if !profile.has_prior_internship && matches!(facts.experience.value, Experience::Preferred) {
        reasons.push("prior experience preferred".to_string());
    }

    if !reasons.is_empty() {
        return Judgement {
            verdict: Verdict::Maybe,
            reason: reasons.join("; "),
            year_confirmed,
        };
    }

    // 5. Otherwise -> Apply, no blockers found.
    Judgement {
        verdict: Verdict::Apply,
        reason: "no blockers found".to_string(),
        year_confirmed,
    }
}

pub fn llm_hint(row: &db::Row, profile: &Profile, season_year: u16) -> Option<Judgement> {
    if views::is_closed(row) {
        return None;
    }
    let rules = row.facts.as_ref()?;
    let llm = row.llm_facts.as_ref()?;
    if !llm.has_any_known() {
        return None;
    }
    Some(judge(row.status, Some(&rules.overlay(llm)), profile, season_year))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ListFlags {
    pub all: bool,
    pub starred: bool,
    pub applied: bool,
    pub new: bool,
}

pub fn select_rows<'a>(rows: &'a [db::Row], flags: ListFlags) -> Vec<&'a db::Row> {
    rows.iter()
        .filter(|row| {
            if flags.applied {
                views::in_tab(row, Tab::Applied)
            } else if flags.starred {
                views::in_tab(row, Tab::Starred)
            } else if flags.all {
                row.active && (views::in_tab(row, Tab::Jobs) || views::in_tab(row, Tab::Hidden))
            } else {
                views::in_tab(row, Tab::Jobs)
            }
        })
        .filter(|row| !flags.new || row.is_new)
        .collect()
}

pub fn render_table(view: &[views::ViewRow], color: bool) -> String {
    let header = format!(
        "{:<4} {:<7} {:<5} {:<5} {:<20} {:<40} {:<60} {}",
        "MARK", "VERDICT", "LLM", "YEAR", "COMPANY", "TITLE", "REASON", "URL"
    );

    let mut lines = Vec::with_capacity(view.len() + 1);
    lines.push(header);

    for vr in view {
        let mut mark_text = String::new();
        if vr.row.marks.starred {
            mark_text.push('★');
        }
        if vr.row.marks.applied_at.is_some() {
            mark_text.push('✓');
        }
        if vr.row.is_new {
            mark_text.push('N');
        }
        let closed = views::is_closed(vr.row);
        if closed {
            mark_text.push('✗');
        }

        let mark_char_count = mark_text.chars().count();
        let mark_pad = 4usize.saturating_sub(mark_char_count);
        let formatted_mark = if color {
            if mark_char_count > 0 {
                let mut s = String::new();
                let non_closed: String = mark_text.chars().filter(|&c| c != '✗').collect();
                if !non_closed.is_empty() {
                    s.push_str(&format!("{}", non_closed.cyan()));
                }
                if closed {
                    s.push_str(&format!("{}", "✗".dim()));
                }
                s.push_str(&" ".repeat(mark_pad));
                s
            } else {
                " ".repeat(4)
            }
        } else {
            format!("{}{}", mark_text, " ".repeat(mark_pad))
        };

        let star = shows_unchecked_star(vr.row, &vr.judgement);
        let formatted_verdict = if color {
            match (vr.judgement.verdict, star) {
                (Verdict::Apply, true) => format!("{} ", "apply*".green()),
                (Verdict::Apply, false) => format!("{}  ", "apply".green()),
                (Verdict::Maybe, true) => format!("{} ", "maybe*".yellow()),
                (Verdict::Maybe, false) => format!("{}  ", "maybe".yellow()),
                (Verdict::No, _) => format!("{}     ", "no".red()),
            }
        } else {
            let v_str = match (vr.judgement.verdict, star) {
                (Verdict::Apply, true) => "apply*",
                (Verdict::Apply, false) => "apply",
                (Verdict::Maybe, true) => "maybe*",
                (Verdict::Maybe, false) => "maybe",
                (Verdict::No, _) => "no",
            };
            format!("{:<7}", v_str)
        };

        let formatted_llm = if color {
            match vr.hint.as_ref().map(|h| h.verdict) {
                Some(Verdict::Apply) => format!("{}", "apply".green().dim()),
                Some(Verdict::Maybe) => format!("{}", "maybe".yellow().dim()),
                Some(Verdict::No) => format!("{}   ", "no".red().dim()),
                None => format!("{}    ", "-".dim()),
            }
        } else {
            match vr.hint.as_ref().map(|h| h.verdict) {
                Some(Verdict::Apply) => format!("{:<5}", "apply"),
                Some(Verdict::Maybe) => format!("{:<5}", "maybe"),
                Some(Verdict::No) => format!("{:<5}", "no"),
                None => format!("{:<5}", "-"),
            }
        };

        let year_str = if vr.judgement.year_confirmed {
            "yes"
        } else {
            "year?"
        };
        let formatted_year = format!("{:<5}", year_str);
        let trunc_company = truncate_chars(&vr.row.job.company, 20);
        let formatted_company = format!("{:<20}", trunc_company);
        let trunc_title = truncate_chars(&vr.row.job.title, 40);
        let formatted_title = format!("{:<40}", trunc_title);
        let trunc_reason = truncate_chars(&vr.judgement.reason, 60);
        let formatted_reason = format!("{:<60}", trunc_reason);

        lines.push(format!(
            "{formatted_mark} {formatted_verdict} {formatted_llm} {formatted_year} {formatted_company} {formatted_title} {formatted_reason} {}",
            vr.row.job.url
        ));
    }

    lines.join("\n")
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JsonLlm<'a> {
    pub verdict: Verdict,
    pub reason: String,
    pub facts: &'a Facts,
}

#[derive(Serialize)]
pub struct JsonOutput<'a> {
    pub verdict: Verdict,
    pub year_confirmed: bool,
    pub company: &'a str,
    pub title: &'a str,
    pub url: &'a str,
    pub reason: &'a str,
    pub status: Status,
    pub facts: Option<&'a Facts>,
    pub llm: Option<JsonLlm<'a>>,
    pub starred: bool,
    pub hidden: bool,
    pub applied_at: Option<i64>,
    pub new: bool,
    pub locations: &'a [String],
    pub closed: bool,
    pub form_checked: bool,
    pub note: Option<&'a str>,
}

/// Writes to stdout, treating a closed pipe (`scraper list | head`) as success instead of panicking.
fn write_stdout(s: &str) -> anyhow::Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    match out.write_all(s.as_bytes()).and_then(|_| out.flush()) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => Ok(other?),
    }
}

pub fn list(
    cfg: &Config,
    db_path: &Path,
    year: Option<u8>,
    verdict: Option<String>,
    all: bool,
    json: bool,
    starred: bool,
    applied: bool,
    new: bool,
) -> anyhow::Result<()> {
    let profile = if let Some(n) = year {
        if !(1..=4).contains(&n) {
            anyhow::bail!("year must be between 1 and 4, got {n}");
        }
        let mut p = cfg.profile.clone();
        p.class_year = n;
        p.expected_graduation = None;
        p
    } else {
        cfg.profile.clone()
    };

    let target_verdict = if let Some(ref v) = verdict {
        match v.to_ascii_lowercase().as_str() {
            "apply" => Some(Verdict::Apply),
            "maybe" => Some(Verdict::Maybe),
            "no" => Some(Verdict::No),
            other => anyhow::bail!("invalid verdict '{other}': expected apply, maybe, or no"),
        }
    } else {
        None
    };

    let conn = db::open(db_path)?;
    let rows = db::list_jobs(&conn)?;

    let flags = ListFlags {
        all,
        starred,
        applied,
        new,
    };

    let selected_rows = select_rows(&rows, flags);

    let mut view_rows: Vec<views::ViewRow> = selected_rows
        .into_iter()
        .map(|row| {
            let judgement = judge_row(row, &profile, cfg.season_year);
            let hint = llm_hint(row, &profile, cfg.season_year);
            views::ViewRow { row, judgement, hint }
        })
        .collect();

    let a_count = view_rows.iter().filter(|i| i.judgement.verdict == Verdict::Apply).count();
    let m_count = view_rows.iter().filter(|i| i.judgement.verdict == Verdict::Maybe).count();
    let n_count = view_rows.iter().filter(|i| i.judgement.verdict == Verdict::No).count();

    // If --verdict is given it filters; otherwise Jobs uses ApplyMaybe, while Starred/Applied/All show all verdicts
    view_rows.retain(|vr| {
        if let Some(tv) = target_verdict {
            vr.judgement.verdict == tv
        } else if starred || applied || all {
            true
        } else {
            matches!(vr.judgement.verdict, Verdict::Apply | Verdict::Maybe)
        }
    });

    if applied {
        view_rows.sort_by_key(|vr| std::cmp::Reverse(vr.row.marks.applied_at));
    } else {
        view_rows.sort_by_key(|vr| {
            (
                !vr.row.marks.starred,
                vr.judgement.verdict,
                views::llm_rank(vr),
                std::cmp::Reverse(vr.row.date_posted),
            )
        });
    }

    if json {
        let json_items: Vec<JsonOutput> = view_rows
            .iter()
            .map(|vr| JsonOutput {
                verdict: vr.judgement.verdict,
                year_confirmed: vr.judgement.year_confirmed,
                company: &vr.row.job.company,
                title: &vr.row.job.title,
                url: &vr.row.job.url,
                reason: &vr.judgement.reason,
                status: vr.row.status,
                facts: vr.row.facts.as_ref(),
                llm: vr.hint.as_ref().and_then(|h| {
                    vr.row.llm_facts.as_ref().map(|f| JsonLlm {
                        verdict: h.verdict,
                        reason: h.reason.clone(),
                        facts: f,
                    })
                }),
                starred: vr.row.marks.starred,
                hidden: vr.row.marks.hidden,
                applied_at: vr.row.marks.applied_at,
                new: vr.row.is_new,
                locations: &vr.row.locations,
                closed: views::is_closed(vr.row),
                form_checked: vr.row.form_checked,
                note: vr.row.note.as_deref(),
            })
            .collect();

        write_stdout(&format!("{}\n", serde_json::to_string_pretty(&json_items)?))?;
    } else {
        let color = std::io::stdout().is_terminal()
            && std::env::var_os("NO_COLOR").map_or(true, |v| v.is_empty());
        let table = render_table(&view_rows, color);
        write_stdout(&format!("{table}\n{a_count} apply, {m_count} maybe, {n_count} no\n"))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use crate::model::{
        Citizenship, ClassYears, Evidence, Experience, Fact, Gpa,
        NewJob, PortalPage, Provider, Source, Sponsorship,
    };

    fn profile() -> Profile {
        Profile {
            class_year: 1,
            expected_graduation: None,
            gpa: None,
            needs_sponsorship: true,
            has_prior_internship: false,
        }
    }

    fn clean() -> Facts {
        Facts {
            class_years: Fact {
                value: ClassYears::Any,
                evidence: None,
            },
            gpa: Fact {
                value: Gpa::NotMentioned,
                evidence: None,
            },
            sponsorship: Fact {
                value: Sponsorship::NotMentioned,
                evidence: None,
            },
            citizenship: Fact {
                value: Citizenship::NotMentioned,
                evidence: None,
            },
            experience: Fact {
                value: Experience::NotMentioned,
                evidence: None,
            },
        }
    }

    #[test]
    fn clean_is_apply() {
        let j = judge(Status::RulesDone, Some(&clean()), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::Apply);
        assert_eq!(j.reason, "no blockers found");
        assert!(!j.year_confirmed);
    }

    #[test]
    fn citizenship_is_no() {
        let mut f = clean();
        f.citizenship = Fact {
            value: Citizenship::Required,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "Must be a US citizen".to_string(),
            }),
        };
        let j = judge(Status::RulesDone, Some(&f), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert!(j.reason.starts_with("US citizenship/clearance required:"));
        assert!(j.reason.contains("Must be a US citizen"));
    }

    #[test]
    fn sponsorship_not_offered_only_blocks_if_needed() {
        let mut f = clean();
        f.sponsorship = Fact {
            value: Sponsorship::NotOffered,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "No CPT/OPT".to_string(),
            }),
        };
        let j = judge(Status::RulesDone, Some(&f), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert!(j.reason.starts_with("no sponsorship:"));

        let mut p = profile();
        p.needs_sponsorship = false;
        let j2 = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j2.verdict, Verdict::Apply);
    }

    #[test]
    fn asked_sponsorship_is_maybe() {
        let mut f = clean();
        f.sponsorship = Fact {
            value: Sponsorship::Asked,
            evidence: None,
        };
        let j = judge(Status::RulesDone, Some(&f), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::Maybe);
        assert!(j.reason.contains("asks about sponsorship"));
    }

    #[test]
    fn gpa_min_only_blocks_when_owner_has_gpa() {
        let mut f = clean();
        f.gpa = Fact {
            value: Gpa::Min(3.0),
            evidence: None,
        };
        let mut p = profile();
        p.gpa = None;
        let j = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j.verdict, Verdict::Maybe);
        assert_eq!(j.reason, "GPA min 3 (you have none yet)");

        p.gpa = Some(2.8);
        let j2 = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j2.verdict, Verdict::No);
        assert_eq!(j2.reason, "GPA min 3 (you: 2.8)");

        p.gpa = Some(3.5);
        let j3 = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j3.verdict, Verdict::Apply);
    }

    #[test]
    fn gpa_asked_ignored_when_profile_has_gpa() {
        let mut f = clean();
        f.gpa = Fact {
            value: Gpa::Asked,
            evidence: Some(Evidence {
                source: Source::Form,
                snippet: "what is your gpa?".to_string(),
            }),
        };

        let p_high = Profile {
            gpa: Some(4.0),
            ..profile()
        };
        let j_high = judge(Status::RulesDone, Some(&f), &p_high, 2027);
        assert_eq!(j_high.verdict, Verdict::Apply);

        let p_low = Profile {
            gpa: Some(2.5),
            ..profile()
        };
        let j_low = judge(Status::RulesDone, Some(&f), &p_low, 2027);
        assert_eq!(j_low.verdict, Verdict::Apply);

        let p_none = profile();
        let j_none = judge(Status::RulesDone, Some(&f), &p_none, 2027);
        assert_eq!(j_none.verdict, Verdict::Maybe);
        assert!(j_none.reason.contains("asks for GPA"));
    }

    #[test]
    fn year_override_changes_verdict() {
        let mut f = clean();
        let mut years = BTreeSet::new();
        years.insert(2028);
        years.insert(2029);
        f.class_years = Fact {
            value: ClassYears::Grad(years),
            evidence: None,
        };
        let mut p = profile();
        p.class_year = 1;
        let j = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert_eq!(j.reason, "class years 2028-2029 (you: 2030)");
        assert!(!j.year_confirmed);

        p.class_year = 2;
        let j2 = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j2.verdict, Verdict::Apply);
        assert!(j2.year_confirmed);
    }

    #[test]
    fn experience_rules() {
        let mut f = clean();
        f.experience = Fact {
            value: Experience::Required,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "Must have 1 internship".to_string(),
            }),
        };
        let mut p = profile();
        p.has_prior_internship = false;
        let j = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert!(j.reason.starts_with("prior experience required:"));

        p.has_prior_internship = true;
        let j2 = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j2.verdict, Verdict::Apply);

        f.experience = Fact {
            value: Experience::Preferred,
            evidence: None,
        };
        p.has_prior_internship = false;
        let j3 = judge(Status::RulesDone, Some(&f), &p, 2027);
        assert_eq!(j3.verdict, Verdict::Maybe);
        assert!(j3.reason.contains("prior experience preferred"));
    }

    #[test]
    fn unknowns_listed() {
        let f = Facts::unknown();
        let j = judge(Status::RulesDone, Some(&f), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::Maybe);
        assert_eq!(j.reason, "couldn't read the job page");

        let mut partial = clean();
        partial.gpa = Fact {
            value: Gpa::Unknown,
            evidence: None,
        };
        let j2 = judge(Status::RulesDone, Some(&partial), &profile(), 2027);
        assert_eq!(j2.verdict, Verdict::Maybe);
        assert_eq!(j2.reason, "unclear: gpa");
    }

    #[test]
    fn status_overrides() {
        let p = profile();
        let j_gone = judge(Status::Gone, None, &p, 2027);
        assert_eq!(j_gone.verdict, Verdict::No);
        assert_eq!(j_gone.reason, "posting closed");

        let j_unreadable = judge(Status::Unreadable, None, &p, 2027);
        assert_eq!(j_unreadable.verdict, Verdict::Maybe);
        assert_eq!(j_unreadable.reason, "page unreadable");

        let j_pending = judge(Status::Pending, None, &p, 2027);
        assert_eq!(j_pending.verdict, Verdict::Maybe);
        assert_eq!(j_pending.reason, "not scanned yet");

        let j_error = judge(Status::Error, None, &p, 2027);
        assert_eq!(j_error.verdict, Verdict::Maybe);
        assert_eq!(j_error.reason, "fetch failed");

        let j_no_facts = judge(Status::RulesDone, None, &p, 2027);
        assert_eq!(j_no_facts.verdict, Verdict::Maybe);
        assert_eq!(j_no_facts.reason, "no facts");
    }

    #[test]
    fn first_no_wins() {
        let mut f = clean();
        f.citizenship = Fact {
            value: Citizenship::Required,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "US citizenship required".to_string(),
            }),
        };
        f.experience = Fact {
            value: Experience::Required,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "Must have internship experience".to_string(),
            }),
        };
        let j = judge(Status::RulesDone, Some(&f), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert!(j.reason.starts_with("US citizenship/clearance required:"));
    }

    #[test]
    fn list_year_validation() {
        let toml_str = r#"
            [profile]
            class_year = 1
            needs_sponsorship = false
            has_prior_internship = false
        "#;
        let cfg = crate::config::parse(toml_str).unwrap();
        let db_path = Path::new("dummy.db");

        let err0 = list(&cfg, db_path, Some(0), None, false, false, false, false, false).unwrap_err().to_string();
        assert!(err0.contains("year must be between 1 and 4"));

        let err5 = list(&cfg, db_path, Some(5), None, false, false, false, false, false).unwrap_err().to_string();
        assert!(err5.contains("year must be between 1 and 4"));
    }

    #[test]
    fn list_verdict_validation() {
        let toml_str = r#"
            [profile]
            class_year = 1
            needs_sponsorship = false
            has_prior_internship = false
        "#;
        let cfg = crate::config::parse(toml_str).unwrap();
        let db_path = Path::new("dummy.db");

        let err = list(&cfg, db_path, None, Some("foo".to_string()), false, false, false, false, false).unwrap_err().to_string();
        assert!(err.contains("invalid verdict 'foo'"));
    }

    #[test]
    fn list_execution_table_and_json() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let toml_str = r#"
            [profile]
            class_year = 1
            needs_sponsorship = true
            has_prior_internship = false
        "#;
        let cfg = crate::config::parse(toml_str).unwrap();

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("test_list_cmd_{}", nanos));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("test.db");

        {
            let mut conn = db::open(&db_path).unwrap();
            let nj1 = NewJob {
                simplify_id: "job1".to_string(),
                company: "CleanCorp".to_string(),
                title: "SWE Intern".to_string(),
                category: "Software".to_string(),
                url: "https://example.com/job1".to_string(),
                provider: Provider::Other,
                locations: vec!["Remote".to_string()],
                date_posted: 100,
                date_updated: 100,
            };
            let nj2 = NewJob {
                simplify_id: "job2".to_string(),
                company: "NoSponsorCo".to_string(),
                title: "ML Intern".to_string(),
                category: "Software".to_string(),
                url: "https://example.com/job2".to_string(),
                provider: Provider::Other,
                locations: vec!["Remote".to_string()],
                date_posted: 101,
                date_updated: 101,
            };
            db::upsert_jobs(&mut conn, &[nj1, nj2]).unwrap();

            let page = PortalPage {
                description: "Clean job".to_string(),
                questions: vec![],
            };
            db::save_page(&conn, 1, &page, &clean()).unwrap();

            let mut no_facts = clean();
            no_facts.sponsorship = Fact {
                value: Sponsorship::NotOffered,
                evidence: Some(Evidence {
                    source: Source::Description,
                    snippet: "No sponsorship".to_string(),
                }),
            };
            db::save_page(&conn, 2, &page, &no_facts).unwrap();
        }

        // Test default table run (shows apply, hides no)
        assert!(list(&cfg, &db_path, None, None, false, false, false, false, false).is_ok());

        // Test with --all
        assert!(list(&cfg, &db_path, None, None, true, false, false, false, false).is_ok());

        // Test with --verdict no
        assert!(list(&cfg, &db_path, None, Some("no".to_string()), false, false, false, false, false).is_ok());

        // Test with --json
        assert!(list(&cfg, &db_path, None, None, false, true, false, false, false).is_ok());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    fn make_test_row(
        id: i64,
        company: &str,
        title: &str,
        active: bool,
        marks: crate::db::Marks,
        is_new: bool,
        status: Status,
    ) -> crate::db::Row {
        crate::db::Row {
            job: crate::model::Job {
                id,
                simplify_id: format!("job_{id}"),
                company: company.to_string(),
                title: title.to_string(),
                url: format!("https://example.com/job/{id}"),
                provider: Provider::Other,
            },
            status,
            facts: Some(clean()),
            llm_facts: None,
            date_posted: 100,
            active,
            marks,
            is_new,
            locations: vec![],
            asks_location: false,
            form_checked: true,
            note: None,
            audit: None,
        }
    }

    #[test]
    fn no_color_when_disabled() {
        let row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let judgement = Judgement {
            verdict: Verdict::Apply,
            reason: "no blockers found".to_string(),
            year_confirmed: true,
        };
        let view = [crate::views::ViewRow { row: &row, judgement, hint: None }];
        let out = render_table(&view, false);
        assert!(!out.contains('\x1b'));
        assert!(out.contains("apply"));
    }

    #[test]
    fn color_when_enabled() {
        let row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let judgement = Judgement {
            verdict: Verdict::Apply,
            reason: "no blockers found".to_string(),
            year_confirmed: true,
        };
        let view = [crate::views::ViewRow { row: &row, judgement, hint: None }];
        let out = render_table(&view, true);
        assert!(out.contains('\x1b'));
        assert!(out.contains("apply"));
    }

    #[test]
    fn marks_column() {
        let row1 = make_test_row(
            1,
            "Acme",
            "SWE",
            true,
            crate::db::Marks { starred: true, hidden: false, applied_at: None },
            true,
            Status::RulesDone,
        );
        let row2 = make_test_row(
            2,
            "Beta",
            "MLE",
            true,
            crate::db::Marks { starred: false, hidden: false, applied_at: Some(100) },
            false,
            Status::RulesDone,
        );
        let j1 = Judgement {
            verdict: Verdict::Apply,
            reason: "no blockers found".to_string(),
            year_confirmed: true,
        };
        let j2 = Judgement {
            verdict: Verdict::Maybe,
            reason: "not scanned yet".to_string(),
            year_confirmed: false,
        };
        let view = [
            crate::views::ViewRow { row: &row1, judgement: j1, hint: None },
            crate::views::ViewRow { row: &row2, judgement: j2, hint: None },
        ];
        let out = render_table(&view, false);
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines.len() >= 3);
        assert!(lines[1].starts_with("★N"));
        assert!(lines[2].starts_with("✓"));
    }

    #[test]
    fn hidden_excluded_by_default() {
        let normal = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let hidden = make_test_row(
            2,
            "HideCorp",
            "SWE",
            true,
            crate::db::Marks { starred: false, hidden: true, applied_at: None },
            false,
            Status::RulesDone,
        );
        let rows = [normal, hidden];

        let default_flags = ListFlags::default();
        let selected_default = select_rows(&rows, default_flags);
        assert_eq!(selected_default.len(), 1);
        assert_eq!(selected_default[0].job.simplify_id, "job_1");

        let all_flags = ListFlags { all: true, ..Default::default() };
        let selected_all = select_rows(&rows, all_flags);
        assert_eq!(selected_all.len(), 2);
    }

    #[test]
    fn applied_flag_shows_closed_posting() {
        let applied_closed = make_test_row(
            1,
            "OldCorp",
            "SWE",
            false,
            crate::db::Marks { starred: false, hidden: false, applied_at: Some(100) },
            false,
            Status::Gone,
        );
        let rows = [applied_closed];
        let flags = ListFlags { applied: true, ..Default::default() };
        let selected = select_rows(&rows, flags);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].job.simplify_id, "job_1");
    }

    #[test]
    fn json_has_new_fields() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let toml_str = r#"
            [profile]
            class_year = 1
            needs_sponsorship = false
            has_prior_internship = false
        "#;
        let cfg = crate::config::parse(toml_str).unwrap();

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("test_json_fields_{}", nanos));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("test.db");

        {
            let mut conn = db::open(&db_path).unwrap();
            let nj1 = NewJob {
                simplify_id: "job1".to_string(),
                company: "CleanCorp".to_string(),
                title: "SWE Intern".to_string(),
                category: "Software".to_string(),
                url: "https://example.com/job1".to_string(),
                provider: Provider::Other,
                locations: vec!["Remote".to_string()],
                date_posted: 100,
                date_updated: 100,
            };
            db::upsert_jobs(&mut conn, &[nj1]).unwrap();
            db::set_marks(
                &conn,
                1,
                crate::db::Marks {
                    starred: true,
                    hidden: false,
                    applied_at: Some(12345),
                },
            )
            .unwrap();
        }

        assert!(list(&cfg, &db_path, None, None, false, true, false, true, false).is_ok());

        let conn = db::open(&db_path).unwrap();
        let rows = db::list_jobs(&conn).unwrap();
        let flags = ListFlags { applied: true, ..Default::default() };
        let selected = select_rows(&rows, flags);
        let j = judge(selected[0].status, selected[0].facts.as_ref(), &cfg.profile, cfg.season_year);
        let view_row = crate::views::ViewRow { row: selected[0], judgement: j, hint: None };
        let json_val = serde_json::to_value(&JsonOutput {
            verdict: view_row.judgement.verdict,
            year_confirmed: view_row.judgement.year_confirmed,
            company: &view_row.row.job.company,
            title: &view_row.row.job.title,
            url: &view_row.row.job.url,
            reason: &view_row.judgement.reason,
            status: view_row.row.status,
            facts: view_row.row.facts.as_ref(),
            llm: None,
            starred: view_row.row.marks.starred,
            hidden: view_row.row.marks.hidden,
            applied_at: view_row.row.marks.applied_at,
            new: view_row.row.is_new,
            locations: &view_row.row.locations,
            closed: views::is_closed(view_row.row),
            form_checked: view_row.row.form_checked,
            note: view_row.row.note.as_deref(),
        })
        .unwrap();

        assert!(json_val.get("starred").is_some());
        assert!(json_val.get("hidden").is_some());
        assert!(json_val.get("applied_at").is_some());
        assert!(json_val.get("new").is_some());

        assert!(json_val.get("verdict").is_some());
        assert!(json_val.get("year_confirmed").is_some());
        assert!(json_val.get("company").is_some());
        assert!(json_val.get("title").is_some());
        assert!(json_val.get("url").is_some());
        assert!(json_val.get("reason").is_some());
        assert!(json_val.get("status").is_some());
        assert!(json_val.get("facts").is_some());

        assert_eq!(json_val["starred"], true);
        assert_eq!(json_val["hidden"], false);
        assert_eq!(json_val["applied_at"], 12345);
        assert_eq!(json_val["new"], false);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn json_has_locations() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let toml_str = r#"
            [profile]
            class_year = 1
            needs_sponsorship = false
            has_prior_internship = false
        "#;
        let cfg = crate::config::parse(toml_str).unwrap();

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("test_json_locations_{}", nanos));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("test.db");

        {
            let mut conn = db::open(&db_path).unwrap();
            let nj1 = NewJob {
                simplify_id: "job1".to_string(),
                company: "CleanCorp".to_string(),
                title: "SWE Intern".to_string(),
                category: "Software".to_string(),
                url: "https://example.com/job1".to_string(),
                provider: Provider::Other,
                locations: vec!["SF".to_string(), "NYC".to_string()],
                date_posted: 100,
                date_updated: 100,
            };
            db::upsert_jobs(&mut conn, &[nj1]).unwrap();
        }

        let conn = db::open(&db_path).unwrap();
        let rows = db::list_jobs(&conn).unwrap();
        let flags = ListFlags { all: true, ..Default::default() };
        let selected = select_rows(&rows, flags);
        let j = judge(selected[0].status, selected[0].facts.as_ref(), &cfg.profile, cfg.season_year);
        let view_row = crate::views::ViewRow { row: selected[0], judgement: j, hint: None };
        let json_val = serde_json::to_value(&JsonOutput {
            verdict: view_row.judgement.verdict,
            year_confirmed: view_row.judgement.year_confirmed,
            company: &view_row.row.job.company,
            title: &view_row.row.job.title,
            url: &view_row.row.job.url,
            reason: &view_row.judgement.reason,
            status: view_row.row.status,
            facts: view_row.row.facts.as_ref(),
            llm: None,
            starred: view_row.row.marks.starred,
            hidden: view_row.row.marks.hidden,
            applied_at: view_row.row.marks.applied_at,
            new: view_row.row.is_new,
            locations: &view_row.row.locations,
            closed: views::is_closed(view_row.row),
            form_checked: view_row.row.form_checked,
            note: view_row.row.note.as_deref(),
        })
        .unwrap();

        assert_eq!(
            json_val.get("locations").and_then(|v| v.as_array()),
            Some(&vec![serde_json::json!("SF"), serde_json::json!("NYC")])
        );
        assert!(json_val.get("company").is_some());
        assert!(json_val.get("title").is_some());
        assert!(json_val.get("url").is_some());
        assert!(json_val.get("verdict").is_some());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn list_marks_closed() {
        let row = make_test_row(
            1,
            "Acme",
            "SWE",
            true,
            crate::db::Marks { starred: false, hidden: false, applied_at: Some(100) },
            false,
            Status::Gone,
        );
        let j = Judgement {
            verdict: Verdict::No,
            reason: "posting closed".to_string(),
            year_confirmed: false,
        };
        let view = [crate::views::ViewRow { row: &row, judgement: j, hint: None }];
        let out = render_table(&view, false);
        let line = out.lines().nth(1).unwrap();
        assert!(line.starts_with("✓✗"));
    }

    #[test]
    fn json_has_closed() {
        let row = make_test_row(
            1,
            "Acme",
            "SWE",
            true,
            crate::db::Marks::default(),
            false,
            Status::Gone,
        );
        let j = Judgement {
            verdict: Verdict::No,
            reason: "posting closed".to_string(),
            year_confirmed: false,
        };
        let view_row = crate::views::ViewRow { row: &row, judgement: j, hint: None };
        let json_val = serde_json::to_value(&JsonOutput {
            verdict: view_row.judgement.verdict,
            year_confirmed: view_row.judgement.year_confirmed,
            company: &view_row.row.job.company,
            title: &view_row.row.job.title,
            url: &view_row.row.job.url,
            reason: &view_row.judgement.reason,
            status: view_row.row.status,
            facts: view_row.row.facts.as_ref(),
            llm: None,
            starred: view_row.row.marks.starred,
            hidden: view_row.row.marks.hidden,
            applied_at: view_row.row.marks.applied_at,
            new: view_row.row.is_new,
            locations: &view_row.row.locations,
            closed: views::is_closed(view_row.row),
            form_checked: view_row.row.form_checked,
            note: view_row.row.note.as_deref(),
        })
        .unwrap();

        assert_eq!(json_val["closed"], true);
    }

    #[test]
    fn llm_hint_cases() {
        let p = profile(); // class_year 1, expected_graduation None, 2027 season -> grad 2030

        // (a) llm_facts None gives None
        let mut row_a = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row_a.facts = Some(Facts::unknown());
        row_a.llm_facts = None;
        assert_eq!(llm_hint(&row_a, &p, 2027), None);

        // (b) llm class_years Grad{2027,2028} with rules Unknown gives Some, verdict No
        let mut row_b = make_test_row(2, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row_b.facts = Some(Facts::unknown());
        let mut llm_b = Facts::unknown();
        let mut years_b = BTreeSet::new();
        years_b.insert(2027);
        years_b.insert(2028);
        llm_b.class_years = Fact {
            value: ClassYears::Grad(years_b),
            evidence: Some(Evidence {
                source: Source::Llm,
                snippet: "2027-2028 grads".to_string(),
            }),
        };
        row_b.llm_facts = Some(llm_b);
        let hint_b = llm_hint(&row_b, &p, 2027).expect("expected hint");
        assert_eq!(hint_b.verdict, Verdict::No);
        assert_eq!(hint_b.reason, "class years 2027-2028 (you: 2030)");

        // (c) llm citizenship NotMentioned and every other rules fact clear gives Some, verdict Apply
        let mut row_c = make_test_row(3, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let mut rules_c = clean();
        rules_c.citizenship = Fact {
            value: Citizenship::Unknown,
            evidence: None,
        };
        row_c.facts = Some(rules_c);
        let mut llm_c = Facts::unknown();
        llm_c.citizenship = Fact {
            value: Citizenship::NotMentioned,
            evidence: Some(Evidence {
                source: Source::Llm,
                snippet: "no mention".to_string(),
            }),
        };
        row_c.llm_facts = Some(llm_c);
        let hint_c = llm_hint(&row_c, &p, 2027).expect("expected hint");
        assert_eq!(hint_c.verdict, Verdict::Apply);
        assert_eq!(hint_c.reason, "no blockers found");

        // (d) the same as (b) but active = false gives None
        let mut row_d = row_b.clone();
        row_d.active = false;
        assert_eq!(llm_hint(&row_d, &p, 2027), None);

        // (e) llm_facts = Facts::unknown() gives None
        let mut row_e = row_b.clone();
        row_e.llm_facts = Some(Facts::unknown());
        assert_eq!(llm_hint(&row_e, &p, 2027), None);
    }

    #[test]
    fn render_table_llm_column() {
        let row1 = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let row2 = make_test_row(2, "Beta", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let j1 = Judgement {
            verdict: Verdict::Maybe,
            reason: "unclear: sponsorship".to_string(),
            year_confirmed: false,
        };
        let j2 = Judgement {
            verdict: Verdict::Maybe,
            reason: "unclear: sponsorship".to_string(),
            year_confirmed: false,
        };
        let h1 = Judgement {
            verdict: Verdict::No,
            reason: "no sponsorship".to_string(),
            year_confirmed: false,
        };
        let view = [
            crate::views::ViewRow { row: &row1, judgement: j1, hint: Some(h1) },
            crate::views::ViewRow { row: &row2, judgement: j2, hint: None },
        ];
        let out = render_table(&view, false);
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines[0].contains("VERDICT LLM   YEAR"));
        assert!(lines[1].contains("maybe   no    year?"));
        assert!(lines[2].contains("maybe   -     year?"));
    }

    #[test]
    fn json_has_llm_key() {
        let mut row_hint = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let mut llm_facts = Facts::unknown();
        let mut years = BTreeSet::new();
        years.insert(2027);
        years.insert(2028);
        llm_facts.class_years = Fact {
            value: ClassYears::Grad(years),
            evidence: Some(Evidence {
                source: Source::Llm,
                snippet: "2027-2028".to_string(),
            }),
        };
        row_hint.llm_facts = Some(llm_facts.clone());

        let j_maybe = Judgement {
            verdict: Verdict::Maybe,
            reason: "unclear: class_years".to_string(),
            year_confirmed: false,
        };
        let hint_no = Judgement {
            verdict: Verdict::No,
            reason: "class years 2027-2028 (you: 2030)".to_string(),
            year_confirmed: false,
        };
        let vr_hint = crate::views::ViewRow {
            row: &row_hint,
            judgement: j_maybe.clone(),
            hint: Some(hint_no),
        };

        let json_hint = serde_json::to_value(&JsonOutput {
            verdict: vr_hint.judgement.verdict,
            year_confirmed: vr_hint.judgement.year_confirmed,
            company: &vr_hint.row.job.company,
            title: &vr_hint.row.job.title,
            url: &vr_hint.row.job.url,
            reason: &vr_hint.judgement.reason,
            status: vr_hint.row.status,
            facts: vr_hint.row.facts.as_ref(),
            llm: vr_hint.hint.as_ref().and_then(|h| {
                vr_hint.row.llm_facts.as_ref().map(|f| JsonLlm {
                    verdict: h.verdict,
                    reason: h.reason.clone(),
                    facts: f,
                })
            }),
            starred: vr_hint.row.marks.starred,
            hidden: vr_hint.row.marks.hidden,
            applied_at: vr_hint.row.marks.applied_at,
            new: vr_hint.row.is_new,
            locations: &vr_hint.row.locations,
            closed: views::is_closed(vr_hint.row),
            form_checked: vr_hint.row.form_checked,
            note: vr_hint.row.note.as_deref(),
        }).unwrap();

        assert_eq!(json_hint["llm"]["verdict"], "no");
        assert_eq!(json_hint["llm"]["reason"], "class years 2027-2028 (you: 2030)");
        assert!(json_hint["llm"]["facts"]["class_years"].is_object());

        let row_none = make_test_row(2, "Beta", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let vr_none = crate::views::ViewRow {
            row: &row_none,
            judgement: j_maybe,
            hint: None,
        };
        let json_none = serde_json::to_value(&JsonOutput {
            verdict: vr_none.judgement.verdict,
            year_confirmed: vr_none.judgement.year_confirmed,
            company: &vr_none.row.job.company,
            title: &vr_none.row.job.title,
            url: &vr_none.row.job.url,
            reason: &vr_none.judgement.reason,
            status: vr_none.row.status,
            facts: vr_none.row.facts.as_ref(),
            llm: vr_none.hint.as_ref().and_then(|h| {
                vr_none.row.llm_facts.as_ref().map(|f| JsonLlm {
                    verdict: h.verdict,
                    reason: h.reason.clone(),
                    facts: f,
                })
            }),
            starred: vr_none.row.marks.starred,
            hidden: vr_none.row.marks.hidden,
            applied_at: vr_none.row.marks.applied_at,
            new: vr_none.row.is_new,
            locations: &vr_none.row.locations,
            closed: views::is_closed(vr_none.row),
            form_checked: vr_none.row.form_checked,
            note: vr_none.row.note.as_deref(),
        }).unwrap();

        assert!(json_none["llm"].is_null());
    }

    #[test]
    fn test_judge_row_note_overrides_apply() {
        let mut row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row.note = Some("too far away".to_string());
        let j = judge_row(&row, &profile(), 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert_eq!(j.reason, "your note: too far away");
        assert!(!j.year_confirmed);
    }

    #[test]
    fn test_judge_row_note_overrides_gone() {
        let mut row = make_test_row(1, "Acme", "SWE", false, crate::db::Marks::default(), false, Status::Gone);
        row.note = Some("closed early".to_string());
        let j = judge_row(&row, &profile(), 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert_eq!(j.reason, "your note: closed early");
        assert!(!j.year_confirmed);
    }

    #[test]
    fn test_judge_row_whitespace_note_ignored() {
        let mut row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row.note = Some("   \t  ".to_string());
        let j = judge_row(&row, &profile(), 2027);
        assert_eq!(j.verdict, Verdict::Apply);
        assert_eq!(j.reason, "no blockers found");

        row.note = None;
        let j2 = judge_row(&row, &profile(), 2027);
        assert_eq!(j2.verdict, Verdict::Apply);
        assert_eq!(j2.reason, "no blockers found");
    }

    #[test]
    fn test_shows_unchecked_star_cases() {
        let mut row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row.form_checked = false;
        let j_apply = Judgement { verdict: Verdict::Apply, reason: "clean".into(), year_confirmed: true };
        let j_maybe = Judgement { verdict: Verdict::Maybe, reason: "unclear".into(), year_confirmed: false };
        let j_no = Judgement { verdict: Verdict::No, reason: "blocked".into(), year_confirmed: false };

        // 1. Apply + RulesDone + form_checked=false -> true
        assert!(shows_unchecked_star(&row, &j_apply));

        // 2. Maybe + LlmDone + form_checked=false -> true
        row.status = Status::LlmDone;
        assert!(shows_unchecked_star(&row, &j_maybe));

        // 3. Apply + RulesDone + form_checked=true -> false
        row.status = Status::RulesDone;
        row.form_checked = true;
        assert!(!shows_unchecked_star(&row, &j_apply));

        // 4. No + RulesDone + form_checked=false -> false
        row.form_checked = false;
        assert!(!shows_unchecked_star(&row, &j_no));

        // 5. Pending -> false
        row.status = Status::Pending;
        assert!(!shows_unchecked_star(&row, &j_apply));

        // 6. Unreadable -> false
        row.status = Status::Unreadable;
        assert!(!shows_unchecked_star(&row, &j_maybe));

        // 7. Error -> false
        row.status = Status::Error;
        assert!(!shows_unchecked_star(&row, &j_maybe));

        // 8. Gone -> false
        row.status = Status::Gone;
        assert!(!shows_unchecked_star(&row, &j_no));

        // 9. Note present -> false
        row.status = Status::RulesDone;
        row.note = Some("note".into());
        assert!(!shows_unchecked_star(&row, &j_apply));
    }

    #[test]
    fn test_render_table_star_verdict() {
        let mut row1 = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row1.form_checked = false;
        let mut row2 = make_test_row(2, "Beta", "MLE", true, crate::db::Marks::default(), false, Status::LlmDone);
        row2.form_checked = false;
        let mut row3 = make_test_row(3, "Gamma", "SRE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row3.form_checked = true;

        let j1 = Judgement { verdict: Verdict::Apply, reason: "ok".into(), year_confirmed: true };
        let j2 = Judgement { verdict: Verdict::Maybe, reason: "ask".into(), year_confirmed: false };
        let j3 = Judgement { verdict: Verdict::Apply, reason: "ok".into(), year_confirmed: true };

        let view = [
            crate::views::ViewRow { row: &row1, judgement: j1, hint: None },
            crate::views::ViewRow { row: &row2, judgement: j2, hint: None },
            crate::views::ViewRow { row: &row3, judgement: j3, hint: None },
        ];

        let out = render_table(&view, false);
        assert!(out.contains("apply*"));
        assert!(out.contains("maybe*"));
        assert!(out.contains("apply  "));

        let out_color = render_table(&view, true);
        assert!(out_color.contains("apply*"));
        assert!(out_color.contains("maybe*"));
    }

    #[test]
    fn test_json_has_form_checked_and_note() {
        let mut row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row.form_checked = true;
        row.note = Some("custom note".to_string());

        let j = judge_row(&row, &profile(), 2027);
        let view_row = crate::views::ViewRow { row: &row, judgement: j, hint: None };
        let json_val = serde_json::to_value(&JsonOutput {
            verdict: view_row.judgement.verdict,
            year_confirmed: view_row.judgement.year_confirmed,
            company: &view_row.row.job.company,
            title: &view_row.row.job.title,
            url: &view_row.row.job.url,
            reason: &view_row.judgement.reason,
            status: view_row.row.status,
            facts: view_row.row.facts.as_ref(),
            llm: None,
            starred: view_row.row.marks.starred,
            hidden: view_row.row.marks.hidden,
            applied_at: view_row.row.marks.applied_at,
            new: view_row.row.is_new,
            locations: &view_row.row.locations,
            closed: views::is_closed(view_row.row),
            form_checked: view_row.row.form_checked,
            note: view_row.row.note.as_deref(),
        }).unwrap();

        assert_eq!(json_val["form_checked"], true);
        assert_eq!(json_val["note"], "custom note");

        let mut row2 = row.clone();
        row2.form_checked = false;
        row2.note = None;
        let view_row2 = crate::views::ViewRow { row: &row2, judgement: view_row.judgement.clone(), hint: None };
        let json_val2 = serde_json::to_value(&JsonOutput {
            verdict: view_row2.judgement.verdict,
            year_confirmed: view_row2.judgement.year_confirmed,
            company: &view_row2.row.job.company,
            title: &view_row2.row.job.title,
            url: &view_row2.row.job.url,
            reason: &view_row2.judgement.reason,
            status: view_row2.row.status,
            facts: view_row2.row.facts.as_ref(),
            llm: None,
            starred: view_row2.row.marks.starred,
            hidden: view_row2.row.marks.hidden,
            applied_at: view_row2.row.marks.applied_at,
            new: view_row2.row.is_new,
            locations: &view_row2.row.locations,
            closed: views::is_closed(view_row2.row),
            form_checked: view_row2.row.form_checked,
            note: view_row2.row.note.as_deref(),
        }).unwrap();

        assert_eq!(json_val2["form_checked"], false);
        assert!(json_val2["note"].is_null());
    }

    #[test]
    fn high_school_is_no() {
        let mut f = clean();
        f.class_years = Fact {
            value: ClassYears::HighSchool,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "this role is intended for current high school students".to_string(),
            }),
        };
        let j = judge(Status::RulesDone, Some(&f), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert_eq!(
            j.reason,
            r#"high school students only: "this role is intended for current high school students""#
        );
        assert!(!j.year_confirmed);
    }

    #[test]
    fn grad_school_is_no() {
        let mut f = clean();
        f.class_years = Fact {
            value: ClassYears::GradSchool,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "currently pursuing a master's degree in computer science".to_string(),
            }),
        };
        let j = judge(Status::RulesDone, Some(&f), &profile(), 2027);
        assert_eq!(j.verdict, Verdict::No);
        assert_eq!(
            j.reason,
            r#"grad students only: "currently pursuing a master's degree in computer science""#
        );
        assert!(!j.year_confirmed);
    }

    #[test]
    fn judge_row_audit_flags_apply_and_preserves_year_confirmed() {
        let mut row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        let long_quote = format!("Must hold a Master's degree {}", "x".repeat(250));
        row.audit = Some(vec![AuditReq {
            kind: AuditKind::DegreeLevel,
            quote: long_quote,
            reason: "Master's required".into(),
        }]);

        let j_unconfirmed = judge_row(&row, &profile(), 2027);
        assert_eq!(j_unconfirmed.verdict, Verdict::Maybe);
        assert!(!j_unconfirmed.year_confirmed);
        assert!(j_unconfirmed.reason.starts_with(r#"AI flag: Master's required: "Must hold a Master's degree "#));
        // Snippet inside quotes is capped at 200 chars
        let quote_part = j_unconfirmed.reason.split('"').nth(1).unwrap();
        assert_eq!(quote_part.chars().count(), 200);

        let mut facts_grad = clean();
        facts_grad.class_years = Fact {
            value: ClassYears::Grad(BTreeSet::from([2030])),
            evidence: None,
        };
        row.facts = Some(facts_grad);
        let j_confirmed = judge_row(&row, &profile(), 2027);
        assert_eq!(j_confirmed.verdict, Verdict::Maybe);
        assert!(j_confirmed.year_confirmed);
    }

    #[test]
    fn judge_row_audit_leaves_no_and_maybe_untouched() {
        let req = vec![AuditReq {
            kind: AuditKind::DegreeLevel,
            quote: "Must hold a Master's degree".into(),
            reason: "Master's required".into(),
        }];

        // 1. Rule blocker -> No
        let mut f_no = clean();
        f_no.citizenship = Fact {
            value: Citizenship::Required,
            evidence: Some(Evidence {
                source: Source::Description,
                snippet: "US citizen only".into(),
            }),
        };
        let mut row_no = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row_no.facts = Some(f_no);
        row_no.audit = Some(req.clone());
        let j_no = judge_row(&row_no, &profile(), 2027);
        assert_eq!(j_no.verdict, Verdict::No);
        assert!(!j_no.reason.contains("AI flag"));

        // 2. Gone -> No
        let mut row_gone = make_test_row(2, "Acme", "SWE", false, crate::db::Marks::default(), false, Status::Gone);
        row_gone.audit = Some(req.clone());
        let j_gone = judge_row(&row_gone, &profile(), 2027);
        assert_eq!(j_gone.verdict, Verdict::No);
        assert_eq!(j_gone.reason, "posting closed");

        // 3. Note -> No
        let mut row_note = make_test_row(3, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row_note.note = Some("bad pay".into());
        row_note.audit = Some(req.clone());
        let j_note = judge_row(&row_note, &profile(), 2027);
        assert_eq!(j_note.verdict, Verdict::No);
        assert_eq!(j_note.reason, "your note: bad pay");

        // 4. Unknown fact -> Maybe (untouched)
        let mut f_maybe = clean();
        f_maybe.gpa.value = Gpa::Unknown;
        let mut row_maybe = make_test_row(4, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row_maybe.facts = Some(f_maybe);
        row_maybe.audit = Some(req.clone());
        let j_maybe = judge_row(&row_maybe, &profile(), 2027);
        assert_eq!(j_maybe.verdict, Verdict::Maybe);
        assert_eq!(j_maybe.reason, "unclear: gpa");

        // 5. Sponsorship::Asked -> Maybe (untouched)
        let mut f_asked = clean();
        f_asked.sponsorship.value = Sponsorship::Asked;
        let mut row_asked = make_test_row(5, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);
        row_asked.facts = Some(f_asked);
        row_asked.audit = Some(req);
        let j_asked = judge_row(&row_asked, &profile(), 2027);
        assert_eq!(j_asked.verdict, Verdict::Maybe);
        assert_eq!(j_asked.reason, "asks about sponsorship");
    }

    #[test]
    fn judge_row_audit_profile_filters() {
        let mut row = make_test_row(1, "Acme", "SWE", true, crate::db::Marks::default(), false, Status::RulesDone);

        // CitizenshipOrAuthorization
        row.audit = Some(vec![AuditReq {
            kind: AuditKind::CitizenshipOrAuthorization,
            quote: "Must be authorized to work without sponsorship".into(),
            reason: "no sponsorship".into(),
        }]);
        let mut p = profile();
        p.needs_sponsorship = false;
        assert_eq!(judge_row(&row, &p, 2027).verdict, Verdict::Apply);
        p.needs_sponsorship = true;
        assert_eq!(judge_row(&row, &p, 2027).verdict, Verdict::Maybe);

        // Gpa 3.0 vs 4.0
        row.audit = Some(vec![AuditReq {
            kind: AuditKind::Gpa,
            quote: "Minimum 3.0 GPA required".into(),
            reason: "3.0 GPA".into(),
        }]);
        p.gpa = Some(4.0);
        assert_eq!(judge_row(&row, &p, 2027).verdict, Verdict::Apply);

        // Gpa 3.5 vs None / 3.2
        row.audit = Some(vec![AuditReq {
            kind: AuditKind::Gpa,
            quote: "Minimum 3.5 GPA required".into(),
            reason: "3.5 GPA".into(),
        }]);
        p.gpa = None;
        assert_eq!(judge_row(&row, &p, 2027).verdict, Verdict::Maybe);
        p.gpa = Some(3.2);
        assert_eq!(judge_row(&row, &p, 2027).verdict, Verdict::Maybe);

        // Experience
        row.audit = Some(vec![AuditReq {
            kind: AuditKind::Experience,
            quote: "Prior industry internship required".into(),
            reason: "prior internship".into(),
        }]);
        p.has_prior_internship = true;
        assert_eq!(judge_row(&row, &p, 2027).verdict, Verdict::Apply);
        p.has_prior_internship = false;
        assert_eq!(judge_row(&row, &p, 2027).verdict, Verdict::Maybe);

        // DegreeLevel, Graduation, ClassStanding, Other always apply
        for kind in [
            AuditKind::DegreeLevel,
            AuditKind::Graduation,
            AuditKind::ClassStanding,
            AuditKind::Other,
        ] {
            row.audit = Some(vec![AuditReq {
                kind,
                quote: "Some hard requirement text".into(),
                reason: "blocked".into(),
            }]);
            let p_all_good = Profile {
                class_year: 1,
                expected_graduation: None,
                gpa: Some(4.0),
                needs_sponsorship: false,
                has_prior_internship: true,
            };
            assert_eq!(judge_row(&row, &p_all_good, 2027).verdict, Verdict::Maybe);
        }
    }
}
