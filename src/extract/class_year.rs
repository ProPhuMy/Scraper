use std::collections::BTreeSet;
use std::sync::LazyLock;
use regex::Regex;

use crate::extract::{ev, Input};
use crate::model::{ClassYears, Evidence, Fact, Source};

static RISING_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\brising\s+(?:(?:college|undergraduate|undergrad|university)\s+)?(freshm[ea]n\w*|sophomore\w*|junior\w*|senior\w*)\b").expect("valid regex")
});

static RISING_NEXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:\s*,\s*(?:or|and)\s*|\s*,\s*|\s+(?:or|and)\s*|\s*/\s*)(freshm[ea]n\w*|sophomore\w*|junior\w*|senior\w*)\b").expect("valid regex")
});

static FRESHMAN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bfreshm[ea]n\w*\b").expect("valid regex")
});

static SOPHOMORE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bsophomore\w*\b").expect("valid regex")
});

static JUNIORS_PLURAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bjuniors\b").expect("valid regex")
});

static JUNIOR_CONTEXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bjunior\s+(?:year|standing|student)s?\b").expect("valid regex")
});

static JUNIOR_BARE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bjuniors?\b").expect("valid regex")
});

static SENIORS_PLURAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bseniors\b").expect("valid regex")
});

static SENIOR_CONTEXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bsenior\s+(?:year|standing|student)s?\b").expect("valid regex")
});

static SENIOR_BARE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bseniors?\b").expect("valid regex")
});

static SINGULAR_STANDING_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(junior|senior)\b").expect("valid regex")
});

static WORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\w+").expect("valid regex")
});

static ROLE_WORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:developers?|engineers?|leaders?|leadership|design|management|managers?|staff|executives?|directors?|analysts?|scientists?|consultants?|associates?|vice|team|colleagues|professionals?|partners?|mentors?|members?|employees?|roles?|positions?|citizens?)$")
        .expect("valid regex")
});

static FIRST_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:first|1st)[- ]year\b").expect("valid regex")
});

static SECOND_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:second|2nd)[- ]year\b").expect("valid regex")
});

static THIRD_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:third|3rd)[- ]year\b").expect("valid regex")
});

static FOURTH_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:fourth|4th|final)[- ]year\b").expect("valid regex")
});

static ACADEMIC_CONTEXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(students?|undergrads?|undergraduate\w*|college\w*|university\w*|degree\w*|bachelor\w*|class\w*|enrolled)\b").expect("valid regex")
});

static GRAD_SENTENCE_TRIGGER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bgraduat|class of").expect("valid regex")
});

static BETWEEN_YEARS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bbetween\b([^.]*?)\b(20\d\d)\b([^.]*?)\band\b([^.]*?)\b(20\d\d)\b").expect("valid regex")
});

static RANGE_YEARS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(20\d\d)\s*(?:-|to)\s*(20\d\d)\b").expect("valid regex")
});

static LATER_YEARS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:(20\d\d)\s*(?:\+|or\s+(?:later|after))|(?:(?:in|on)\s+)?or\s+after\s+(?:[a-z]+\s+)?(20\d\d))\b")
        .expect("valid regex")
});

static EARLIER_YEARS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:before\s+(20\d\d)|(20\d\d)\s+or\s+earlier)\b").expect("valid regex")
});

static FOUR_DIGIT_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(20\d\d)\b").expect("valid regex")
});

static EXPLICIT_ANY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(all class years|all years|any year|all levels)\b").expect("valid regex")
});

static FORM_QUESTION_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(graduat|school year|year in school|class standing|academic standing|academic year|class year)").expect("valid regex")
});

static TITLE_PROGRAM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(explore|step)\b|freshm[ea]n\s*/\s*sophomore").expect("valid regex")
});

static PREFERENCE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(preferred|preference|preferably|ideal|ideally|a plus|desired|nice to have|typically|usually|generally|encouraged|equivalent\s+(?:\w+\s+)?experience)\b").expect("valid regex")
});

static PAREN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\([^()]*\)").expect("valid regex")
});

static EXCLUSION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(will not be considered|won't be considered|are not eligible|is not eligible|not be eligible|ineligible)\b").expect("valid regex")
});

static OTHER_KEYWORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bfreshm[ea]n\w*|\bsophomore\w*|\bgraduat|class of").expect("valid regex")
});

static HS_MENTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bhigh[- ]school\b").expect("valid regex")
});

static HS_ONLY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(intended for|open to|open only to|only open to|only for|limited to|restricted to|reserved for|must be(?: a)?|are you a|you are a|currently enrolled in)\s+(?:(?:current|currently enrolled|rising|exceptional)\s+)?high[- ]school\b|\bhigh[- ]school\s+(?:students?|seniors?|juniors?)\s+only\b")
        .expect("valid regex")
});

static HS_TITLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\(high[- ]school\)|\bhigh[- ]school\s+(?:interns?|internship|students?|trainee)\b")
        .expect("valid regex")
});

static HS_COLLEGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(college|university|undergrad\w*|post-?secondary|bachelor\w*|recent graduates?|graduate students?)\b")
        .expect("valid regex")
});

static HS_CREDENTIAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bhigh[- ]school\s+(?:graduate|graduates|diploma|degree|education|equivalen\w*|completion|gpa)\b")
        .expect("valid regex")
});

static GRAD_TITLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(ph\.?\s?d|doctoral|master'?s)\b").expect("valid regex")
});

static GRAD_REQ_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:currently\s+|actively\s+)?(?:pursuing|enrolled\s+(?:in|as)|working\s+towards?|matriculat\w*\s+in|candidate\s+for)\b.{0,60}?\b(?:ph\.?\s?d|doctoral|doctorate|master'?s|graduate\s+(?:degree|program|student|school|study)|advanced\s+degrees?)\b")
        .expect("valid regex")
});

static GRAD_UNDERGRAD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(bachelor\w*|undergrad\w*|b\.?s\.?|b\.?a\.?|bs/ms|freshm[ea]n\w*|sophomores?|rising\s+(?:junior|senior)s?|juniors?\s+(?:or|and)\s+seniors?)\b")
        .expect("valid regex")
});

static GRAD_PAY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\$|\bhourly\b|\bsalary\b|\bpay\b|\bcompensation\b|\brate\b|\bwage")
        .expect("valid regex")
});

static COMPLETED_LEAD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:at least|a minimum of|minimum of|minimum|completed?|completion of|finished)\b")
        .expect("valid regex")
});

static COMPLETED_COUNT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^.{0,30}?\b(\d|one|two|three|four)\+?\s+(?:full[- ]time\s+)?(years?|semesters?|quarters?)\b")
        .expect("valid regex")
});

static COMPLETED_EDU_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^.{0,60}?\b(?:college|university|undergrad\w*|coursework|education|study|studies|school|toward|towards|degree|bachelor\w*)\b")
        .expect("valid regex")
});

fn strip_preferred_parens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in PAREN_RE.find_iter(text) {
        out.push_str(&text[last..m.start()]);
        let after = &text[m.end()..];
        if !(PREFERENCE_RE.is_match(m.as_str()) && WORD_RE.is_match(after)) {
            out.push_str(m.as_str());
        }
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

fn sentence_years(sent: &str, season_year: u16) -> BTreeSet<u16> {
    let mut years = BTreeSet::new();
    if GRAD_SENTENCE_TRIGGER_RE.is_match(sent) && !HS_MENTION_RE.is_match(sent) {
        years.extend(parse_grad_years(sent, season_year));
    }
    years.extend(extract_standing_years(sent, season_year, true));
    years.extend(completed_years(sent, season_year));
    years
}

fn high_school_only(text: &str) -> bool {
    HS_ONLY_RE.is_match(text)
        && !HS_COLLEGE_RE.is_match(text)
        && !HS_CREDENTIAL_RE.is_match(text)
}

fn grad_school_only(text: &str) -> bool {
    let clean = strip_preferred_parens(text);
    if !GRAD_REQ_RE.is_match(&clean) {
        return false;
    }
    if PREFERENCE_RE.is_match(&clean)
        || EXCLUSION_RE.is_match(&clean)
        || GRAD_PAY_RE.is_match(&clean)
        || clean.contains("unless")
        || clean.contains("or equivalent")
        || clean.ends_with('?')
        || clean.contains("are you")
    {
        return false;
    }
    true
}

fn rising_standing_year(target: &str, season_year: u16) -> Option<u16> {
    let lower = target.to_lowercase();
    if lower.starts_with("sophomore") {
        Some(season_year + 3)
    } else if lower.starts_with("junior") {
        Some(season_year + 2)
    } else if lower.starts_with("senior") {
        Some(season_year + 1)
    } else if lower.starts_with("freshm") {
        Some(season_year + 4)
    } else {
        None
    }
}

fn count_standing_kinds(text: &str) -> usize {
    let mut count = 0;
    if FRESHMAN_RE.is_match(text) {
        count += 1;
    }
    if SOPHOMORE_RE.is_match(text) {
        count += 1;
    }
    if JUNIORS_PLURAL_RE.is_match(text) || JUNIOR_CONTEXT_RE.is_match(text) {
        count += 1;
    }
    if SENIORS_PLURAL_RE.is_match(text) || SENIOR_CONTEXT_RE.is_match(text) {
        count += 1;
    }
    count
}

fn has_student_context(text: &str) -> bool {
    ACADEMIC_CONTEXT_RE.is_match(text) || count_standing_kinds(text) >= 2
}

fn has_class_year_keyword(text: &str) -> bool {
    if OTHER_KEYWORD_RE.is_match(text) {
        return true;
    }
    if JUNIORS_PLURAL_RE.is_match(text) || SENIORS_PLURAL_RE.is_match(text) {
        return has_student_context(text);
    }
    false
}

fn followed_by_role_word(after: &str) -> bool {
    WORD_RE
        .find_iter(after)
        .take(3)
        .any(|m| ROLE_WORD_RE.is_match(m.as_str()))
}

fn extract_standing_years(text: &str, season_year: u16, is_sentence: bool) -> BTreeSet<u16> {
    let mut years = BTreeSet::new();
    let mut bytes = text.as_bytes().to_vec();

    // 1. Rising standing words first; mask matched spans
    let mut last_masked_end = 0;
    for cap in RISING_RE.captures_iter(text) {
        let whole = cap.get(0).expect("group 0 exists");
        if whole.start() < last_masked_end {
            continue;
        }
        let target = cap.get(1).expect("group 1 exists").as_str();
        if let Some(yr) = rising_standing_year(target, season_year) {
            years.insert(yr);
        }

        let mut curr_end = whole.end();
        while let Some(next_cap) = RISING_NEXT_RE.captures(&text[curr_end..]) {
            let next_match = next_cap.get(0).expect("group 0 exists");
            let next_target = next_cap.get(1).expect("group 1 exists").as_str();
            if let Some(yr) = rising_standing_year(next_target, season_year) {
                years.insert(yr);
            }
            curr_end += next_match.end();
        }

        let start = whole.start();
        bytes[start..curr_end].fill(b' ');
        last_masked_end = curr_end;
    }

    let masked = String::from_utf8(bytes).unwrap_or_else(|_| text.to_string());

    // 2. Freshman / freshmen -> S+3
    if FRESHMAN_RE.is_match(&masked) {
        years.insert(season_year + 3);
    }

    // 3. Sophomore(s) -> S+2
    if SOPHOMORE_RE.is_match(&masked) {
        years.insert(season_year + 2);
    }

    let has_student_ctx = has_student_context(text);
    let has_academic_ctx = ACADEMIC_CONTEXT_RE.is_match(text);

    // 4. Junior(s)
    if is_sentence {
        if (JUNIORS_PLURAL_RE.is_match(&masked) && has_student_ctx) || JUNIOR_CONTEXT_RE.is_match(&masked) {
            years.insert(season_year + 1);
        }
    } else if JUNIOR_BARE_RE.is_match(&masked) {
        years.insert(season_year + 1);
    }

    // 5. Senior(s)
    if is_sentence {
        if (SENIORS_PLURAL_RE.is_match(&masked) && has_student_ctx) || SENIOR_CONTEXT_RE.is_match(&masked) {
            years.insert(season_year);
            years.insert(season_year + 1);
        }
    } else if SENIOR_BARE_RE.is_match(&masked) {
        years.insert(season_year);
        years.insert(season_year + 1);
    }

    // 5b. Singular junior/senior in academic sentences when not followed by a role word
    if is_sentence && has_academic_ctx {
        for cap in SINGULAR_STANDING_RE.captures_iter(&masked) {
            let m = cap.get(0).expect("group 0 exists");
            if followed_by_role_word(&masked[m.end()..]) {
                continue;
            }
            match m.as_str() {
                "junior" => {
                    years.insert(season_year + 1);
                }
                "senior" => {
                    years.insert(season_year);
                    years.insert(season_year + 1);
                }
                _ => {}
            }
        }
    }

    // 6. Nth-year
    let has_academic_context = !is_sentence || has_academic_ctx;
    if has_academic_context {
        if FIRST_YEAR_RE.is_match(&masked) {
            years.insert(season_year + 3);
        }
        if SECOND_YEAR_RE.is_match(&masked) {
            years.insert(season_year + 2);
        }
        if THIRD_YEAR_RE.is_match(&masked) {
            years.insert(season_year + 1);
        }
        if FOURTH_YEAR_RE.is_match(&masked) {
            years.insert(season_year);
            years.insert(season_year + 1);
        }
    }

    years
}

fn parse_grad_years(text: &str, season_year: u16) -> BTreeSet<u16> {
    let mut years = BTreeSet::new();

    // 1. Remove "summer {S}" and "summer of {S}", and two-season ranges ending in {S}
    let summer_pattern = format!(r"\bsummer\s+(?:of\s+)?{}\b", season_year);
    let clean = if let Ok(re) = Regex::new(&summer_pattern) {
        re.replace_all(text, " ").to_string()
    } else {
        text.to_string()
    };
    let season_range_pattern = format!(
        r"\b(spring|summer|fall|autumn|winter)\s*(-|/|and|&|through|to)\s*(spring|summer|fall|autumn|winter)\s+(of\s+)?{}\b",
        season_year
    );
    let clean = if let Ok(re) = Regex::new(&season_range_pattern) {
        re.replace_all(&clean, " ").to_string()
    } else {
        clean
    };

    // 2. between Y1 and Y2
    for cap in BETWEEN_YEARS_RE.captures_iter(&clean) {
        if let (Some(m1), Some(m2)) = (cap.get(2), cap.get(5)) {
            if let (Ok(y1), Ok(y2)) = (m1.as_str().parse::<u16>(), m2.as_str().parse::<u16>()) {
                if (2020..=2040).contains(&y1) && (2020..=2040).contains(&y2) && y1 <= y2 {
                    for y in y1..=y2 {
                        years.insert(y);
                    }
                }
            }
        }
    }

    // 3. Y1-Y2 and Y1 to Y2
    for cap in RANGE_YEARS_RE.captures_iter(&clean) {
        if let (Some(m1), Some(m2)) = (cap.get(1), cap.get(2)) {
            if let (Ok(y1), Ok(y2)) = (m1.as_str().parse::<u16>(), m2.as_str().parse::<u16>()) {
                if (2020..=2040).contains(&y1) && (2020..=2040).contains(&y2) && y1 <= y2 {
                    for y in y1..=y2 {
                        years.insert(y);
                    }
                }
            }
        }
    }

    // 4. Y or later / Y or after / in or after [Month] Y / on or after [Month] Y
    for cap in LATER_YEARS_RE.captures_iter(&clean) {
        let m = cap.get(1).or_else(|| cap.get(2));
        if let Some(m) = m {
            if let Ok(y) = m.as_str().parse::<u16>() {
                if (2020..=2040).contains(&y) {
                    for yr in y..=y + 6 {
                        years.insert(yr);
                    }
                }
            }
        }
    }

    // 5. Y or earlier / before Y
    for cap in EARLIER_YEARS_RE.captures_iter(&clean) {
        let m = cap.get(1).or_else(|| cap.get(2));
        if let Some(m) = m {
            if let Ok(y) = m.as_str().parse::<u16>() {
                if (2020..=2040).contains(&y) && season_year <= y {
                    for yr in season_year..=y {
                        years.insert(yr);
                    }
                }
            }
        }
    }

    // 6. Any other 4-digit years in 2020..=2040
    for cap in FOUR_DIGIT_YEAR_RE.captures_iter(&clean) {
        if let Some(m) = cap.get(1) {
            if let Ok(y) = m.as_str().parse::<u16>() {
                if (2020..=2040).contains(&y) {
                    years.insert(y);
                }
            }
        }
    }

    years
}

fn completed_years(sent: &str, season_year: u16) -> BTreeSet<u16> {
    let mut years = BTreeSet::new();
    if HS_MENTION_RE.is_match(sent)
        || sent.contains("remaining")
        || sent.contains("left")
        || sent.contains("experience")
    {
        return years;
    }

    for lead in COMPLETED_LEAD_RE.find_iter(sent) {
        let after_lead = &sent[lead.end()..];
        let Some(cap) = COMPLETED_COUNT_RE.captures(after_lead) else {
            continue;
        };
        let unit_match = cap.get(0).expect("group 0 exists");
        let after_unit = &after_lead[unit_match.end()..];
        if !COMPLETED_EDU_RE.is_match(after_unit) {
            continue;
        }

        let count_str = cap.get(1).expect("group 1 exists").as_str();
        let count: u16 = match count_str {
            "one" => 1,
            "two" => 2,
            "three" => 3,
            "four" => 4,
            _ => match count_str.parse::<u16>() {
                Ok(v) => v,
                Err(_) => continue,
            },
        };

        let unit = cap.get(2).expect("group 2 exists").as_str();
        let n = if unit.starts_with("year") {
            count
        } else if unit.starts_with("semester") {
            count.div_ceil(2)
        } else if unit.starts_with("quarter") {
            count.div_ceil(3)
        } else {
            continue;
        };

        if (1..=4).contains(&n) {
            for yr in season_year..=season_year.saturating_add(4 - n) {
                years.insert(yr);
            }
        }
    }

    years
}

pub fn class_years(inp: &Input, season_year: u16) -> Fact<ClassYears> {
    // 0. High-school-only (title, then description sentences)
    if HS_TITLE_RE.is_match(&inp.title) && !HS_COLLEGE_RE.is_match(&inp.title) {
        return Fact {
            value: ClassYears::HighSchool,
            evidence: ev(Source::Title, &inp.title),
        };
    }
    for sent in &inp.sentences {
        if high_school_only(sent) {
            return Fact {
                value: ClassYears::HighSchool,
                evidence: ev(Source::Description, sent),
            };
        }
    }

    // Grad-school-only (title, then description sentences)
    if GRAD_TITLE_RE.is_match(&inp.title) && !GRAD_UNDERGRAD_RE.is_match(&inp.title) {
        return Fact {
            value: ClassYears::GradSchool,
            evidence: ev(Source::Title, &inp.title),
        };
    }
    if !GRAD_UNDERGRAD_RE.is_match(&inp.title)
        && !inp.sentences.iter().any(|s| GRAD_UNDERGRAD_RE.is_match(s))
    {
        for sent in &inp.sentences {
            if grad_school_only(sent) {
                return Fact {
                    value: ClassYears::GradSchool,
                    evidence: ev(Source::Description, sent),
                };
            }
        }
    }

    // 1. Form questions
    let mut form_other_any: Option<Option<Evidence>> = None;
    for q in &inp.questions {
        if FORM_QUESTION_LABEL_RE.is_match(&q.label) {
            // Remember "other" in options, but don't override a hard description limit
            if q.options.iter().any(|opt| opt.contains("other")) {
                if form_other_any.is_none() {
                    form_other_any = Some(ev(Source::Form, &q.label));
                }
                continue;
            }

            let mut form_years = BTreeSet::new();
            for opt in &q.options {
                if opt.contains("already graduated") {
                    continue;
                }
                form_years.extend(parse_grad_years(opt, season_year));
                form_years.extend(extract_standing_years(opt, season_year, false));
            }

            if !form_years.is_empty() {
                return Fact {
                    value: ClassYears::Grad(form_years),
                    evidence: ev(Source::Form, &q.label),
                };
            }
        }
    }

    // 2. Explicit Any in description sentences
    for sent in &inp.sentences {
        if EXPLICIT_ANY_RE.is_match(sent) {
            return Fact {
                value: ClassYears::Any,
                evidence: ev(Source::Description, sent),
            };
        }
    }

    // 3. Title set
    let mut title_years = BTreeSet::new();
    if TITLE_PROGRAM_RE.is_match(&inp.title) {
        title_years.insert(season_year + 2);
        title_years.insert(season_year + 3);
    }
    title_years.extend(extract_standing_years(&inp.title, season_year, true));

    // Description sentences set
    let mut desc_years = BTreeSet::new();
    let mut desc_ev = None;
    let mut first_preferred_ev = None;
    for sent in &inp.sentences {
        let clean = strip_preferred_parens(sent);
        let sent_years = sentence_years(&clean, season_year);
        if !sent_years.is_empty() {
            if PREFERENCE_RE.is_match(&clean) || EXCLUSION_RE.is_match(&clean) {
                if first_preferred_ev.is_none() {
                    first_preferred_ev = ev(Source::Description, sent);
                }
            } else {
                if desc_ev.is_none() {
                    desc_ev = ev(Source::Description, sent);
                }
                desc_years.extend(sent_years);
            }
        } else if clean != *sent
            && first_preferred_ev.is_none()
            && !sentence_years(sent, season_year).is_empty()
        {
            first_preferred_ev = ev(Source::Description, sent);
        }
    }

    let has_desc_years = !desc_years.is_empty();
    let mut combined_years = desc_years;
    combined_years.extend(title_years);

    if has_desc_years {
        let evidence = desc_ev.or_else(|| ev(Source::Title, &inp.title));
        return Fact {
            value: ClassYears::Grad(combined_years),
            evidence,
        };
    }

    if let Some(evidence) = form_other_any {
        return Fact {
            value: ClassYears::Any,
            evidence,
        };
    }

    if !combined_years.is_empty() {
        let evidence = desc_ev.or_else(|| ev(Source::Title, &inp.title));
        return Fact {
            value: ClassYears::Grad(combined_years),
            evidence,
        };
    }

    if let Some(evidence) = first_preferred_ev {
        return Fact {
            value: ClassYears::Unknown,
            evidence: Some(evidence),
        };
    }

    // 4. Keywords for Unknown
    for sent in &inp.sentences {
        if has_class_year_keyword(sent) {
            return Fact {
                value: ClassYears::Unknown,
                evidence: ev(Source::Description, sent),
            };
        }
    }
    for q in &inp.questions {
        if has_class_year_keyword(&q.label) {
            return Fact {
                value: ClassYears::Unknown,
                evidence: ev(Source::Form, &q.label),
            };
        }
    }

    // 5. Default Any (no evidence)
    Fact {
        value: ClassYears::Any,
        evidence: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FormQuestion, PortalPage, Source};

    fn cy(t: &str) -> ClassYears {
        class_years(&Input::from_text(t), 2027).value
    }

    fn set(v: &[u16]) -> ClassYears {
        ClassYears::Grad(v.iter().copied().collect())
    }

    #[test]
    fn class_year_table() {
        assert_eq!(cy("Open to freshmen and sophomores."), set(&[2029, 2030]));
        assert_eq!(cy("This program is for rising sophomores."), set(&[2030]));
        assert_eq!(cy("Must be a rising junior or rising senior."), set(&[2028, 2029]));
        assert_eq!(
            cy("Candidates graduating between December 2027 and June 2028."),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("Class of 2029 or later."),
            ClassYears::Grad((2029..=2035).collect())
        );
        assert_eq!(
            cy("Expected graduation in 2028-2030 for the Summer 2027 internship."),
            set(&[2028, 2029, 2030])
        );
        assert_eq!(cy("Open to students of all class years."), ClassYears::Any);
        assert_eq!(
            cy("Pursuing an undergraduate degree in CS."),
            ClassYears::Any
        ); // "undergraduate" is not "graduat"
        assert_eq!(
            cy("Work alongside senior engineers and junior developers."),
            ClassYears::Any
        );
        assert_eq!(
            cy("First-year students in a bachelor's program are welcome."),
            set(&[2030])
        );
        assert_eq!(cy("Recent graduates welcome."), ClassYears::Unknown);
        assert_eq!(cy("We build robots."), ClassYears::Any);
    }

    #[test]
    fn class_year_form_dropdown_wins() {
        let page = PortalPage {
            description: "Open to juniors and seniors. ".repeat(20),
            questions: vec![FormQuestion {
                label: "If currently enrolled in a program, please select your anticipated graduation year:".into(),
                options: ["2026", "2027", "2028", "2029", "2030", "Already Graduated"]
                    .map(String::from)
                    .to_vec(),
            }],
        };
        let f = class_years(&Input::new("AI Research Fellowship Intern", &page), 2027);
        assert_eq!(f.value, set(&[2026, 2027, 2028, 2029, 2030]));
        assert_eq!(f.evidence.unwrap().source, Source::Form);
    }

    #[test]
    fn class_year_from_title() {
        let page = PortalPage {
            description: "We build things. ".repeat(20),
            questions: vec![],
        };
        assert_eq!(
            class_years(&Input::new("Explore Intern - Software", &page), 2027).value,
            set(&[2029, 2030])
        );
        assert_eq!(
            class_years(&Input::new("Senior Software Engineer Intern", &page), 2027).value,
            ClassYears::Any
        );
    }

    #[test]
    fn class_year_false_no_cases() {
        assert_eq!(
            cy("We provide seniors, patients recovering post-discharge and those managing a chronic condition with tailored nutrition solutions to manage their specific needs."),
            ClassYears::Any
        );
        assert_eq!(
            cy("Direct Supply is building the future of healthcare technology with industry-leading products, solutions and platforms to help improve the lives of millions of seniors and those who care for them."),
            ClassYears::Any
        );
        assert_eq!(
            cy("Open to juniors and seniors."),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("Juniors or seniors pursuing a degree in computer science."),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("Must be a rising junior, senior, or master's student."),
            set(&[2028, 2029])
        );
        assert_eq!(
            cy("Open to rising sophomores and juniors."),
            set(&[2029, 2030])
        );
        assert_eq!(
            cy("Rising sophomores and juniors are encouraged to apply."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Successful applicants will typically be third or fourth year undergraduate students, graduate students, or recent graduates, and will be asked to complete a technical assessment in order to show competence in C++, Java, or JavaScript."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Rising seniors majoring in computer science, computer engineering, or a related field with strong academic performance are encouraged to apply."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Open to rising seniors. Juniors are encouraged to apply."),
            set(&[2028])
        );
        assert_eq!(
            cy("This graduate internship is a full-time position summer-fall 2027 (May or June through December) on site in Rochester, Minnesota."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Expected graduation date: spring 2028."),
            set(&[2028])
        );
        assert_eq!(
            cy("Graduating fall 2027 or spring 2028."),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("Internship runs summer/fall 2027 for students graduating in 2029."),
            set(&[2029])
        );
        assert_eq!(
            cy("Rising Junior, Senior, or Master's student preferred."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Rising sophomore or junior preferred."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("2030 graduation year preferred."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Must be pursuing a degree in computer science, IT, or a related degree (juniors or seniors preferred)."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Open to rising seniors. Sophomore or junior standing preferred."),
            set(&[2028])
        );
        assert_eq!(
            cy("Applicants who have graduated before September 2027 will not be considered unless they are starting a MS or PhD program after graduating."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Students graduating after June 2028 are not eligible."),
            ClassYears::Unknown
        );
        assert_eq!(
            cy("Must graduate between December 2027 and May 2028. Applicants who graduated before 2026 will not be considered."),
            set(&[2027, 2028])
        );

        let fact_2030 = class_years(&Input::from_text("2030 graduation year preferred."), 2027);
        assert_eq!(fact_2030.value, ClassYears::Unknown);
        assert!(fact_2030.evidence.is_some());
        assert_eq!(fact_2030.evidence.unwrap().source, Source::Description);

        let moms_meals = "We provide seniors, patients recovering post-discharge and those managing a chronic condition with tailored nutrition solutions to manage their specific needs. ";
        let page = PortalPage {
            description: format!("{}{}", moms_meals, "We build things. ".repeat(20)),
            questions: vec![FormQuestion {
                label: "What will your current academic standing be at the time this internship begins?".into(),
                options: ["Freshman", "Sophomore", "Junior", "Senior", "Graduate student", "Recently graduated", "Other / Not applicable"]
                    .map(String::from)
                    .to_vec(),
            }],
        };
        let f = class_years(&Input::new("Data Analytics Intern", &page), 2027);
        assert_eq!(f.value, ClassYears::Any);
        assert_eq!(f.evidence.unwrap().source, Source::Form);
    }

    #[test]
    fn high_school_only_triggers() {
        for t in [
            "This role is intended for current high school students graduating in 2027 or later.",
            "Are you a high school student graduating in June 2027?",
            "Currently enrolled in high school (senior year) and on track to graduate by June 2027",
            "Applicants must be a high school student at the time of the internship.",
            "Open to high school seniors only.",
        ] {
            assert_eq!(cy(t), ClassYears::HighSchool, "{t}");
        }
    }

    #[test]
    fn high_school_mentions_do_not_trigger() {
        for t in [
            "High school diploma or equivalent required.",
            "- High School Students",
            "At least one year out of high school and currently enrolled in or accepted into a postsecondary education or training program (college, apprenticeship, boot camp, etc.).",
            "When did you graduate from High School?",
            "Must be academically enrolled in a high school, community college, or university and pursuing a program or course of study",
            "High School student: Regularly enrolled in a high school or participating in a home-schooling program",
            "US high school students want financial education at school",
            "Programs range from high school completion to bachelor's degrees, including English Language Learning and short-form certificates.",
            "This is a small, selective internship for exceptional high school students and recent graduates.",
            "Interns will design curriculum for high school students using only Python and Scratch.",
            "Must be comfortable working with high school students.",
            "We are looking for interns to mentor high school students.",
            "Interns will run a mentoring program for current high school students.",
            "Not only high school students - all applicants are welcome.",
            "- Applicant must be a high school graduate and at least 18 years old by January 1, 2027.",
            "Applicants must be a high school graduate or GED holder.",
        ] {
            assert_ne!(cy(t), ClassYears::HighSchool, "{t}");
        }
    }

    #[test]
    fn high_school_grad_years_are_not_college_years() {
        // HS year number must not become a college grad year
        assert!(!matches!(
            cy("Applicants must have graduated high school in 2026."),
            ClassYears::Grad(_)
        ));
        // standing words in a HS sentence still count
        assert_eq!(
            cy("Completed at least one year of full-time coursework post high school graduation at the time of application (obtained sophomore standing)."),
            set(&[2029])
        );
    }

    #[test]
    fn high_school_title_triggers() {
        let p = PortalPage {
            description: String::new(),
            questions: vec![],
        };
        let f = class_years(
            &Input::new("AI Prompt Engineering Trainee (High School) - Summer 2027", &p),
            2027,
        );
        assert_eq!(f.value, ClassYears::HighSchool);
        assert_eq!(f.evidence.unwrap().source, Source::Title);
        let f = class_years(&Input::new("High School or College Intern", &p), 2027);
        assert_ne!(f.value, ClassYears::HighSchool);
        let f = class_years(&Input::new("High School Outreach Intern", &p), 2027);
        assert_ne!(f.value, ClassYears::HighSchool);
        let f = class_years(
            &Input::new("High School Internship, Software Engineering (Summer 2027)", &p),
            2027,
        );
        assert_eq!(f.value, ClassYears::HighSchool);
    }

    #[test]
    fn high_school_beats_form_and_explicit_any() {
        let p = PortalPage {
            description: "Open to students of all class years. This role is intended for current high school students graduating in 2027 or later.".into(),
            questions: vec![FormQuestion {
                label: "What is your anticipated graduation year?".into(),
                options: ["2027", "2028", "2029", "2030", "Other"]
                    .map(String::from)
                    .to_vec(),
            }],
        };
        let f = class_years(&Input::new("Software Intern", &p), 2027);
        assert_eq!(f.value, ClassYears::HighSchool);
        assert_eq!(f.evidence.unwrap().source, Source::Description);
    }

    #[test]
    fn singular_standing_counts() {
        assert_eq!(
            cy("- Current or entering Junior or Senior in a qualified college or university, obtaining a Bachelor's Degree in Management Information Systems, Computer Science, Computer Engineering or Electrical Engineering."),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("You must be a Junior or Senior in college pursuing an Engineering degree."),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("- Current Junior or Senior pursuing a Bachelor's degree in Computer Science, Computer Engineering, or a related field"),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("- Current junior undergraduate student at an accredited four-year institution"),
            set(&[2028])
        );
        assert_eq!(
            cy("- Currently enrolled full time Junior and receiving credit toward a bachelor's degree at an accredited college or university"),
            set(&[2028])
        );
        assert_eq!(
            cy("- Current enrollment as a senior in a four-year college or university program, or enrollment in a post-graduate program, in information technology"),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("- This full-time, 12-week internship is open to Junior-status college students only."),
            set(&[2028])
        );
        assert_eq!(
            cy("- Sophomore, Junior or Senior currently pursuing bachelor's degree in computer science or relevant technical field"),
            set(&[2027, 2028, 2029])
        );
        assert_eq!(
            cy("Must be a rising senior in college."),
            set(&[2028])
        );
        assert_eq!(
            cy("Open to juniors, and students work with senior engineers in college."),
            set(&[2028])
        );
    }

    #[test]
    fn role_senior_is_not_standing() {
        for t in [
            "Throughout our 10-week program, students work closely with supportive senior developers on individual projects.",
            "- Hands-on project experience through senior design, student clubs/teams, prior internships, or personal projects.",
            "- Leadership That Knows Your Name - Senior leaders are invested in our Co-ops and Interns' growth and regularly engage with students throughout their assignment.",
            "The data and reports produced will inform decision-making and reporting to senior leadership within the Career Center and university.",
            "Students will collaborate with junior and senior engineers across the company.",
            "Each student is paired with a senior software engineer mentor.",
        ] {
            assert!(!matches!(cy(t), ClassYears::Grad(_)), "{t}");
        }

        let empty_page = PortalPage {
            description: String::new(),
            questions: vec![],
        };
        assert!(!matches!(
            class_years(&Input::new("Senior Data Scientist Intern", &empty_page), 2027).value,
            ClassYears::Grad(_)
        ));
    }

    #[test]
    fn singular_standing_preferred_stays_unknown() {
        assert_eq!(
            cy("- Currently enrolled in a Bachelor's degree program in Computer Science, Software Engineering, Computer Engineering, or a related technical field (Junior/Senior level preferred)."),
            ClassYears::Unknown
        );
    }

    #[test]
    fn soft_standing_wording_is_unknown() {
        for t in [
            "The ideal candidate is a junior, senior, or master's student with hands-on experience developing complex web applications.",
            "An ideal intern candidate is a senior, or MS-level college student with practical project and/or industry experience developing mobile applications on Android.",
            "- You're enrolled full time in computer science, computer engineering, or a related field as a rising undergraduate senior or a master's student, or you have equivalent experience.",
        ] {
            assert_eq!(cy(t), ClassYears::Unknown, "{t}");
        }
        assert_eq!(
            cy("- Junior, senior, or MS-level student with meaningful project or internship experience developing modern web applications."),
            set(&[2027, 2028])
        );
    }

    #[test]
    fn completed_years_of_college() {
        assert_eq!(
            cy("- At least 2+ years of college education."),
            set(&[2027, 2028, 2029])
        );
        assert_eq!(
            cy("- Requires current enrollment in an accredited college or university with completion of at least two years toward a degree in Software Engineering, Computer Science"),
            set(&[2027, 2028, 2029])
        );
        assert_eq!(
            cy("- Minimum of 2 years of undergraduate work completed by the start of the Internship/Co-op"),
            set(&[2027, 2028, 2029])
        );
        assert_eq!(
            cy("- Bachelor's degree candidates should have completed at least three years of study."),
            set(&[2027, 2028])
        );
        assert_eq!(
            cy("- Completed 2 years of undergraduate coursework"),
            set(&[2027, 2028, 2029])
        );
        assert_eq!(
            cy("- Minimum of two years toward a Bachelor's degree (B.S.) in Computer Science, Computer Engineering, Electrical Engineering or a related field."),
            set(&[2027, 2028, 2029])
        );
        assert_eq!(
            cy("- Completed at least one year of college-level coursework in software development, programming, or computer science."),
            set(&[2027, 2028, 2029, 2030])
        );
        assert_eq!(
            cy("- Must have completed a minimum of three semesters of college coursework."),
            set(&[2027, 2028, 2029])
        );
    }

    #[test]
    fn completed_years_not_requirements() {
        for t in [
            "Applicants should have a minimum of one quarter/semester/trimester remaining in their studies after their internship concludes.",
            "- Currently enrolled in an undergraduate program and have at least one semester or quarter of school remaining after the internship.",
            "- At least 1 year of university education, or equivalent work experience.",
            "- 2+ years of professional software development experience",
            "Education & Experience: Current student in a 2- or 4-year degree program in Computer Science",
        ] {
            assert!(!matches!(cy(t), ClassYears::Grad(_)), "{t}");
        }
    }

    #[test]
    fn form_other_does_not_override_description_grad_limit() {
        let desc = format!(
            "- Actively pursuing a Bachelor's or Master's degree in Computer Science or similar technical field of study and graduating by June 2028. {}",
            "You will build reliable distributed systems with our team. ".repeat(3)
        );
        assert!(desc.chars().count() > 200);
        let q = FormQuestion {
            label: "When do you graduate?".into(),
            options: ["2027", "2028", "Other"].map(String::from).to_vec(),
        };
        let page = PortalPage {
            description: desc,
            questions: vec![q.clone()],
        };
        let f = class_years(&Input::new("Software Engineer Intern", &page), 2027);
        match &f.value {
            ClassYears::Grad(years) => {
                assert!(years.contains(&2028), "expected 2028 in {years:?}");
                assert!(!years.contains(&2030), "did not expect 2030 in {years:?}");
            }
            other => panic!("expected Grad, got {other:?}"),
        }

        let no_grad_page = PortalPage {
            description: "Join our engineering team to build great products. ".repeat(6),
            questions: vec![q],
        };
        let f_any = class_years(&Input::new("Software Engineer Intern", &no_grad_page), 2027);
        assert_eq!(f_any.value, ClassYears::Any);
        assert_eq!(f_any.evidence.unwrap().source, Source::Form);
    }

    #[test]
    fn apple_grad_before_program_commences() {
        assert_eq!(
            cy("Additionally, applicants who are currently enrolled in a degree program must graduate before this program commences on August 23, 2027"),
            set(&[2027])
        );
    }

    #[test]
    fn in_or_after_month_year_is_or_later() {
        let pure = cy("- Current enrollment in a BS, MS, or PhD program in Computer Science or a related field, with a graduation date expected in or after December 2027");
        match pure {
            ClassYears::Grad(ref years) => {
                assert!(years.contains(&2027), "expected 2027 in {years:?}");
                assert!(years.contains(&2030), "expected 2030 in {years:?}");
            }
            other => panic!("expected Grad, got {other:?}"),
        }

        let may_2028 = cy("Graduation expected on or after May 2028.");
        match may_2028 {
            ClassYears::Grad(ref years) => {
                assert!(years.contains(&2028), "expected 2028 in {years:?}");
                assert!(years.contains(&2030), "expected 2030 in {years:?}");
                assert!(!years.contains(&2027), "did not expect 2027 in {years:?}");
            }
            other => panic!("expected Grad, got {other:?}"),
        }
    }

    #[test]
    fn rising_with_qualifier_matches_rising() {
        let emerson = cy("Emerson Collective's summer internship program places rising college sophomores, juniors, and seniors - and, for select opportunities, undergraduate students graduating in 2027 - in paid internship opportunities.");
        match emerson {
            ClassYears::Grad(ref years) => {
                assert!(years.contains(&2028), "expected 2028 in {years:?}");
                assert!(years.contains(&2029), "expected 2029 in {years:?}");
                assert!(years.contains(&2030), "expected 2030 in {years:?}");
            }
            other => panic!("expected Grad, got {other:?}"),
        }

        assert_eq!(
            cy("Open to rising undergraduate juniors."),
            cy("Open to rising juniors.")
        );
    }

    #[test]
    fn grad_school_only_triggers() {
        let pad = "You will build software with our team. ".repeat(6);
        for t in [
            "Currently enrolled in a Ph.D. program in Computer Science, Machine Learning, Cybersecurity, or a related quantitative field.",
            "- Currently pursuing a Master's degree in Computer Science or a related technical discipline.",
            "- Must be currently enrolled in a Master's or PhD degree program in Computer Science, Electrical Engineering, Robotics, or a related field.",
            "Graduate: Must be enrolled as a full-time student in a master's degree program from an accredited institution.",
            "- Enrolled in a master's degree or PhD program - or advanced graduate study - in Data Science, Analytics, Applied Mathematics.",
            "- Currently enrolled in your first year of an advanced degrees program (MS, or Ph.D.) or will be enrolled by the fall of 2027",
            "- Are enrolled in a PhD",
            "- Pursuing a PhD (strongly preferred) or Master's degree in Computer Science.",
        ] {
            let desc = format!("{pad}{t}");
            assert_eq!(cy(&desc), ClassYears::GradSchool, "{t}");
        }
    }

    #[test]
    fn grad_school_title_triggers() {
        let p = PortalPage {
            description: "You will build software with our team. ".repeat(6),
            questions: vec![],
        };
        let f = class_years(&Input::new("Software Engineering Intern (PhD)", &p), 2027);
        assert_eq!(f.value, ClassYears::GradSchool);
        assert_eq!(f.evidence.unwrap().source, Source::Title);

        let f = class_years(&Input::new("Data Science Engineer PhD Co-op", &p), 2027);
        assert_eq!(f.value, ClassYears::GradSchool);
        assert_eq!(f.evidence.unwrap().source, Source::Title);
    }

    #[test]
    fn grad_school_mentions_do_not_trigger() {
        let pad = "You will build software with our team. ".repeat(6);
        for t in [
            "- Current enrollment in a BS, MS, or PhD program in Computer Science or a related field.",
            "Pursuing a Bachelor's or Master's degree in Computer Science.",
            "- Working towards a degree in Computer Science, Engineering, or other STEM field, preferably in a PhD program, or in a Master's program with some prior research experience.",
            "Are you matriculating in a Master's or PhD program?",
            "Applicants who have graduated before September 2027 will not be considered unless they are entering/applying to a MS or PHD program after graduating.",
            "- Proof of enrollment in current or into next program (MS, PhD)",
            "- Currently pursuing a Master's degree in Computer Science.\n- Undergraduate students in their junior year are also welcome.",
            "For candidates who are pursuing or have completed a graduate degree, the hourly rate is $30-$40.",
        ] {
            let desc = format!("{pad}{t}");
            assert_ne!(cy(&desc), ClassYears::GradSchool, "{t}");
        }

        let p = PortalPage {
            description: pad,
            questions: vec![],
        };
        assert_ne!(
            class_years(&Input::new("PhD or Undergraduate Research Intern", &p), 2027).value,
            ClassYears::GradSchool
        );
        assert_ne!(
            class_years(&Input::new("Scrum Master Intern", &p), 2027).value,
            ClassYears::GradSchool
        );
    }

    #[test]
    fn preferred_parens_only_soften_parenthetical() {
        let mid_with_paren = "Junior or above (graduate-level preferred) enrolled at an accredited university.";
        let mid_without_paren = "Junior or above enrolled at an accredited university.";
        let res = cy(mid_with_paren);
        assert_eq!(res, cy(mid_without_paren));
        match &res {
            ClassYears::Grad(years) => assert!(!years.contains(&2030)),
            other => panic!("expected Grad, got {other:?}"),
        }

        let end_paren = cy("Enrolled as a full-time student at an accredited college/university, junior or above (graduate-level candidate preferred)");
        assert!(!matches!(end_paren, ClassYears::Grad(_)));
        assert_eq!(end_paren, ClassYears::Unknown);

        assert_eq!(
            cy("- Senior year in college (preferred)"),
            ClassYears::Unknown
        );

        assert_ne!(
            cy("Junior or above (graduate students preferred)."),
            ClassYears::GradSchool
        );
        assert_eq!(
            cy("(Juniors preferred) Open to all students."),
            ClassYears::Unknown
        );
    }
}
