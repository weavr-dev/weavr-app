//! Mouse reports for programs that ask for the mouse, in the encoding they chose.
use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Press,
    Release,
    /// Moved to another cell with the button held.
    Drag,
    WheelUp,
    WheelDown,
}

/// The bytes for the left button or the wheel at a cell, counted from 0; `None` if the program
/// did not ask for this.
pub fn report(mode: Mode, encoding: Encoding, act: Act, row: u16, col: u16) -> Option<Vec<u8>> {
    let asked = match act {
        Act::Press | Act::WheelUp | Act::WheelDown => mode != Mode::None,
        Act::Release => !matches!(mode, Mode::None | Mode::Press),
        Act::Drag => matches!(mode, Mode::ButtonMotion | Mode::AnyMotion),
    };
    if !asked {
        return None;
    }
    let button: u32 = match act {
        Act::Press | Act::Release => 0,
        Act::Drag => 32,
        Act::WheelUp => 64,
        Act::WheelDown => 65,
    };
    let (x, y) = (u32::from(col) + 1, u32::from(row) + 1);
    if encoding == Encoding::Sgr {
        let last = if act == Act::Release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{button};{x};{y}{last}").into_bytes());
    }
    // The old forms say only that some button was let go.
    let button = if act == Act::Release { 3 } else { button };
    let mut out = b"\x1b[M".to_vec();
    for value in [button + 32, x + 32, y + 32] {
        match encoding {
            Encoding::Utf8 => out.extend(char::from_u32(value)?.to_string().bytes()),
            // A place beyond what one byte can say is not reported.
            _ => out.push(u8::try_from(value).ok()?),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_program_gets_only_what_it_asked_for() {
        let to = |mode, act| report(mode, Encoding::Sgr, act, 4, 9);
        assert_eq!(to(Mode::None, Act::Press), None);
        assert_eq!(to(Mode::Press, Act::Release), None);
        assert_eq!(to(Mode::PressRelease, Act::Drag), None);
        assert_eq!(to(Mode::ButtonMotion, Act::Drag).unwrap(), b"\x1b[<32;10;5M");
        assert_eq!(to(Mode::PressRelease, Act::Release).unwrap(), b"\x1b[<0;10;5m");
        assert_eq!(to(Mode::Press, Act::WheelDown).unwrap(), b"\x1b[<65;10;5M");
    }

    #[test]
    fn the_old_form_leaves_out_places_it_cannot_say() {
        let to = |col| report(Mode::Press, Encoding::Default, Act::Press, 0, col);
        assert_eq!(to(0).unwrap(), [0x1b, b'[', b'M', 32, 33, 33]);
        assert_eq!(to(300), None);
    }
}
