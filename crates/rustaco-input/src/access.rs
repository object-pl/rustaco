//! Accessibility data for a text area, as plain data.
//!
//! [`snapshot`] reads the document around the primary caret: the line it is on, the selection,
//! a few lines of context and the diagnostic under the caret. The UI layer turns that into
//! whatever its platform wants (AccessKit text-run nodes and a text selection, an ARIA
//! mirror, a screen-reader announcement). No platform types appear here.

use std::ops::Range;

use rustaco_core::{Document, line_len, word_at};

/// How serious a diagnostic is, most serious first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Hint,
}

impl Severity {
    /// The word a screen reader says.
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "information",
            Severity::Hint => "hint",
        }
    }
}

/// A diagnostic for the snapshot to pick from. Hosts build these from their language
/// server's answers.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AccessDiagnostic {
    /// Char offsets in the document.
    pub range: Range<usize>,
    pub severity: Severity,
    pub message: String,
}

impl AccessDiagnostic {
    pub fn new(range: Range<usize>, severity: Severity, message: impl Into<String>) -> Self {
        Self { range, severity, message: message.into() }
    }
}

/// One line of the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessLine {
    /// Zero-based line number.
    pub line: usize,
    /// Char offset of the line's first char.
    pub start: usize,
    /// The text without its line break.
    pub text: String,
}

/// A line and column, both zero-based, the column in chars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessPosition {
    pub line: usize,
    pub column: usize,
}

/// The selection, when it is not just a caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessSelection {
    pub start: AccessPosition,
    pub end: AccessPosition,
    /// Chars selected.
    pub chars: usize,
    /// The selected text, cut at `AccessOptions::max_selection_chars`.
    pub text: String,
    pub truncated: bool,
}

/// What [`snapshot`] reports.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AccessSnapshot {
    pub caret: AccessPosition,
    pub line_count: usize,
    /// The line the caret is on.
    pub line: AccessLine,
    /// Lines before and after the caret's line, nearest last/first, up to the option.
    pub before: Vec<AccessLine>,
    pub after: Vec<AccessLine>,
    pub selection: Option<AccessSelection>,
    /// The word at the caret, empty when there is none.
    pub word: String,
    /// The char after the caret, `None` at the end of the document.
    pub char_after: Option<char>,
    /// The most serious diagnostic covering the caret (the first one when several tie).
    pub diagnostic: Option<AccessDiagnostic>,
    /// How many diagnostics touch the caret's line.
    pub line_diagnostics: usize,
    /// More than one cursor is active; only the primary is described.
    pub multiple_cursors: bool,
}

impl AccessSnapshot {
    /// A sentence for a screen reader when the caret arrives here: position, the diagnostic
    /// if there is one, and the selection if there is one.
    pub fn announcement(&self) -> String {
        let mut text =
            format!("Line {} of {}, column {}.", self.caret.line + 1, self.line_count, self.caret.column + 1);
        if let Some(d) = &self.diagnostic {
            text.push_str(&format!(" {}: {}.", d.severity.label(), d.message.trim_end_matches('.')));
        }
        if let Some(s) = &self.selection {
            text.push_str(&format!(" {} characters selected.", s.chars));
        }
        if self.multiple_cursors {
            text.push_str(" Multiple cursors.");
        }
        text
    }
}

/// How much [`snapshot`] collects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AccessOptions {
    /// Lines of context on each side of the caret's line.
    pub context_lines: usize,
    /// Longest selected text to copy into the snapshot, in chars.
    pub max_selection_chars: usize,
    /// Longest line text to copy, in chars.
    pub max_line_chars: usize,
}

impl Default for AccessOptions {
    fn default() -> Self {
        Self { context_lines: 2, max_selection_chars: 1000, max_line_chars: 2000 }
    }
}

fn access_line(doc: &Document, line: usize, max_chars: usize) -> AccessLine {
    let rope = doc.rope();
    let len = line_len(rope, line);
    let start = rope.line_to_char(line);
    AccessLine { line, start, text: rope.slice(start..start + len.min(max_chars)).to_string() }
}

/// Describes the primary caret of `doc` for assistive technology.
pub fn snapshot(doc: &Document, diagnostics: &[AccessDiagnostic], options: &AccessOptions) -> AccessSnapshot {
    let rope = doc.rope();
    let sel = doc.selections().primary();
    let position = |at: usize| {
        let line = rope.char_to_line(at);
        AccessPosition { line, column: at - rope.line_to_char(line) }
    };
    let caret = position(sel.head);
    // A document ending in a line break has an empty last line, which counts.
    let line_count = rope.len_lines();
    let line = access_line(doc, caret.line, options.max_line_chars);
    let before = (caret.line.saturating_sub(options.context_lines)..caret.line)
        .map(|l| access_line(doc, l, options.max_line_chars))
        .collect();
    let after = (caret.line + 1..(caret.line + 1 + options.context_lines).min(line_count))
        .map(|l| access_line(doc, l, options.max_line_chars))
        .collect();
    let selection = (!sel.is_empty()).then(|| {
        let chars = sel.end() - sel.start();
        let shown = chars.min(options.max_selection_chars);
        AccessSelection {
            start: position(sel.start()),
            end: position(sel.end()),
            chars,
            text: rope.slice(sel.start()..sel.start() + shown).to_string(),
            truncated: shown < chars,
        }
    });
    let (wa, wb) = word_at(rope, sel.head);
    let word = if wa < wb && rope.slice(wa..wb).chars().any(char::is_alphanumeric) {
        rope.slice(wa..wb).to_string()
    } else {
        String::new()
    };
    let (line_start, line_end) = (line.start, line.start + line_len(rope, caret.line));
    let covers = |d: &&AccessDiagnostic| {
        // A caret at the end of a range still touches it; an empty range covers its point.
        d.range.start <= sel.head && sel.head <= d.range.end.max(d.range.start)
    };
    let diagnostic = diagnostics.iter().filter(covers).min_by_key(|d| d.severity).cloned();
    let line_diagnostics =
        diagnostics.iter().filter(|d| d.range.start <= line_end && d.range.end >= line_start).count();
    AccessSnapshot {
        caret,
        line_count,
        line,
        before,
        after,
        selection,
        word,
        char_after: (sel.head < rope.len_chars()).then(|| rope.char(sel.head)),
        diagnostic,
        line_diagnostics,
        multiple_cursors: doc.selections().len() > 1,
    }
}

#[cfg(test)]
mod tests {
    use rustaco_core::{Selection, Selections};

    use super::*;

    fn doc(text: &str, anchor: usize, head: usize) -> Document {
        let mut d = Document::new(text);
        d.set_selections(Selections::single(Selection::new(anchor, head)));
        d
    }

    const SRC: &str = "fn main() {\n    let x = 1;\n    println!(\"{x}\");\n}\n";

    #[test]
    fn describes_the_caret_line_and_its_surroundings() {
        // Caret inside `let` on line 1: offset 12 is the line start, +4 spaces, +1.
        let d = doc(SRC, 17, 17);
        let s = snapshot(&d, &[], &AccessOptions::default());
        assert_eq!(s.caret, AccessPosition { line: 1, column: 5 });
        assert_eq!(s.line.text, "    let x = 1;");
        assert_eq!(s.line.start, 12);
        assert_eq!(s.before.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["fn main() {"]);
        assert_eq!(s.after.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["    println!(\"{x}\");", "}"]);
        assert_eq!(s.line_count, 5);
        assert_eq!(s.word, "let");
        assert_eq!(s.char_after, Some('e'));
        assert!(s.selection.is_none() && s.diagnostic.is_none());
        assert_eq!(s.announcement(), "Line 2 of 5, column 6.");
    }

    #[test]
    fn reports_the_selection_with_its_text() {
        let d = doc(SRC, 16, 19);
        let s = snapshot(&d, &[], &AccessOptions::default());
        let sel = s.selection.unwrap();
        assert_eq!((sel.chars, sel.text.as_str(), sel.truncated), (3, "let", false));
        assert_eq!(sel.start, AccessPosition { line: 1, column: 4 });
        assert_eq!(sel.end, AccessPosition { line: 1, column: 7 });
        // The caret is the head, even when the selection runs backwards.
        let back = snapshot(&doc(SRC, 19, 16), &[], &AccessOptions::default());
        assert_eq!(back.caret.column, 4);
        let long = AccessOptions { max_selection_chars: 2, ..AccessOptions::default() };
        let cut = snapshot(&d, &[], &long).selection.unwrap();
        assert_eq!((cut.text.as_str(), cut.truncated, cut.chars), ("le", true, 3));
        assert!(snapshot(&d, &[], &AccessOptions::default()).announcement().ends_with("3 characters selected."));
    }

    #[test]
    fn picks_the_most_serious_diagnostic_under_the_caret() {
        let d = doc(SRC, 21, 21);
        let diags = vec![
            AccessDiagnostic::new(20..21, Severity::Warning, "unused variable `x`."),
            AccessDiagnostic::new(16..23, Severity::Error, "mismatched types"),
            AccessDiagnostic::new(40..45, Severity::Hint, "elsewhere"),
        ];
        let s = snapshot(&d, &diags, &AccessOptions::default());
        assert_eq!(s.diagnostic.as_ref().unwrap().message, "mismatched types");
        assert_eq!(s.line_diagnostics, 2);
        assert_eq!(s.announcement(), "Line 2 of 5, column 10. error: mismatched types.");
        // Outside every range: none, but the line still counts those that touch it.
        let away = snapshot(&doc(SRC, 13, 13), &diags, &AccessOptions::default());
        assert!(away.diagnostic.is_none());
        assert_eq!(away.line_diagnostics, 2);
        // The message loses a trailing full stop so the sentence has one.
        let warn = snapshot(&d, &diags[..1], &AccessOptions::default());
        assert!(warn.announcement().contains("warning: unused variable `x`."));
    }

    #[test]
    fn handles_the_ends_of_the_document() {
        let d = doc("", 0, 0);
        let s = snapshot(&d, &[], &AccessOptions::default());
        assert_eq!((s.line.text.as_str(), s.char_after, s.line_count), ("", None, 1));
        assert!(s.before.is_empty() && s.after.is_empty() && s.word.is_empty());
        // After the final line break the caret is on an empty last line.
        let end = snapshot(&doc("a\n", 2, 2), &[], &AccessOptions::default());
        assert_eq!(end.caret, AccessPosition { line: 1, column: 0 });
        assert_eq!(end.before[0].text, "a");
        // Punctuation is not a word.
        assert_eq!(snapshot(&doc("a + b", 2, 2), &[], &AccessOptions::default()).word, "");
    }

    #[test]
    fn notes_multiple_cursors_and_clips_long_lines() {
        let mut d = Document::new("abc\ndef");
        d.set_selections(Selections::new(vec![Selection::cursor(1), Selection::cursor(5)], 1));
        let s = snapshot(&d, &[], &AccessOptions::default());
        assert!(s.multiple_cursors);
        assert_eq!(s.caret.line, 1);
        assert!(s.announcement().ends_with("Multiple cursors."));
        let opts = AccessOptions { max_line_chars: 2, ..AccessOptions::default() };
        assert_eq!(snapshot(&d, &[], &opts).line.text, "de");
    }
}
