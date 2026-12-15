use crate::plate::UndoFace;
use crate::text;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PowerChoice {
    Restart,
    PowerOff,
    Repair,
}

impl PowerChoice {
    pub const ALL: [PowerChoice; 3] = [
        PowerChoice::Restart,
        PowerChoice::PowerOff,
        PowerChoice::Repair,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

pub(crate) const MENU_PX: f32 = 30.0;
const MENU_MIN_PX: f32 = 18.0;
pub(crate) const MENU_H: u32 = 40;
pub const MENU_PAD: u32 = 18;
pub(crate) const MENU_INK: [u8; 3] = [0xf6, 0xf4, 0xef];

pub fn menu_face(label: &str) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let ink = text::line_width(font, label, MENU_PX, 0.0).ceil() as u32;
    let w = ink + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * MENU_H * 4) as usize];
    let layout = text::fit(font, label, w as f32, 1, MENU_PX, MENU_MIN_PX);
    text::draw_centred(&mut rgba, w, MENU_H, &layout, MENU_INK);
    UndoFace { rgba, w, h: MENU_H }
}

pub fn heading_face(label: &str) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let shown = label.to_uppercase();
    let ink = text::line_width(font, &shown, MENU_PX, text::tracking_for(MENU_PX)).ceil() as u32;
    let w = ink + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * MENU_H * 4) as usize];
    let layout = text::fit(font, label, w as f32, 1, MENU_PX, MENU_PX);
    text::draw_centred(&mut rgba, w, MENU_H, &layout, MENU_INK);
    UndoFace { rgba, w, h: MENU_H }
}

const DETAIL_PX: f32 = 20.0;
const DETAIL_H: u32 = 28;

/// The smallest a note's type goes before its text is cut instead.
const NOTE_MIN_PX: f32 = 17.0;
const NOTE_LINES: usize = 3;
const NOTE_LINE_H: u32 = 26;
/// The tallest a note is, which is the space a paged list keeps under its rows. A note of
/// fewer lines is shorter, so it sits close under the list.
pub const NOTE_H: u32 = NOTE_LINES as u32 * NOTE_LINE_H;

/// A sentence under a list, such as how an achievement is earned. It wraps onto up to
/// three lines and then shrinks a little before anything is cut, where `menu_detail_face`
/// keeps to one line however long the text is.
pub fn menu_note_face(text: &str, max_w: u32) -> UndoFace {
    let Some(font) = text::label_font().filter(|_| max_w > 0) else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let layout = text::fit(font, text, max_w as f32, NOTE_LINES, DETAIL_PX, NOTE_MIN_PX);
    let layout = balanced(font, layout, max_w as f32);
    let h = layout.lines.len().clamp(1, NOTE_LINES) as u32 * NOTE_LINE_H;
    let mut rgba = vec![0u8; (max_w * h * 4) as usize];
    text::draw_centred(&mut rgba, max_w, h, &layout, MENU_INK);
    UndoFace { rgba, w: max_w, h }
}

/// Breaks the same words over the same number of lines, but as evenly as they go, so the
/// last line is never one stray word under two full ones. It looks for the narrowest
/// width that still wraps to that many lines.
fn balanced(font: &fontdue::Font, layout: text::Layout, max_w: f32) -> text::Layout {
    let lines = layout.lines.len();
    if lines < 2 {
        return layout;
    }
    let words = |lines: &[String]| lines.iter().flat_map(|l| l.split_whitespace()).count();
    let all = layout.lines.join(" ");
    let wrap = |w: f32| text::wrap(font, &all, layout.px, layout.tracking, w, false);
    let fits = |w: f32| {
        let wrapped = wrap(w);
        let wide = |l: &String| text::line_width(font, l, layout.px, layout.tracking) > w;
        wrapped.len() <= lines && !wrapped.iter().any(wide)
    };
    let (mut narrow, mut wide) = (0.0, max_w);
    // A text that was cut to fit has nothing to gain: leave it as it is.
    if !fits(wide) || words(&wrap(wide)) != words(&layout.lines) {
        return layout;
    }
    while wide - narrow > 1.0 {
        let middle = (narrow + wide) / 2.0;
        match fits(middle) {
            true => wide = middle,
            false => narrow = middle,
        }
    }
    text::Layout {
        lines: wrap(wide),
        ..layout
    }
}

pub fn menu_detail_face(label: &str) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let shown = label.to_uppercase();
    let ink =
        text::line_width(font, &shown, DETAIL_PX, text::tracking_for(DETAIL_PX)).ceil() as u32;
    let w = ink + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * DETAIL_H * 4) as usize];
    let layout = text::fit(font, label, w as f32, 1, DETAIL_PX, DETAIL_PX);
    text::draw_centred(&mut rgba, w, DETAIL_H, &layout, MENU_INK);
    UndoFace {
        rgba,
        w,
        h: DETAIL_H,
    }
}

#[cfg(test)]
mod note_tests {
    use super::*;

    fn lines(text: &str, max_w: f32) -> (Vec<String>, Vec<String>) {
        let font = text::label_font().unwrap();
        let plain = text::fit(font, text, max_w, NOTE_LINES, DETAIL_PX, NOTE_MIN_PX);
        let (before, px) = (plain.lines.clone(), plain.px);
        let even = balanced(font, plain, max_w);
        assert_eq!(even.px, px);
        (before, even.lines)
    }

    #[test]
    fn a_wrapped_note_is_split_evenly_with_no_stray_last_word() {
        let font = text::label_font().unwrap();
        let text = "Bested Giant Bat: defeat Giant Bat in the Marble Corridor";
        let (plain, even) = lines(text, 656.0);
        assert_eq!(plain.len(), 2);
        assert_eq!(plain[1].split_whitespace().count(), 1, "{plain:?}");
        assert_eq!(even.len(), 2);
        assert_eq!(even.join(" "), plain.join(" "));
        let width =
            |l: &String| text::line_width(font, l, DETAIL_PX, text::tracking_for(DETAIL_PX));
        let (first, last) = (width(&even[0]), width(&even[1]));
        assert!(first <= 656.0 && last >= first * 0.7, "{even:?}");
    }

    #[test]
    fn a_short_note_and_one_too_long_to_fit_are_left_alone() {
        let (plain, even) = lines("Double Jump: find the Sylph Feather", 656.0);
        assert_eq!((plain.len(), &even), (1, &plain));
        let long = "word ".repeat(80);
        let (plain, even) = lines(&long, 656.0);
        assert_eq!(even, plain);
    }
}
