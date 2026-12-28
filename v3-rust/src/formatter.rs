use directories::ProjectDirs;
use std::fs;
use std::path::PathBuf;

/// Wispr Flow-style deterministic formatter for AVA v2:
/// - Strips Whisper artifacts, self-corrections ("scratch that"), & fillers
/// - Removes stuttered duplicate words & fixes contractions/custom spelling (`autocorrect.txt`)
/// - Normalizes spoken punctuation ("colon", "question mark", "new line", etc.)
/// - Splits plural bullet cues ("in bullet points A, B, and C") into individual bullets
/// - Supports explicit single bullets and 1-10 numbered / ordinal lists
/// - Preserves clean brand casing ("Aava" -> "AVA", "Agnaa")
pub fn format_transcript(raw: &str) -> String {
    let cleaned = strip_artifacts_and_fillers(raw);
    if cleaned.is_empty() {
        return String::new();
    }

    let corrected = apply_self_corrections(&cleaned);
    let deduped = dedupe_stuttered_words(&corrected);
    let with_punct = replace_spoken_punctuation(&deduped);
    let with_newlines = replace_spoken_newlines(&with_punct);
    let with_bullets = format_bullet_cues(&with_newlines);
    let with_plural_split = expand_plural_bullet_lists(&with_bullets);
    let with_numbered = format_numbered_cues(&with_plural_split);
    let auto = apply_autocorrect(&with_numbered);

    normalize_output(&auto)
}

fn strip_artifacts_and_fillers(input: &str) -> String {
    let mut out = input.to_string();

    for (open, close) in [('[', ']'), ('(', ')')] {
        while let Some(start) = out.find(open) {
            if let Some(rel_end) = out[start..].find(close) {
                let end = start + rel_end + 1;
                out.replace_range(start..end, " ");
            } else {
                break;
            }
        }
    }

    let fillers = ["um", "uh", "uhm", "umm", "uhh", "er", "ah", "hmm"];
    let words: Vec<&str> = out.split_whitespace().collect();
    let mut kept = Vec::with_capacity(words.len());

    for w in words {
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if fillers.contains(&bare.as_str()) {
            continue;
        }
        kept.push(w);
    }

    let joined = kept.join(" ");
    joined
        .trim_start_matches(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .to_string()
}

fn apply_self_corrections(input: &str) -> String {
    let mut s = input.to_string();
    for cue in ["scratch that,", "scratch that.", "scratch that", "cancel that,", "cancel that"] {
        loop {
            let lower = s.to_lowercase();
            let Some(pos) = lower.find(cue) else {
                break;
            };
            // Skip any punctuation immediately preceding "scratch that" so we drop the last sentence
            let before_trimmed = s[..pos].trim_end_matches(|c: char| {
                c == '.' || c == '!' || c == '?' || c == ',' || c.is_whitespace()
            });
            let cut_from = before_trimmed
                .rfind(|c: char| c == '.' || c == '!' || c == '?' || c == '\n')
                .map(|i| i + 1)
                .unwrap_or(0);
            let after = pos + cue.len();
            let rest = s[after..].trim_start_matches(|c: char| c == ',' || c.is_whitespace());
            let prefix = s[..cut_from].trim_end();
            s = if prefix.is_empty() {
                rest.to_string()
            } else if rest.is_empty() {
                prefix.to_string()
            } else {
                format!("{prefix} {rest}")
            };
        }
    }
    s.trim().to_string()
}

fn replace_spoken_punctuation(input: &str) -> String {
    let mut s = input.to_string();
    for (phrase, replacement) in [
        (" question mark.", "?"),
        (" question mark,", "?"),
        (" question mark", "?"),
        (" exclamation mark.", "!"),
        (" exclamation mark,", "!"),
        (" exclamation mark", "!"),
        (" exclamation point.", "!"),
        (" exclamation point,", "!"),
        (" exclamation point", "!"),
        (" full stop.", "."),
        (" full stop", "."),
        (" colon ", ": "),
        (" colon.", ":"),
        (" colon,", ":"),
        (" semicolon ", "; "),
        (" semicolon.", ";"),
        (" semicolon,", ";"),
    ] {
        s = replace_case_insensitive(&s, phrase, replacement);
    }
    s
}

fn replace_spoken_newlines(input: &str) -> String {
    let mut s = input.to_string();
    for (phrase, replacement) in [
        ("new paragraph.", "\n\n"),
        ("new paragraph,", "\n\n"),
        ("new paragraph", "\n\n"),
        ("next paragraph.", "\n\n"),
        ("next paragraph,", "\n\n"),
        ("next paragraph", "\n\n"),
        ("new line.", "\n"),
        ("new line,", "\n"),
        ("new line", "\n"),
        ("next line.", "\n"),
        ("next line,", "\n"),
        ("next line", "\n"),
        ("newline.", "\n"),
        ("newline", "\n"),
    ] {
        s = replace_case_insensitive(&s, phrase, replacement);
    }
    s
}

const PLURAL_BULLET_MARKER: &str = "\n-• ";

fn format_bullet_cues(input: &str) -> String {
    let mut s = input.to_string();
    // Plural cues use a temporary marker so expand_plural_bullet_lists can split items cleanly
    for cue in [
        "write down these points",
        "write these in bullet points",
        "in bullet points",
        "as bullet points",
        "next bullet points",
        "new bullet points",
        "these bullet points",
        "bullet points",
    ] {
        s = replace_case_insensitive(&s, cue, PLURAL_BULLET_MARKER);
    }
    for cue in [
        "next bullet point",
        "new bullet point",
        "bullet point",
        "next bullet",
        "new bullet",
        "add a bullet",
    ] {
        s = replace_case_insensitive(&s, cue, "\n- ");
    }
    s
}

fn expand_plural_bullet_lists(input: &str) -> String {
    let mut out_lines = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("-• ") {
            let clean_rest = rest
                .trim_start_matches(|c: char| c == ':' || c == ',' || c == '.' || c.is_whitespace());
            let items = split_list_items(clean_rest);
            if items.len() >= 2 {
                for item in items {
                    out_lines.push(format!("- {item}"));
                }
            } else {
                out_lines.push(format!("- {clean_rest}"));
            }
        } else {
            out_lines.push(line.to_string());
        }
    }
    out_lines.join("\n")
}

fn split_list_items(raw: &str) -> Vec<String> {
    let clean = raw.trim().trim_end_matches('.');
    if clean.is_empty() {
        return Vec::new();
    }

    // First split on commas or semicolons; then split trailing ", and X" / " and X"
    let mut parts: Vec<String> = Vec::new();
    for seg in clean.split([',', ';']) {
        let s = seg.trim();
        if s.is_empty() {
            continue;
        }
        let s_no_and = s
            .strip_prefix("and ")
            .or_else(|| s.strip_prefix("And "))
            .unwrap_or(s)
            .trim();
        if let Some((left, right)) = split_single_and(s_no_and) {
            if !left.is_empty() {
                parts.push(left.to_string());
            }
            if !right.is_empty() {
                parts.push(right.to_string());
            }
        } else if !s_no_and.is_empty() {
            parts.push(s_no_and.to_string());
        }
    }

    // Only auto-split when fragments look like concise list items (<= 7 words each)
    if parts.len() >= 2 && parts.iter().all(|p| p.split_whitespace().count() <= 7) {
        parts
    } else {
        vec![raw.trim().to_string()]
    }
}

fn split_single_and(seg: &str) -> Option<(&str, &str)> {
    let lower = seg.to_lowercase();
    let idx = lower.find(" and ")?;
    let left = seg[..idx].trim();
    let right = seg[idx + 5..].trim();
    if left.split_whitespace().count() <= 3 && right.split_whitespace().count() <= 4 {
        Some((left, right))
    } else {
        None
    }
}

fn format_numbered_cues(input: &str) -> String {
    let mut s = input.to_string();

    let explicit = [
        ("point 10", "\n10. "),
        ("point ten", "\n10. "),
        ("point 1", "\n1. "),
        ("point 2", "\n2. "),
        ("point 3", "\n3. "),
        ("point 4", "\n4. "),
        ("point 5", "\n5. "),
        ("point 6", "\n6. "),
        ("point 7", "\n7. "),
        ("point 8", "\n8. "),
        ("point 9", "\n9. "),
        ("point one", "\n1. "),
        ("point two", "\n2. "),
        ("point three", "\n3. "),
        ("point four", "\n4. "),
        ("point five", "\n5. "),
        ("point six", "\n6. "),
        ("point seven", "\n7. "),
        ("point eight", "\n8. "),
        ("point nine", "\n9. "),
        ("item 1", "\n1. "),
        ("item 2", "\n2. "),
        ("item 3", "\n3. "),
        ("item 4", "\n4. "),
        ("item 5", "\n5. "),
        ("item one", "\n1. "),
        ("item two", "\n2. "),
        ("item three", "\n3. "),
        ("item four", "\n4. "),
        ("item five", "\n5. "),
        ("step 1", "\n1. "),
        ("step 2", "\n2. "),
        ("step 3", "\n3. "),
        ("step 4", "\n4. "),
        ("step 5", "\n5. "),
        ("step one", "\n1. "),
        ("step two", "\n2. "),
        ("step three", "\n3. "),
        ("number one", "\n1. "),
        ("number two", "\n2. "),
        ("number three", "\n3. "),
        ("number four", "\n4. "),
        ("number five", "\n5. "),
    ];
    for (cue, replacement) in explicit {
        s = replace_case_insensitive(&s, cue, replacement);
    }

    let lower = s.to_lowercase();
    let has_first = contains_word(&lower, "first") || contains_word(&lower, "firstly");
    let has_second = contains_word(&lower, "second") || contains_word(&lower, "secondly");

    if has_first && has_second {
        for (cue, replacement) in [
            ("firstly,", "\n1. "),
            ("firstly ", "\n1. "),
            ("first,", "\n1. "),
            ("first ", "\n1. "),
            ("secondly,", "\n2. "),
            ("secondly ", "\n2. "),
            ("second,", "\n2. "),
            ("second ", "\n2. "),
            ("thirdly,", "\n3. "),
            ("thirdly ", "\n3. "),
            ("third,", "\n3. "),
            ("third ", "\n3. "),
            ("fourth,", "\n4. "),
            ("fourth ", "\n4. "),
            ("fifth,", "\n5. "),
            ("fifth ", "\n5. "),
        ] {
            s = replace_case_insensitive(&s, cue, replacement);
        }
    }

    s
}

fn dedupe_stuttered_words(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for (li, line) in input.split('\n').enumerate() {
        if li > 0 {
            out.push('\n');
        }
        let mut prev_bare: Option<String> = None;
        let mut first = true;
        for tok in line.split(' ') {
            if tok.is_empty() {
                continue;
            }
            let bare = tok.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            let has_punct_end = tok.ends_with('.') || tok.ends_with(',') || tok.ends_with('?') || tok.ends_with('!');
            if !bare.is_empty()
                && !bare.chars().all(|c| c.is_ascii_digit())
                && prev_bare.as_deref() == Some(bare.as_str())
                && !has_punct_end
            {
                continue;
            }
            if !first {
                out.push(' ');
            }
            first = false;
            out.push_str(tok);
            prev_bare = if bare.is_empty() || has_punct_end {
                None
            } else {
                Some(bare)
            };
        }
    }
    out
}

fn apply_autocorrect(input: &str) -> String {
    let custom_rules = load_autocorrect_rules();
    let mut out = String::with_capacity(input.len());

    for (li, line) in input.split('\n').enumerate() {
        if li > 0 {
            out.push('\n');
        }
        let mut first_tok = true;
        for tok in line.split(' ') {
            if !first_tok {
                out.push(' ');
            }
            first_tok = false;

            let fixed = replace_token_preserving_punct(tok, &custom_rules);
            out.push_str(&fixed);
        }
    }
    out
}

fn replace_token_preserving_punct(tok: &str, custom_rules: &[(String, String)]) -> String {
    let lead_len = tok
        .find(|c: char| c.is_alphanumeric() || c == '\'')
        .unwrap_or(tok.len());
    let prefix = &tok[..lead_len];
    let rest = &tok[lead_len..];
    let trail_idx = rest
        .rfind(|c: char| c.is_alphanumeric() || c == '\'')
        .map(|i| i + rest[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1))
        .unwrap_or(0);
    let core = &rest[..trail_idx];
    let suffix = &rest[trail_idx..];

    if core.is_empty() {
        return tok.to_string();
    }

    let low = core.to_lowercase();

    // User-learned exact overrides take top priority
    for (wrong, right) in custom_rules {
        if &low == wrong {
            return format!("{prefix}{right}{suffix}");
        }
    }

    // Built-in safe spelling, pronoun, contraction, and brand fixes
    let replacement = match low.as_str() {
        "aava" | "vspir" | "avaapp" => Some("AVA"),
        "agnaa" => Some("Agnaa"),
        "i" => Some("I"),
        "im" | "i'm" => Some("I'm"),
        "ive" | "i've" => Some("I've"),
        "ill" => {
            if core == "ill" {
                None // keep lowercase "ill" ("feeling ill"); only "I'll" when explicitly contracted
            } else {
                None
            }
        }
        "i'll" => Some("I'll"),
        "id" => None,
        "i'd" => Some("I'd"),
        "dont" => Some("don't"),
        "cant" => Some("can't"),
        "wont" => Some("won't"),
        "didnt" => Some("didn't"),
        "doesnt" => Some("doesn't"),
        "isnt" => Some("isn't"),
        "arent" => Some("aren't"),
        "wasnt" => Some("wasn't"),
        "werent" => Some("weren't"),
        "havent" => Some("haven't"),
        "hasnt" => Some("hasn't"),
        "hadnt" => Some("hadn't"),
        "shouldnt" => Some("shouldn't"),
        "wouldnt" => Some("wouldn't"),
        "couldnt" => Some("couldn't"),
        "teh" => Some("the"),
        "recieve" => Some("receive"),
        "seperate" => Some("separate"),
        "definately" => Some("definitely"),
        "occured" => Some("occurred"),
        _ => None,
    };

    if let Some(r) = replacement {
        format!("{prefix}{r}{suffix}")
    } else {
        tok.to_string()
    }
}

fn autocorrect_file_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "agnaa", "ava").map(|d| d.data_dir().join("autocorrect.txt"))
}

fn load_autocorrect_rules() -> Vec<(String, String)> {
    let Some(path) = autocorrect_file_path() else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_autocorrect_rules(&content)
}

fn parse_autocorrect_rules(content: &str) -> Vec<(String, String)> {
    let mut rules = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((wrong, right)) = trimmed.split_once("=>") {
            let w = wrong.trim().to_lowercase();
            let r = right.trim().to_string();
            if !w.is_empty() && !r.is_empty() {
                rules.push((w, r));
            }
        }
    }
    rules
}

fn normalize_output(input: &str) -> String {
    let mut lines = Vec::new();
    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !lines.is_empty() && lines.last().map(|l: &String| !l.is_empty()).unwrap_or(false) {
                lines.push(String::new());
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("- ") {
            let clean = capitalize_first(
                rest.trim_start_matches(|c: char| c == ',' || c == ':' || c == '.' || c.is_whitespace()),
            );
            if !clean.is_empty() {
                lines.push(format!("- {clean}"));
            }
        } else if let Some((prefix, rest)) = split_numbered_prefix(trimmed) {
            let clean = capitalize_first(
                rest.trim_start_matches(|c: char| c == ',' || c == ':' || c == '.' || c.is_whitespace()),
            );
            if !clean.is_empty() {
                lines.push(format!("{prefix} {clean}"));
            }
        } else {
            lines.push(capitalize_first(trimmed));
        }
    }

    lines.join("\n").trim().to_string()
}

fn split_numbered_prefix(line: &str) -> Option<(&str, &str)> {
    let dot_pos = line.find(". ")?;
    let prefix = &line[..=dot_pos];
    let num_part = &line[..dot_pos];
    if !num_part.is_empty() && num_part.chars().all(|c| c.is_ascii_digit()) {
        Some((prefix, &line[dot_pos + 2..]))
    } else {
        None
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn contains_word(haystack_lower: &str, word: &str) -> bool {
    haystack_lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == word)
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    let lower_haystack = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    let mut result = String::with_capacity(haystack.len());
    let mut last_end = 0;

    for (start, _) in lower_haystack.match_indices(&lower_needle) {
        result.push_str(&haystack[last_end..start]);
        result.push_str(replacement);
        last_end = start + needle.len();
    }
    result.push_str(&haystack[last_end..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_fillers_and_artifacts() {
        let raw = "[BLANK_AUDIO] Um, I think uh we should ship this today.";
        assert_eq!(format_transcript(raw), "I think we should ship this today.");
    }

    #[test]
    fn formats_bullet_points() {
        let raw = "Here is the plan bullet point fix the bug bullet point write tests";
        assert_eq!(
            format_transcript(raw),
            "Here is the plan\n- Fix the bug\n- Write tests"
        );
    }

    #[test]
    fn formats_plural_bullet_points() {
        let raw = "Okay, write down these things in bullet points Apple, Ball, Cat, Dog, and Fish.";
        assert_eq!(
            format_transcript(raw),
            "Okay, write down these things\n- Apple\n- Ball\n- Cat\n- Dog\n- Fish"
        );
    }

    #[test]
    fn formats_numbered_list_even_without_commas() {
        let raw = "We need to: first open the app second speak clearly third paste it.";
        assert_eq!(
            format_transcript(raw),
            "We need to:\n1. Open the app\n2. Speak clearly\n3. Paste it."
        );
    }

    #[test]
    fn formats_point_cues() {
        let raw = "Action items colon point 1 finalize design point 2 ship binary";
        assert_eq!(
            format_transcript(raw),
            "Action items:\n1. Finalize design\n2. Ship binary"
        );
    }

    #[test]
    fn applies_scratch_that_and_brand_fix() {
        let raw = "Meet at 3 PM. Scratch that, upgrade Aava question mark";
        assert_eq!(format_transcript(raw), "Upgrade AVA?");
    }

    #[test]
    fn dedupes_stuttered_words_and_fixes_contractions() {
        let raw = "like the semi-ground underground underground or dont we know i'm ready";
        assert_eq!(
            format_transcript(raw),
            "Like the semi-ground underground or don't we know I'm ready"
        );
    }

    #[test]
    fn parses_autocorrect_rules_cleanly() {
        let rules = parse_autocorrect_rules("# comment\nselah => cellar\ncharge => chat");
        assert_eq!(
            replace_token_preserving_punct("Selah,", &rules),
            "cellar,"
        );
    }
}
