//! Keys that work in every program, as `Ctrl+Shift+F8`.

/// The held keys as Windows counts them, and the number of the key itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub held: u32,
    pub key: u32,
}
const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;

/// `None` for keys that would take a letter or a common shortcut away from other programs.
pub fn parse(text: &str) -> Option<Keys> {
    let mut parts: Vec<&str> = text.split('+').collect();
    let last = parts.pop()?;
    let mut held = 0;
    for part in parts {
        let one = match part {
            "Ctrl" => CTRL,
            "Alt" => ALT,
            "Shift" => SHIFT,
            _ => return None,
        };
        if held & one != 0 {
            return None;
        }
        held |= one
    }
    let number = last.strip_prefix('F').and_then(|n| n.parse::<u32>().ok());
    if let Some(n) = number.filter(|n| (1..=24).contains(n)) {
        // F12 belongs to debuggers and Alt+F4 closes windows.
        let fine = held != 0 && n != 12 && !(n == 4 && held & ALT != 0);
        return fine.then_some(Keys {
            held,
            key: 0x6F + n,
        });
    }
    let one = last.as_bytes();
    let plain = one.len() == 1 && (one[0].is_ascii_uppercase() || one[0].is_ascii_digit());
    // Ctrl and Alt together write letters on many keyboards.
    (plain && (held == CTRL | SHIFT || held == ALT | SHIFT)).then(|| Keys {
        held,
        key: one[0].into(),
    })
}

#[cfg(test)]
#[test]
fn only_keys_that_leave_other_programs_alone() {
    let keys = |held, key| Some(Keys { held, key });
    assert_eq!(parse("Ctrl+Shift+F8"), keys(6, 0x77));
    assert_eq!(parse("Shift+Ctrl+F8"), keys(6, 0x77));
    assert_eq!(parse("Alt+F1"), keys(1, 0x70));
    assert_eq!(parse("Ctrl+Shift+D"), keys(6, 0x44));
    for no in [
        "",
        "+",
        "F8",
        "Ctrl",
        "Ctrl+C",
        "Shift+A",
        "Ctrl+Alt+E",
        "Alt+F4",
        "Ctrl+F12",
        "Ctrl+F25",
        "Ctrl+F0",
        "Ctrl+Ctrl+F8",
        "Ctrl+Shift+é",
        "Ctrl+Shift+d",
        "Win+F8",
        "Ctrl+Shift+ab",
    ] {
        assert_eq!(parse(no), None, "{no}");
    }
}
