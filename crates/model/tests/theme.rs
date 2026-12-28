//! Every colour that carries words can be read (4.5:1), every line that carries meaning seen (3:1).
use weavr_app_model::marks::Kind;
use weavr_app_model::theme::{DARK, LIGHT, contrast};

#[test]
fn contrast_follows_the_known_formula() {
    assert!((contrast(0x000000, 0xFFFFFF) - 21.0).abs() < 0.01);
    assert!((contrast(0x777777, 0xFFFFFF) - 4.48).abs() < 0.01);
}

#[test]
fn words_can_be_read_on_every_background() {
    for theme in [&DARK, &LIGHT] {
        for back in [theme.screen, theme.base, theme.raised, theme.select] {
            for word in [theme.text, theme.muted, theme.accent, theme.working, theme.warning, theme.danger] {
                let c = contrast(word, back);
                assert!(c >= 4.5, "{}: {word:06X} on {back:06X} is {c:.2}", theme.name);
            }
        }
        for fill in [theme.accent, theme.warning, theme.danger] {
            assert!(contrast(theme.on_fill, fill) >= 4.5, "{}: on {fill:06X}", theme.name);
        }
    }
}

/// What is chosen stands out from what is not, and what is written on it can be read.
#[test]
fn the_chosen_row_and_tab_stand_out() {
    for theme in [&DARK, &LIGHT] {
        for word in [theme.text, theme.accent, theme.working, theme.warning] {
            let c = contrast(word, theme.chosen);
            assert!(c >= 4.5, "{}: {word:06X} on the chosen row is {c:.2}", theme.name);
        }
        let (chosen, hovered) = (contrast(theme.chosen, theme.base), contrast(theme.select, theme.base));
        assert!(chosen > hovered, "{}: more than what the pointer is on: {chosen:.2}, {hovered:.2}", theme.name);
        // On it everything that is not coloured has the colour of the text.
        let (quiet, front) = (contrast(theme.muted, theme.tab), contrast(theme.tab, theme.screen));
        assert!(quiet >= 4.5 && front >= 1.2, "{}: a tab behind: {quiet:.2}, {front:.2}", theme.name);
        assert!(contrast(theme.accent, theme.base) >= 3.0 && contrast(theme.accent, theme.chosen) >= 3.0);
    }
}

#[test]
fn outlines_can_be_seen() {
    for theme in [&DARK, &LIGHT] {
        for back in [theme.screen, theme.base, theme.raised] {
            let c = contrast(theme.border, back);
            assert!(c >= 3.0, "{}: border on {back:06X} is {c:.2}", theme.name);
        }
    }
}

#[test]
fn the_sixteen_terminal_colours_can_be_read() {
    for theme in [&DARK, &LIGHT] {
        for (i, colour) in theme.ansi.iter().enumerate() {
            // Black on dark and white on light are used as backgrounds.
            let background = if theme.dark { i == 0 } else { i == 15 || i == 7 };
            let c = contrast(*colour, theme.screen);
            assert!(background || c >= 4.5, "{}: colour {i} is {c:.2}", theme.name);
        }
    }
}

/// `marks-1` AC-8: also on the thumb of the bar, for they have an edge in the colour of the terminal.
#[test]
fn ac_8_the_three_kinds_of_marks_differ_and_can_be_seen() {
    for theme in [&DARK, &LIGHT] {
        let marks = [Kind::Prompt, Kind::Pin, Kind::Copy].map(|kind| theme.mark(kind));
        for (i, mark) in marks.iter().enumerate() {
            let c = contrast(*mark, theme.screen);
            assert!(c >= 3.0, "{}: {mark:06X} is {c:.2}", theme.name);
            assert!(!marks[..i].contains(mark) && *mark != theme.danger, "{}: {mark:06X}", theme.name);
        }
        for thumb in [theme.border, theme.muted] {
            assert!(contrast(thumb, theme.screen) >= 3.0, "{}: the edge on the thumb", theme.name);
        }
    }
}
