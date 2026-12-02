use std::sync::LazyLock;
use regex::Regex;

use crate::extract::{ev, Input};
use crate::model::{Experience, Fact, Source};

static NOT_REQUIRED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bno\s+(?:[\w-]+\s+){0,8}(?:(?:internship|work|industry|professional|prior|previous|relevant work|relevant)\s+)?experience\b(?:\s+[\w-]+){0,3}\s+(?:required|necessary|needed)\b|\b(?:(?:internship|work|industry|professional|prior|previous|relevant work|relevant)\s+)?experience\b.*?\b(?:is\s+)?not\s+(?:required|necessary|needed)\b")
        .expect("valid regex")
});

static ZERO_YEARS_OF_EXP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b0(?:\s*(?:[-–—]|to)\s*\d+|\+)?\s+years?\s+of\s+(?:professional\s+|industry\s+|relevant\s+|work\s+)?experience\b")
        .expect("valid regex")
});

static EXP_CAP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(no more than|less than|fewer than|up to|at most|maximum of)\s+\d+(?:\.\d+)?\s+years?\b")
        .expect("valid regex")
});

static EXP_ALTERNATIVE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bexperience\b(?:\s+[\w-]+){0,3}\s+or\s+(?:[\w-]+\s+){0,3}(?:education|coursework|training|degrees?|academic)\b|\b(?:education|coursework|training|degrees?|academic)\b.*?\bor\b(?:\s+[\w-]+){0,4}\s+(?:(?:internship|work|industry|professional|prior|previous|relevant work|relevant)\s+)?experience\b")
        .expect("valid regex")
});

static PROJECT_ALTERNATIVE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(projects?|coursework|course work|research|academic|hackathons?|open-source|clubs?|labs?|senior design|extra-?curricular|hands-on learning)\b")
        .expect("valid regex")
});

static OR_WORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bor\b").expect("valid regex")
});

static DESCRIBES_THIS_INTERNSHIP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:this|your|our|the)\s+(?:\w+\s+){0,3}?(?:internship|co-?op|summer)\s+experience\b|\binternship experience\s+(?:will|includes?|at)\b")
        .expect("valid regex")
});

static WHAT_YOU_GET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:gain|gaining|build|building|provide|provides|offer|offers|get)\b(?:\s+\S+){0,6}\s+experience\b")
        .expect("valid regex")
});

static HEDGED_REQUIRED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(could|may|might|can)\s+be\b.*?\b(required|requires|necessary|needed)\b")
        .expect("valid regex")
});

static WORK_EXP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:(?:internship|internships|work|industry|professional|co-?op|full-time|employment)\s+experience|(?:prior|previous|past)\s+(?:internships?|co-?ops?))\b")
        .expect("valid regex")
});

static EXP_PREFERRED_WORDS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(preferred|a plus|bonus|nice to have|desired|desirable)\b")
        .expect("valid regex")
});

static FORM_EXP_PREFERRED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(previous internship|prior internship|internship experience)\b")
        .expect("valid regex")
});

static BOILERPLATE_YEARS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([1-9]\d*)(?:\s*(?:[-–—]|to)\s*\d+|\+)?\s+years?\s+of\s+(?:(?:professional|industry|relevant|work|full-time|internship)\s+)?experience\b")
        .expect("valid regex")
});

static QUALIFIED_YEARS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([1-9]\d*)(?:\s*(?:-|to)\s*\d+|\+)?\s+years?\s+of\s+(?:professional|industry|work|full-time|internship)\s+experience\b")
        .expect("valid regex")
});

static EXP_REQUIRED_WORDS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(required|must have|must possess|requires|require|minimum|must)\b")
        .expect("valid regex")
});

static MUST_HAVE_INTERNSHIP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bmust have completed\s+(at least one|an|a previous)\s+internship\b")
        .expect("valid regex")
});

static SKILL_EXP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:\d+(?:\s*(?:-|to)\s*\d+|\+)?\s+years?\s+of\s+experience|experience\s+(?:with|in|using|building|developing)|(?:relevant|prior|previous)\s+experience)\b")
        .expect("valid regex")
});

/// Returns true for non-requirement text (internship descriptions, testimonials, pay boilerplate, or gains).
fn is_not_requirement_text(s: &str) -> bool {
    DESCRIBES_THIS_INTERNSHIP_RE.is_match(s)
        || s.starts_with('"')
        || s.contains("my internship")
        || s.contains("pay range")
        || s.contains("compensation")
        || s.contains("salary")
        || s.contains("base pay")
        || s.contains("including but not limited to")
        || WHAT_YOU_GET_RE.is_match(s)
}

fn is_skip_sentence(sent: &str) -> bool {
    is_not_requirement_text(sent)
}

fn is_skip_label(label: &str) -> bool {
    is_not_requirement_text(label)
        || label.starts_with("tell us")
        || label.starts_with("describe")
        || label.starts_with("share")
        || label.starts_with("explain")
        || label.starts_with("please describe")
        || label.starts_with("please tell")
        || label.contains("what do you hope")
}

/// Checks whether a matched year count in `sent` is company boilerplate (>10 years or preceded by "we"/"our").
fn is_boilerplate_year_capture(sent: &str, caps: &regex::Captures<'_>) -> bool {
    let Some(num) = caps.get(1) else {
        return false;
    };
    let Ok(n) = num.as_str().parse::<u32>() else {
        return false;
    };
    // `num.start()` is a UTF-8 byte offset from `sent` itself.
    let before = &sent[..num.start()];
    let has_we_our = (before.contains("we ") || before.contains("our ")) && !before.contains("require");
    n > 10 || has_we_our
}

fn is_company_boilerplate_years(sent: &str) -> bool {
    BOILERPLATE_YEARS_RE
        .captures_iter(sent)
        .any(|caps| is_boilerplate_year_capture(sent, &caps))
}

fn has_valid_qualified_years(sent: &str) -> bool {
    QUALIFIED_YEARS_RE.captures_iter(sent).any(|caps| {
        caps.get(1)
            .and_then(|num| num.as_str().parse::<u32>().ok())
            .is_some()
            && !is_boilerplate_year_capture(sent, &caps)
    })
}

fn has_work_wording(s: &str) -> bool {
    WORK_EXP_RE.is_match(s) || MUST_HAVE_INTERNSHIP_RE.is_match(s)
}

pub fn experience(inp: &Input) -> Fact<Experience> {
    // R1. Not required (checked first, skipping R0 non-requirements).
    // - "no" followed within up to 8 words by an experience phrase followed within 3 words by required|necessary|needed -> NotMentioned
    // - <experience noun> ... is not required|is not necessary|not needed -> NotMentioned
    // - years-of-experience starting at 0 -> NotMentioned
    // - cap before N years ("no more than", "less than", "fewer than", "up to", "at most", "maximum of") -> NotMentioned
    // - company boilerplate years (N > 10 or "we " / "our " before the number) -> NotMentioned
    // - experience phrase joined by "or" to education/coursework/training/degree/academic -> NotMentioned
    // - work wording combined with project/academic/etc. alternatives and "or" -> NotMentioned
    for sent in &inp.sentences {
        if is_skip_sentence(sent) {
            continue;
        }
        let is_cap = EXP_CAP_RE.is_match(sent) && sent.contains("experience");
        let is_boilerplate = is_company_boilerplate_years(sent);
        let is_alternative = EXP_ALTERNATIVE_RE.is_match(sent)
            || (has_work_wording(sent)
                && PROJECT_ALTERNATIVE_RE.is_match(sent)
                && OR_WORD_RE.is_match(sent));

        if NOT_REQUIRED_RE.is_match(sent)
            || ZERO_YEARS_OF_EXP_RE.is_match(sent)
            || is_cap
            || is_boilerplate
            || is_alternative
        {
            return Fact {
                value: Experience::NotMentioned,
                evidence: ev(Source::Description, sent),
            };
        }
    }

    // R3. Preferred. Work wording or qualified years with preferred|a plus|bonus|nice to have|desired|desirable.
    // Or hedged required: could be / may be / might be / can be before required.
    // Form: question label with previous internship, prior internship or internship experience (unless R0-skipped).
    for q in &inp.questions {
        if is_skip_label(&q.label) {
            continue;
        }
        if FORM_EXP_PREFERRED_RE.is_match(&q.label) {
            return Fact {
                value: Experience::Preferred,
                evidence: ev(Source::Form, &q.label),
            };
        }
    }
    for sent in &inp.sentences {
        if is_skip_sentence(sent) {
            continue;
        }
        let has_work_or_years = has_work_wording(sent) || has_valid_qualified_years(sent);
        let is_preferred = has_work_or_years && EXP_PREFERRED_WORDS_RE.is_match(sent);
        let is_hedged = has_work_or_years && HEDGED_REQUIRED_RE.is_match(sent);

        if is_preferred || is_hedged {
            return Fact {
                value: Experience::Preferred,
                evidence: ev(Source::Description, sent),
            };
        }
    }

    // R4. Required.
    // - Work wording with required|must have|must possess|requires|require|minimum|must.
    // - Or qualified years (not preferred and not >10/"we"/"our" boilerplate).
    // - Or must have completed (at least one|an|a previous) internship.
    for sent in &inp.sentences {
        if is_skip_sentence(sent) {
            continue;
        }
        let work_required = has_work_wording(sent) && EXP_REQUIRED_WORDS_RE.is_match(sent);
        let years_required = has_valid_qualified_years(sent);
        let completed_internship = MUST_HAVE_INTERNSHIP_RE.is_match(sent);

        if work_required || years_required || completed_internship {
            return Fact {
                value: Experience::Required,
                evidence: ev(Source::Description, sent),
            };
        }
    }

    // R5. Unknown: work wording or qualified years without required/preferred words.
    for sent in &inp.sentences {
        if is_skip_sentence(sent) {
            continue;
        }
        if has_work_wording(sent) || has_valid_qualified_years(sent) {
            return Fact {
                value: Experience::Unknown,
                evidence: ev(Source::Description, sent),
            };
        }
    }
    for q in &inp.questions {
        if is_skip_label(&q.label) {
            continue;
        }
        if has_work_wording(&q.label) || has_valid_qualified_years(&q.label) {
            return Fact {
                value: Experience::Unknown,
                evidence: ev(Source::Form, &q.label),
            };
        }
    }

    // R6. Skill experience: record sentence as evidence with NotMentioned so it never blocks.
    for sent in &inp.sentences {
        if is_skip_sentence(sent) {
            continue;
        }
        if SKILL_EXP_RE.is_match(sent) {
            return Fact {
                value: Experience::NotMentioned,
                evidence: ev(Source::Description, sent),
            };
        }
    }

    // R7. Not mentioned.
    Fact {
        value: Experience::NotMentioned,
        evidence: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experience_table() {
        use Experience::*;
        let cases = [
            ("Prior internship experience is required.", Required),
            ("2+ years of professional experience.", Required),
            ("Must have completed at least one internship.", Required),
            ("Previous internship experience is a plus.", Preferred),
            ("Relevant work experience preferred.", Preferred),
            ("No prior experience required!", NotMentioned),
            ("Experience with Python or Java required.", NotMentioned),
            ("Experience in C++ is a plus.", NotMentioned),
            ("We value industry experience.", Unknown),
            ("We build robots.", NotMentioned),
            ("No prior work experience required.", NotMentioned),
            ("No previous internship experience is necessary.", NotMentioned),
            ("Prior work experience is not required.", NotMentioned),
            ("0-2 years of experience.", NotMentioned),
            ("0+ years of professional experience.", NotMentioned),
            ("0 to 1 years of experience preferred.", NotMentioned),
            ("1-3 years of industry experience required.", Required),
            ("* no finance or economics study or work experience required", NotMentioned),
            ("Must have no more than 2 years of professional experience in a similar role.", NotMentioned),
            ("Less than 1 year of work experience.", NotMentioned),
            ("Up to 2 years of industry experience.", NotMentioned),
            ("At most 1 year of professional experience.", NotMentioned),
            ("Experience: minimum 1 year of relevant experience required", NotMentioned),
            ("drawing on more than 150 years of experience, we are leading the way in safety, efficiency, reliability, innovation, and productivity", NotMentioned),
            ("our engineers average more than 16 years of experience, and teaching is part of how we work", NotMentioned),
            ("required field of study: a field relevant to the role as demonstrated through coursework, training, or professional experience", NotMentioned),
            ("- requires basic job knowledge of systems and procedures obtained through prior work experience or education", NotMentioned),
            ("- course or internship experience related to the following areas could be required: relational databases, linear algebra", Preferred),
            ("- 2+ years of experience in data-related technologies and architecture", NotMentioned),
            ("learning role with 1 to 2 years of experience", NotMentioned),
            ("- at least 1 year of experience building backend solutions with java", NotMentioned),
            ("· prior experience in data science required", NotMentioned),
        ];
        for (t, want) in cases {
            assert_eq!(experience(&Input::from_text(t)).value, want, "{t}");
        }
    }

    #[test]
    fn experience_work_vs_skill() {
        use crate::model::{FormQuestion, PortalPage};
        use Experience::*;

        let form_input = |label: &str| {
            Input::new(
                "",
                &PortalPage {
                    description: "x".repeat(300),
                    questions: vec![FormQuestion {
                        label: label.to_string(),
                        options: Vec::new(),
                    }],
                },
            )
        };

        // Required
        for t in [
            "Must have completed at least one internship.",
            "2+ years of professional experience required.",
            "Prior internship experience is required.",
            "Candidates must have co-op or internship experience in software development.",
            "Minimum 1 year of industry experience.",
        ] {
            assert_eq!(experience(&Input::from_text(t)).value, Required, "{t}");
        }

        // NotMentioned (skill), evidence is Some
        for t in [
            "At least 1 year of experience building backend solutions with Java.",
            "2+ years of experience in data-related technologies and architecture.",
            "Experience with Python is required.",
            "Relevant experience required.",
            "Prior experience with React preferred.",
        ] {
            let fact = experience(&Input::from_text(t));
            assert_eq!(fact.value, NotMentioned, "{t}");
            assert!(fact.evidence.is_some(), "expected evidence for skill: {t}");
        }

        // NotMentioned (not a requirement), evidence is None
        for t in [
            "Your Innovation & Technology internship experience will also include:",
            "\"My internship experience at Dick's Sporting Goods was incredibly rewarding.\"",
            "Morse Corp's pay range for this role carefully considers a wide range of compensation factors, including but not limited to, prior experience.",
            "Gain hands-on work experience on real projects.",
        ] {
            let fact = experience(&Input::from_text(t));
            assert_eq!(fact.value, NotMentioned, "{t}");
            assert!(fact.evidence.is_none(), "expected no evidence for non-requirement: {t}");
        }
        for label in [
            "Tell us about a project you're most proud of. It can be from a previous internship, a capstone, or something you built on your own.",
            "What do you hope to gain from this internship experience?",
        ] {
            let fact = experience(&form_input(label));
            assert_eq!(fact.value, NotMentioned, "FORM {label}");
            assert!(fact.evidence.is_none(), "expected no evidence for FORM non-requirement: {label}");
        }

        // Preferred
        for t in [
            "Some previous work experience preferred.",
            "Internship or work experience preferred.",
        ] {
            assert_eq!(experience(&Input::from_text(t)).value, Preferred, "{t}");
        }
        assert_eq!(
            experience(&form_input("Do you have prior internship or co-op experience?")).value,
            Preferred
        );

        // Unknown
        assert_eq!(
            experience(&Input::from_text("Prior internship experience developing and launching products.")).value,
            Unknown
        );
        assert_eq!(
            experience(&form_input("What is your level of previous work experience?")).value,
            Unknown
        );

        // Mixed page: work rule wins over skill
        assert_eq!(
            experience(&Input::from_text(
                "Experience with Python is required. Must have completed at least one internship."
            ))
            .value,
            Required
        );
    }

    #[test]
    fn experience_projects_count() {
        use Experience::*;

        for t in [
            "- hands-on project experience through senior design, student clubs/teams, prior internships, or personal projects, especially projects where you made and defended design decisions",
            "experience may come from academic projects, research, prior internships, open-source work or personal projects",
            "- hands-on experience training or evaluating ml models: course projects, research, hackathons, or a prior internship all count",
            "- hands-on experience building with llms (e.g., llm apis, rag, agents, or mcp) through coursework, projects, or prior internships",
            "a strong candidate will have some of the following experience through coursework, personal projects, previous co-op rotations, or other hands-on learning:",
            "- at least one serious project or prior internship you can go deep on: the problem, your design choices, the trade-offs, and what you'd change",
            "- experienced working with software and electromechanical systems from a prior internship, extra-curricular project, or lab research",
            "- prior internship, project, or hands-on experience in product management",
            "- coursework, research, personal projects, open-source contributions, or prior internships involving software systems",
            "- previous internship or academic experience in a collaborative engineering environment",
        ] {
            let fact = experience(&Input::from_text(t));
            assert_eq!(fact.value, NotMentioned, "{t}");
            assert!(fact.evidence.is_some(), "expected evidence for project alternative: {t}");
        }

        // Guards (must stay Required)
        for t in [
            "Candidates must have co-op or internship experience in software development.",
            "Prior internship experience in software development or data engineering is required.",
            "Must have completed at least one internship.",
        ] {
            assert_eq!(experience(&Input::from_text(t)).value, Required, "{t}");
        }
    }
}
