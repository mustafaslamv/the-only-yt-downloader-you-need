//! Right-to-left display helper for titles and other user-facing text.
//!
//! egui draws text strictly left-to-right and does not run the Unicode bidi algorithm or Arabic
//! contextual shaping. To show Arabic titles correctly we reshape Arabic letters to their
//! contextual presentation forms and reorder each line into visual order before handing it to
//! egui. The original text is never modified, so history and file names stay untouched.

use std::borrow::Cow;

use unicode_bidi::BidiInfo;

/// True when the text contains characters from an RTL script (Arabic, Hebrew, Syriac, Thaana...).
pub fn has_rtl(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch as u32,
            0x0590..=0x08FF
                | 0x200F
                | 0x202B
                | 0x202E
                | 0xFB1D..=0xFDFF
                | 0xFE70..=0xFEFF
                | 0x1EE00..=0x1EEFF
        )
    })
}

/// Convert logical-order text into a left-to-right visual string for egui.
///
/// Text without RTL characters is returned borrowed and unchanged, so the common case costs
/// nothing. Mixed titles such as `Wegz - Switch | وجز - سويتش` keep the English part in place and
/// display the Arabic part reading right-to-left.
pub fn display(text: &str) -> Cow<'_, str> {
    if !has_rtl(text) {
        return Cow::Borrowed(text);
    }
    let shaped = shape_paragraphs(text);
    let mut out = String::with_capacity(shaped.len());
    for (index, paragraph) in shaped.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&visual_paragraph(paragraph));
    }
    Cow::Owned(out)
}

/// Shape Arabic letters while keeping logical order. ArabicV2 is not used, so standalone letters
/// also become presentation forms; common system UI fonts include them.
fn shape_paragraphs(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, paragraph) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&arabic::reshape(paragraph, arabic::Direction::Logical));
    }
    out
}

fn visual_paragraph(paragraph: &str) -> String {
    if paragraph.is_empty() {
        return String::new();
    }
    let bidi = BidiInfo::new(paragraph, None);
    let Some(para) = bidi.paragraphs.first() else {
        return paragraph.to_string();
    };
    let (levels, runs) = bidi.visual_runs(para, 0..paragraph.len());
    let mut out = String::with_capacity(paragraph.len());
    for run in runs {
        let rtl = levels.get(run.start).is_some_and(|level| level.is_rtl());
        if rtl {
            for ch in paragraph[run].chars().rev() {
                out.push(mirror(ch));
            }
        } else {
            out.push_str(&paragraph[run]);
        }
    }
    out
}

/// UBA rule L4: mirrored punctuation inside RTL runs.
fn mirror(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_plain_text_untouched_and_borrowed() {
        let text = "Me at the zoo";
        assert!(!has_rtl(text));
        assert!(matches!(display(text), Cow::Borrowed("Me at the zoo")));
    }

    #[test]
    fn shapes_and_reverses_pure_arabic() {
        // "رمضان عاد" -> shaped logical form, then reversed for a left-to-right renderer.
        let logical = arabic::reshape("رمضان عاد", arabic::Direction::Logical);
        let visual = display("رمضان عاد").into_owned();
        assert_ne!(visual, "رمضان عاد");
        assert!(visual.chars().any(|ch| ('\u{FE70}'..='\u{FEFF}').contains(&ch)));
        let reversed: String = logical.chars().rev().collect();
        assert_eq!(visual, reversed);
    }

    #[test]
    fn keeps_latin_prefix_before_arabic_segment() {
        let text = "Wegz - Switch | وجز - سويتش";
        let visual = display(text).into_owned();
        assert!(visual.starts_with("Wegz - Switch | "));
        assert!(visual.chars().any(|ch| ('\u{FE70}'..='\u{FEFF}').contains(&ch)));
    }

    #[test]
    fn mirrors_brackets_in_rtl_text() {
        let visual = display("(رمضان)").into_owned();
        let chars: Vec<char> = visual.chars().collect();
        assert_eq!(chars.first(), Some(&'('));
        assert_eq!(chars.last(), Some(&')'));
    }

    #[test]
    fn preserves_newlines_between_paragraphs() {
        let visual = display("Me at the zoo\nرمضان عاد").into_owned();
        let lines: Vec<&str> = visual.split('\n').collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "Me at the zoo");
        assert_ne!(lines[1], "رمضان عاد");
    }
}
