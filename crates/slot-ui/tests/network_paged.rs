//! A paged list keeps every row and its message line in the same place on every page.
use slot_ui::{net_paged_top, Canvas, Draw, NetLine, NetPaged, NetworkList, TexId};

const MESSAGE: usize = 900;

fn line(n: usize) -> NetLine {
    let face = (TexId::from_raw(n), 100, 40);
    NetLine {
        label: [face, face],
        value: None,
        lock: false,
        bars: None,
    }
}

/// Where each texture landed, by its id.
fn tops(lines: &[NetLine], selected: usize, message: bool, total: usize) -> Vec<(TexId, f32)> {
    let mut out = Vec::new();
    NetworkList {
        lines,
        icons: None,
        selected,
        message: message.then_some((TexId::from_raw(MESSAGE), 200, 28)),
        paged: Some(NetPaged {
            rows: 5,
            at: selected,
            total,
        }),
        pointer: None,
        ground: None,
        canvas: Canvas::FRAMED,
    }
    .draw(&mut out);
    out.iter()
        .filter_map(|draw| match draw {
            Draw::Tex { tex, y, .. } | Draw::Part { tex, y, .. } => Some((*tex, *y)),
            _ => None,
        })
        .collect()
}

fn top_of(drawn: &[(TexId, f32)], id: usize) -> Option<f32> {
    let found = drawn.iter().find(|(tex, _)| *tex == TexId::from_raw(id));
    found.map(|(_, y)| *y)
}

#[test]
fn rows_and_the_message_do_not_move_with_the_pointer_or_a_short_page() {
    let full: Vec<NetLine> = (1..=5).map(line).collect();
    let first = tops(&full, 0, true, 12);
    let last = tops(&full, 4, true, 12);
    let short = tops(&full[..2], 1, true, 12);
    let silent = tops(&full, 2, false, 12);
    for id in 1..=5 {
        assert_eq!(top_of(&first, id), top_of(&last, id), "row {id} moved");
        assert_eq!(top_of(&first, id), top_of(&silent, id), "row {id} moved");
    }
    for id in 1..=2 {
        assert_eq!(top_of(&first, id), top_of(&short, id), "row {id} moved");
    }
    assert_eq!(top_of(&short, 3), None);
    let message = top_of(&first, MESSAGE).unwrap();
    assert_eq!(top_of(&last, MESSAGE), Some(message));
    assert_eq!(top_of(&short, MESSAGE), Some(message));
    assert_eq!(top_of(&silent, MESSAGE), None);
    let paged = NetPaged {
        rows: 5,
        at: 0,
        total: 12,
    };
    // The message hangs just under the last row, and the list with its tallest message
    // still ends above the legend.
    let under = net_paged_top(Canvas::FRAMED, paged, 5);
    assert!(message >= under && message < under + 10.0);
    let top = net_paged_top(Canvas::FRAMED, paged, 0);
    assert!(top > 0.0 && under + slot_ui::NOTE_H as f32 + top <= 428.0);
}

#[test]
fn a_note_wraps_instead_of_being_cut() {
    let short = slot_ui::menu_note_face("10 points: beat the first gym", 656);
    let long = slot_ui::menu_note_face(
        "25 points: complete all Machine Land stages without taking any damage or using a continue",
        656,
    );
    assert_eq!(short.w, 656);
    assert!(short.h < long.h && long.h <= slot_ui::NOTE_H);
    // Rows of pixels with ink in them: the long note uses more of its height.
    let inked = |face: &slot_ui::UndoFace| {
        let rows = face.rgba.chunks(face.w as usize * 4);
        rows.filter(|row| row.chunks(4).any(|px| px[3] > 0)).count()
    };
    assert!(inked(&short) > 0);
    assert!(inked(&long) > inked(&short) * 3 / 2);
}

#[test]
fn a_long_label_is_cut_with_dots_to_fit_beside_its_value() {
    let canvas = Canvas::FRAMED;
    let room = slot_ui::net_label_room(canvas, Some("To Upload"));
    assert!(room < slot_ui::net_label_room(canvas, Some("5 Pts")));
    assert!(room < slot_ui::net_label_room(canvas, None));
    assert_eq!(
        slot_ui::quick_text_within("Double Jump", room),
        "Double Jump"
    );
    let long = "Castlevania: Harmony of Dissonance and a Great Deal More Besides";
    let cut = slot_ui::quick_text_within(long, room);
    assert!(cut.ends_with("...") && cut.len() < long.len(), "{cut}");
    assert!(slot_ui::quick_text_width(&cut) <= room);
    assert!(!cut.contains(" ..."), "{cut}");
    assert_eq!(slot_ui::quick_text_within(long, 0.0), "");
}
