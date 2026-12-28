use std::ops::Range;

const DELIMITER: usize = "{%".len();

pub(super) fn without_lines_of_tags(source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut copied = 0;
    let tags = tags(source);
    for group in tags.chunk_by(|tag, next| is_blank(&source[tag.end..next.start])) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        let line_start = source[..first.start].rfind('\n').map_or(0, |at| at + 1);
        let Some(line_end) = source[last.end..].find('\n').map(|at| last.end + at) else {
            break;
        };
        let around = [line_start..first.start, last.end..line_end];
        if !around.into_iter().all(|range| is_blank(&source[range])) {
            continue;
        }
        result.push_str(&source[copied..line_start]);
        for tag in group {
            result.push_str(&source[tag.clone()]);
        }
        let closing = &source[..last.end - DELIMITER];
        let closing = closing.strip_suffix(['-', '+']).unwrap_or(closing).len();
        result.insert(result.len() - (last.end - closing), '\n');
        copied = line_end + 1;
    }
    result + &source[copied..]
}

pub(super) fn is_in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn tags(source: &str) -> Vec<Range<usize>> {
    let mut tags = Vec::new();
    let mut place = 0;
    let mut is_raw = false;
    while let Some(open) = source[place..].find('{').map(|at| place + at) {
        let rest = &source[open..];
        let length = match rest.as_bytes().get(1) {
            Some(b'%') if is_raw && !is_statement(rest, "endraw") => None,
            Some(b'%') => length_of_code(rest, "%}"),
            Some(b'{') if !is_raw => {
                place = open + length_of_code(rest, "}}").unwrap_or(DELIMITER);
                continue;
            }
            Some(b'#') if !is_raw => rest[DELIMITER..].find("#}").map(|at| at + 2 * DELIMITER),
            _ => None,
        };
        let Some(length) = length else {
            place = open + 1;
            continue;
        };
        is_raw = is_statement(rest, "raw");
        place = open + length;
        tags.push(open..place);
    }
    tags
}

fn is_statement(tag: &str, name: &str) -> bool {
    let content = tag.strip_prefix("{%").unwrap_or_default();
    let content = content.strip_prefix(['-', '+']).unwrap_or(content);
    let rest = content.trim_start().strip_prefix(name);
    rest.is_some_and(|rest| !rest.starts_with(is_in_word))
}

fn length_of_code(tag: &str, close: &str) -> Option<usize> {
    let mut quote = None;
    let mut is_escaped = false;
    for (place, c) in tag.char_indices().skip(DELIMITER) {
        match quote {
            Some(_) if is_escaped => is_escaped = false,
            Some(_) if c == '\\' => is_escaped = true,
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if tag[place..].starts_with(close) => return Some(place + close.len()),
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None => {}
        }
    }
    None
}

fn is_blank(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\r'))
}
