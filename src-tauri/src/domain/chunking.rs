//! Page-aware, paragraph-aware chunking and extraction-quality assessment.
//!
//! Chunks never cross page/slide boundaries so every chunk keeps an exact
//! page reference. Target size is 400–800 tokens (estimated as chars / 4);
//! long pages are split at paragraph (then sentence) boundaries with a limited
//! one-paragraph overlap.

use serde::{Deserialize, Serialize};

pub const TARGET_MIN_TOKENS: usize = 400;
pub const TARGET_MAX_TOKENS: usize = 800;
const CHARS_PER_TOKEN: usize = 4;
/// An overlap paragraph is only carried forward if it is short.
const MAX_OVERLAP_CHARS: usize = 600;

/// Extracted text of one physical page / slide (or the single "page" of a text file).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PageText {
    /// 0-based physical index. Never invented: comes from the extractor.
    pub page_index: i64,
    /// Printed label ("14", "iv"); empty when the format has no pages.
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Ok,
    LowText,
    Garbled,
}

impl Quality {
    pub fn as_str(&self) -> &'static str {
        match self {
            Quality::Ok => "ok",
            Quality::LowText => "low_text",
            Quality::Garbled => "garbled",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChunkDraft {
    pub page_index: i64,
    pub label: String,
    /// Ordinal within the document version.
    pub ordinal: i64,
    pub text: String,
    /// Character range within the page text (chars, not bytes).
    pub char_start: i64,
    pub char_end: i64,
    pub token_estimate: i64,
    pub quality: Quality,
}

pub fn estimate_tokens(s: &str) -> usize {
    s.chars().count().div_ceil(CHARS_PER_TOKEN)
}

/// Assess one page's extracted text.
/// * `LowText`: under 40 non-whitespace characters (image-only slide or scanned page).
/// * `Garbled`: fewer than half of the visible characters are letters/digits, or
///   many replacement characters (broken font encoding).
pub fn assess_quality(text: &str) -> Quality {
    let visible: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if visible.len() < 40 {
        return Quality::LowText;
    }
    let alnum = visible.iter().filter(|c| c.is_alphanumeric()).count();
    let replacement = visible.iter().filter(|c| **c == '\u{FFFD}').count();
    if (alnum as f64) / (visible.len() as f64) < 0.5 || replacement * 20 > visible.len() {
        return Quality::Garbled;
    }
    Quality::Ok
}

/// Document-level verdict from page qualities.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualitySummary {
    pub pages: usize,
    pub low_text_pages: usize,
    pub garbled_pages: usize,
    /// Most pages have no text layer — almost certainly a scan.
    pub scan_suspected: bool,
    /// The document can be used but some pages were not extracted reliably.
    pub partial: bool,
}

pub fn summarize_quality(qualities: &[Quality]) -> QualitySummary {
    let pages = qualities.len();
    let low = qualities.iter().filter(|q| **q == Quality::LowText).count();
    let garbled = qualities.iter().filter(|q| **q == Quality::Garbled).count();
    let scan_suspected = pages > 0 && low * 10 >= pages * 6; // ≥ 60 % of pages
    // Slide decks legitimately contain a few title-only slides, so a low-text
    // page alone does not make the document partial; ≥ 30 % does.
    let partial = scan_suspected || garbled > 0 || (pages > 0 && low * 10 >= pages * 3);
    QualitySummary { pages, low_text_pages: low, garbled_pages: garbled, scan_suspected, partial }
}

/// Split text into paragraphs with their char offsets. Blank lines separate
/// paragraphs; if a page has no blank lines (common in PDF extraction), single
/// lines are used.
fn paragraphs(text: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let has_blank = text.contains("\n\n") || text.contains("\r\n\r\n");
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let n = chars.len();
    let flush = |out: &mut Vec<(usize, String)>, s: usize, e: usize| {
        let piece: String = chars[s..e].iter().collect();
        let trimmed = piece.trim();
        if !trimmed.is_empty() {
            let lead = piece.chars().take_while(|c| c.is_whitespace()).count();
            out.push((s + lead, trimmed.to_string()));
        }
    };
    while i < n {
        let is_break = if has_blank {
            chars[i] == '\n' && {
                let mut j = i + 1;
                while j < n && (chars[j] == '\r' || chars[j] == ' ' || chars[j] == '\t') {
                    j += 1;
                }
                j < n && chars[j] == '\n'
            }
        } else {
            chars[i] == '\n'
        };
        if is_break {
            flush(&mut out, start, i);
            start = i + 1;
        }
        i += 1;
    }
    flush(&mut out, start, n);
    out
}

/// Split an over-long paragraph at sentence boundaries (falls back to hard windows).
fn split_long(offset: usize, para: &str, max_chars: usize) -> Vec<(usize, String)> {
    let chars: Vec<char> = para.chars().collect();
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < chars.len() {
        let hard_end = (start + max_chars).min(chars.len());
        let mut end = hard_end;
        if hard_end < chars.len() {
            // Prefer the last sentence end inside the window (but past its midpoint).
            let mid = start + max_chars / 2;
            if let Some(p) = (mid..hard_end).rev().find(|&k| matches!(chars[k], '.' | '?' | '!' | ';') && k + 1 < chars.len() && chars[k + 1].is_whitespace()) {
                end = p + 1;
            } else if let Some(p) = (mid..hard_end).rev().find(|&k| chars[k].is_whitespace()) {
                end = p;
            }
        }
        let piece: String = chars[start..end].iter().collect();
        let lead = piece.chars().take_while(|c| c.is_whitespace()).count();
        let t = piece.trim().to_string();
        if !t.is_empty() {
            out.push((offset + start + lead, t));
        }
        start = end;
    }
    out
}

/// Chunk pages. Pages with no text produce no chunks (their quality is still
/// reported by the caller via `assess_quality`).
pub fn chunk_pages(pages: &[PageText]) -> Vec<ChunkDraft> {
    let max_chars = TARGET_MAX_TOKENS * CHARS_PER_TOKEN;
    let min_chars = TARGET_MIN_TOKENS * CHARS_PER_TOKEN;
    let mut out: Vec<ChunkDraft> = Vec::new();
    let mut ordinal = 0i64;
    for page in pages {
        let quality = assess_quality(&page.text);
        let mut paras: Vec<(usize, String)> = Vec::new();
        for (off, p) in paragraphs(&page.text) {
            if p.chars().count() > max_chars {
                paras.extend(split_long(off, &p, max_chars));
            } else {
                paras.push((off, p));
            }
        }
        if paras.is_empty() {
            continue;
        }
        let mut cur: Vec<(usize, String)> = Vec::new();
        let mut cur_len = 0usize;
        let emit = |cur: &Vec<(usize, String)>, out: &mut Vec<ChunkDraft>, ordinal: &mut i64| {
            let start = cur.first().map(|(o, _)| *o).unwrap_or(0);
            let (last_off, last_text) = cur.last().unwrap();
            let end = last_off + last_text.chars().count();
            let text = cur.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n\n");
            out.push(ChunkDraft {
                page_index: page.page_index,
                label: page.label.clone(),
                ordinal: *ordinal,
                token_estimate: estimate_tokens(&text) as i64,
                text,
                char_start: start as i64,
                char_end: end as i64,
                quality,
            });
            *ordinal += 1;
        };
        for (off, p) in paras {
            let len = p.chars().count();
            if !cur.is_empty() && cur_len + len + 2 > max_chars && cur_len >= min_chars.min(max_chars / 2) {
                emit(&cur, &mut out, &mut ordinal);
                // Limited overlap: carry the last paragraph forward if it is short.
                let carry = cur.last().cloned().filter(|(_, t)| t.chars().count() <= MAX_OVERLAP_CHARS);
                cur.clear();
                cur_len = 0;
                if let Some(c) = carry {
                    cur_len = c.1.chars().count();
                    cur.push(c);
                }
            } else if !cur.is_empty() && cur_len + len + 2 > max_chars {
                emit(&cur, &mut out, &mut ordinal);
                cur.clear();
                cur_len = 0;
            }
            cur_len += len + if cur.is_empty() { 0 } else { 2 };
            cur.push((off, p));
        }
        if !cur.is_empty() {
            emit(&cur, &mut out, &mut ordinal);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(i: i64, text: &str) -> PageText {
        PageText { page_index: i, label: (i + 1).to_string(), text: text.into() }
    }

    fn sentence(n: usize) -> String {
        (0..n).map(|k| format!("Word{k} explains capital budgeting in detail.")).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn short_pages_become_one_chunk_each_and_keep_page_labels() {
        let pages = vec![page(0, "Net present value discounts future cash flows to today."), page(1, "Internal rate of return is the discount rate at which NPV equals zero.")];
        let chunks = chunk_pages(&pages);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].page_index, 0);
        assert_eq!(chunks[1].label, "2");
        assert_eq!(chunks[1].ordinal, 1);
        assert_eq!(chunks[0].char_start, 0);
    }

    #[test]
    fn long_page_splits_within_bounds_with_overlap_and_never_crosses_pages() {
        let paras: Vec<String> = (0..40).map(|_| sentence(8)).collect(); // ~ 40 * 380 chars
        let text = paras.join("\n\n");
        let chunks = chunk_pages(&[page(3, &text), page(4, "Short second page with enough text to be indexed properly here.")]);
        let p3: Vec<_> = chunks.iter().filter(|c| c.page_index == 3).collect();
        assert!(p3.len() >= 3);
        for c in &p3 {
            assert!(c.token_estimate as usize <= TARGET_MAX_TOKENS + 10, "chunk too large: {}", c.token_estimate);
        }
        for c in &p3[..p3.len() - 1] {
            assert!(c.token_estimate as usize >= TARGET_MIN_TOKENS / 2, "chunk too small: {}", c.token_estimate);
        }
        // overlap: the next chunk starts before the previous one ends
        assert!(p3[1].char_start < p3[0].char_end);
        assert_eq!(chunks.last().unwrap().page_index, 4);
        // char ranges map back to the page text
        let page_chars: Vec<char> = text.chars().collect();
        let first: String = page_chars[p3[0].char_start as usize..p3[0].char_start as usize + 20].iter().collect();
        assert!(p3[0].text.starts_with(&first));
    }

    #[test]
    fn giant_single_paragraph_is_split_at_sentences() {
        let text = sentence(200); // one paragraph, ~ 9000 chars
        let chunks = chunk_pages(&[page(0, &text)]);
        assert!(chunks.len() >= 3);
        assert!(chunks.iter().all(|c| c.token_estimate as usize <= TARGET_MAX_TOKENS + 5));
        assert!(chunks[0].text.ends_with('.'));
    }

    #[test]
    fn empty_pages_produce_no_chunks() {
        assert!(chunk_pages(&[page(0, "   \n  ")]).is_empty());
    }

    #[test]
    fn quality_detects_scans_and_garbage() {
        assert_eq!(assess_quality("Slide 3"), Quality::LowText);
        assert_eq!(assess_quality(&"\u{FFFD}#@%$ ".repeat(20)), Quality::Garbled);
        assert_eq!(assess_quality("The weighted average cost of capital blends the cost of debt and equity."), Quality::Ok);
        let scan = summarize_quality(&[Quality::LowText, Quality::LowText, Quality::LowText, Quality::Ok]);
        assert!(scan.scan_suspected && scan.partial);
        let deck = summarize_quality(&[Quality::LowText, Quality::Ok, Quality::Ok, Quality::Ok, Quality::Ok]);
        assert!(!deck.scan_suspected && !deck.partial);
    }
}
