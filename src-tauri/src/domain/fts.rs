//! Safe FTS5 MATCH expression construction.
//!
//! User text is never interpolated into a MATCH expression. It is tokenized
//! into alphanumeric terms, each term is wrapped in double quotes (FTS5 string
//! literal — no operators, columns or syntax can be injected), and terms are
//! joined with OR. The resulting expression is passed as a bound parameter.

const STOPWORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from", "how", "i", "in", "is", "it", "me",
    "of", "on", "or", "please", "that", "the", "this", "to", "was", "what", "when", "where", "which", "who", "why", "with",
    "you", "your", "explain", "tell", "about",
];

/// Extract normalized search terms (lowercase alphanumeric runs, ≥ 2 chars, no stopwords, ≤ 24 terms, deduplicated).
pub fn terms(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in input.split(|c: char| !c.is_alphanumeric()) {
        let t = raw.to_lowercase();
        if t.chars().count() < 2 || STOPWORDS.contains(&t.as_str()) || out.contains(&t) {
            continue;
        }
        out.push(t);
        if out.len() >= 24 {
            break;
        }
    }
    out
}

/// Build an FTS5 MATCH expression (OR of quoted terms). `None` if no usable terms.
pub fn match_expression(input: &str) -> Option<String> {
    let t = terms(input);
    if t.is_empty() {
        return None;
    }
    // Terms are alphanumeric only, so they cannot contain a double quote; quoting
    // is still applied so FTS5 treats keywords like AND/NEAR as plain text.
    Some(t.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" OR "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operators_and_quotes_cannot_be_injected() {
        let e = match_expression("NEAR(\"x\" y) OR col:secret* AND -foo \"; DROP TABLE x").unwrap();
        assert!(!e.contains(':') && !e.contains('*') && !e.contains('(') && !e.contains(';'));
        assert!(e.contains("\"near\""));
        assert!(e.split(" OR ").all(|p| p.starts_with('"') && p.ends_with('"') && p.matches('"').count() == 2));
    }

    #[test]
    fn stopwords_and_duplicates_dropped() {
        assert_eq!(terms("What is the WACC, the wacc?"), vec!["wacc".to_string()]);
        assert!(match_expression("is the a").is_none());
        assert_eq!(terms("Kosten van kapitaal — coût"), vec!["kosten", "van", "kapitaal", "coût"]);
    }
}
