//! What the icon of the app says about the agents while nobody looks at the window (`arrange-7`):
//! in the taskbar of Windows a strip and a number, in the Dock of a Mac the number alone.
use crate::watch::Mark;

/// Behind the digits, the digits, and a border that sets both off from a dark taskbar.
pub const BACK: u32 = 0x006B5E;
pub const DIGITS: u32 = 0xFFFFFF;
pub const RING: u32 = 0xFFFFFF;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Strip {
    #[default]
    None,
    /// An agent works: it moves.
    Working,
    /// An agent waits for its owner: full and yellow.
    Waiting,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub strip: Strip,
    /// How many agents have finished that nobody has looked at yet.
    pub finished: usize,
}

/// What its owner wants to see there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    /// The strip, also the one of an agent that waits.
    pub working: bool,
    pub finished: bool,
}

/// From the marks in the list of terminals. Whoever has the window before them sees there what the
/// agents do; what has finished counts until its terminal was looked at.
pub fn look(marks: impl Iterator<Item = Option<Mark>>, in_front: bool, wanted: Wanted) -> Look {
    let mut look = Look::default();
    for mark in marks.flatten() {
        match mark {
            Mark::Done => look.finished += usize::from(wanted.finished),
            _ if in_front || !wanted.working => {}
            Mark::Waiting => look.strip = Strip::Waiting,
            _ if look.strip == Strip::None => look.strip = Strip::Working,
            _ => {}
        }
    }
    look
}

/// Two digits cannot be read in a picture this small.
pub fn label(finished: usize) -> Option<String> {
    match finished {
        0 => None,
        1..=9 => Some(finished.to_string()),
        _ => Some("9+".to_owned()),
    }
}

type Line = Vec<(f32, f32)>;

/// The lines of a sign, 1 wide and 1.5 high. There is no font to ask: what the picture is for draws
/// none, and at 16 pixels a font would be a blur.
fn lines(sign: char) -> Vec<Line> {
    // From one angle to another, in degrees from the right, clockwise.
    let arc = |x: f32, y: f32, wide: f32, high: f32, from: f32, to: f32| -> Line {
        let at = |n: u8| (from + (to - from) * f32::from(n) / 24.).to_radians();
        (0..=24).map(|n| (x + wide * at(n).cos(), y + high * at(n).sin())).collect()
    };
    let turned = |lines: Vec<Line>| lines.into_iter().map(|l| l.into_iter().map(|(x, y)| (1. - x, 1.5 - y)).collect()).collect();
    match sign {
        '1' => vec![vec![(0.15, 0.32), (0.58, 0.), (0.58, 1.5)]],
        '2' => {
            let mut line = arc(0.5, 0.45, 0.45, 0.45, 190., 385.);
            line.extend([(0.02, 1.5), (1., 1.5)]);
            vec![line]
        }
        '3' => vec![arc(0.48, 0.37, 0.4, 0.37, 200., 450.), arc(0.48, 1.09, 0.48, 0.41, 270., 515.)],
        '4' => vec![vec![(0.72, 1.5), (0.72, 0.), (0., 1.08), (1., 1.08)]],
        '5' => {
            let mut line = vec![(0.9, 0.), (0.16, 0.), (0.1, 0.68)];
            line.extend(arc(0.47, 1.01, 0.5, 0.49, 235., 510.));
            vec![line]
        }
        '6' => vec![arc(0.5, 1.03, 0.47, 0.47, 0., 360.), vec![(0.78, 0.), (0.3, 0.5), (0.05, 0.92)]],
        '7' => vec![vec![(0., 0.), (1., 0.), (0.38, 1.5)]],
        '8' => vec![arc(0.5, 0.36, 0.4, 0.36, 0., 360.), arc(0.5, 1.1, 0.48, 0.4, 0., 360.)],
        '9' => turned(lines('6')),
        _ => vec![vec![(0., 0.85), (1., 0.85)], vec![(0.5, 0.35), (0.5, 1.35)]],
    }
}

/// How far a point is from a line.
fn away((x, y): (f32, f32), line: &[(f32, f32)]) -> f32 {
    let from_piece = |piece: &[(f32, f32)]| {
        let [(ax, ay), (bx, by)] = [piece[0], piece[1]];
        let (wide, high) = (bx - ax, by - ay);
        let along = ((x - ax) * wide + (y - ay) * high) / (wide * wide + high * high).max(f32::EPSILON);
        let along = along.clamp(0., 1.);
        (x - ax - along * wide).hypot(y - ay - along * high)
    };
    line.windows(2).map(from_piece).fold(f32::MAX, f32::min)
}

/// The number in a disc with so many pixels on each side: red, green, blue and how solid, row by row
/// from the top. `None` where there is no number.
pub fn picture(finished: usize, size: u32) -> Option<Vec<u8>> {
    /// So many points of a pixel in each direction are looked at.
    const FINE: u32 = 6;
    let label = label(finished)?;
    let whole = size as f32;
    // Of the whole: how high a sign is and how thick its lines are, how wide it is and how far from it
    // the next one begins. The level lines of one digit cover whole pixels in every size that Windows
    // asks for, for those are multiples of four.
    let (high, thick, wide, next) = if label.len() == 1 { (0.5, 0.125, 0.34, 0.) } else { (0.42, 0.105, 0.25, 0.36) };
    let signs: Vec<(f32, Vec<Line>)> = label.chars().map(lines).enumerate().map(|(n, l)| (n as f32 * next, l)).collect();
    let left = (1. - wide - next * (signs.len() - 1) as f32) / 2.;
    let in_a_sign = |x: f32, y: f32| {
        signs.iter().any(|(from, lines)| {
            // In the measure of a sign its thickness is not the same in both directions; so in ours.
            let place = |line: &Line| -> Line {
                line.iter().map(|(a, b)| (left + from + a * wide, (1. - high) / 2. + b / 1.5 * high)).collect()
            };
            lines.iter().any(|line| away((x, y), &place(line)) <= thick / 2.)
        })
    };
    let border = (1. / 16_f32).max(1. / whole);
    let point = |x: f32, y: f32| match (x - 0.5).hypot(y - 0.5) {
        far if far > 0.5 => None,
        far if far > 0.5 - border => Some(RING),
        _ if in_a_sign(x, y) => Some(DIGITS),
        _ => Some(BACK),
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for (row, column) in (0..size).flat_map(|row| (0..size).map(move |column| (row, column))) {
        let (mut sum, mut seen) = ([0; 3], 0);
        for (down, right) in (0..FINE).flat_map(|down| (0..FINE).map(move |right| (down, right))) {
            let at = |whole_part: u32, part: u32| (whole_part as f32 + (part as f32 + 0.5) / FINE as f32) / whole;
            if let Some(colour) = point(at(column, right), at(row, down)) {
                seen += 1;
                [16, 8, 0].iter().zip(&mut sum).for_each(|(by, sum)| *sum += colour >> by & 0xFF);
            }
        }
        out.extend(sum.map(|sum| (sum / seen.max(1)) as u8));
        out.push((seen * 255 / (FINE * FINE)) as u8);
    }
    Some(out)
}
