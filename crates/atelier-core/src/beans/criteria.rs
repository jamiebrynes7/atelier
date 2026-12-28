use crate::domain::criteria::Text;

const HEADING: &str = "acceptance criteria";
const CHECKBOX: &str = "- [ ] ";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Missing,
    Checkboxes { criteria: Vec<Text>, rest: String },
    Mixed,
}

impl Section {
    pub(crate) fn find(body: &str) -> Self {
        let mut fenced = false;
        let mut level = None;
        let mut sections = 0;
        let mut criteria = Vec::new();
        let mut rest = String::new();
        let mut is_mixed = false;
        for line in body.split_inclusive('\n') {
            let is_fence = ["```", "~~~"]
                .iter()
                .any(|fence| line.trim_start().starts_with(fence));
            fenced ^= is_fence;
            let heading = (!fenced && !is_fence).then(|| heading(line)).flatten();
            if let Some((depth, text)) = heading {
                if level.is_some_and(|level| depth <= level) {
                    level = None;
                }
                if level.is_none() && text.eq_ignore_ascii_case(HEADING) {
                    level = Some(depth);
                    sections += 1;
                    continue;
                }
            }
            if level.is_none() {
                rest.push_str(line);
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            match line.strip_prefix(CHECKBOX).map(str::parse) {
                Some(Ok(text)) => criteria.push(text),
                Some(Err(_)) | None => is_mixed = true,
            }
        }
        if is_mixed || sections > 1 {
            return Self::Mixed;
        }
        if criteria.is_empty() {
            return Self::Missing;
        }
        if level.is_some() {
            rest.truncate(rest.trim_end().len());
            if !rest.is_empty() {
                rest.push('\n');
            }
        }
        Self::Checkboxes { criteria, rest }
    }
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let text = line.trim_start_matches('#');
    let depth = line.len() - text.len();
    (depth > 0 && text.starts_with(' ')).then(|| (depth, text.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(criteria: &[&str], rest: &str) -> Section {
        Section::Checkboxes {
            criteria: criteria.iter().map(|text| text.parse().unwrap()).collect(),
            rest: rest.to_owned(),
        }
    }

    #[test]
    fn checkboxes_leave_the_body_with_their_heading() {
        let body = "Goal.\n\n## Acceptance criteria\n\n- [ ] One `a`.\n- [ ] Two.\n\n## Notes\n\n- [ ] Not one.\n";
        assert_eq!(
            Section::find(body),
            found(
                &["One `a`.", "Two."],
                "Goal.\n\n## Notes\n\n- [ ] Not one.\n"
            )
        );
        let last = "Goal.\n\n## Acceptance Criteria\n- [ ] One.";
        assert_eq!(Section::find(last), found(&["One."], "Goal.\n"));
    }

    #[test]
    fn a_section_with_anything_else_is_mixed() {
        for line in [
            "- [x] Met.",
            "- [ ] One.\n  More of it.",
            "- [ ] One.\n### Later\n- [ ] Two.",
            "Prose.",
            "- [ ] One.\n## Acceptance criteria\n- [ ] Two.",
            "- [ ] One.\n```\n- [ ] Code.\n```",
        ] {
            let body = format!("## Acceptance criteria\n\n{line}\n");
            assert_eq!(Section::find(&body), Section::Mixed, "{body}");
        }
    }

    #[test]
    fn other_checkboxes_and_code_are_not_criteria() {
        for body in [
            "",
            "- [ ] Task.\n",
            "## Acceptance criteria\n",
            "```\n## Acceptance criteria\n- [ ] One.\n```\n",
        ] {
            assert_eq!(Section::find(body), Section::Missing, "{body}");
        }
    }
}
