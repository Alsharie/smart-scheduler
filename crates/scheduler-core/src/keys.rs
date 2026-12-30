//! Parses shortcuts such as `Ctrl+Shift+S` or `Ctrl+A, Delete` for keyboard steps.

/// One key combination: modifiers first, then the key. Values are Windows
/// virtual-key codes; other platforms translate them.
pub type Chord = Vec<u16>;

const CTRL: u16 = 0x11;
const SHIFT: u16 = 0x10;
const ALT: u16 = 0x12;
const WIN: u16 = 0x5B;

fn modifier(name: &str) -> Option<u16> {
    Some(match name {
        "ctrl" | "control" => CTRL,
        "shift" => SHIFT,
        "alt" => ALT,
        "win" | "windows" | "super" | "meta" => WIN,
        _ => return None,
    })
}

fn key(name: &str) -> Option<u16> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let c = c.to_ascii_uppercase();
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u16);
        }
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then_some(0x6F + n);
    }
    NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, code)| *code)
}

/// The first name of a key is the one shown.
const NAMED: &[(&str, u16)] = &[
    ("Enter", 0x0D),
    ("Return", 0x0D),
    ("Esc", 0x1B),
    ("Escape", 0x1B),
    ("Tab", 0x09),
    ("Space", 0x20),
    ("Backspace", 0x08),
    ("Delete", 0x2E),
    ("Del", 0x2E),
    ("Insert", 0x2D),
    ("Ins", 0x2D),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PgUp", 0x21),
    ("PageDown", 0x22),
    ("PgDn", 0x22),
    ("Up", 0x26),
    ("Down", 0x28),
    ("Left", 0x25),
    ("Right", 0x27),
    ("Menu", 0x5D),
    ("Apps", 0x5D),
    ("PrintScreen", 0x2C),
    ("Plus", 0xBB),
    ("Comma", 0xBC),
    ("Minus", 0xBD),
    ("Period", 0xBE),
];

/// A key press as text that [`parse`] understands, e.g. `Ctrl+S`. `None` for keys without a name.
pub fn describe(ctrl: bool, alt: bool, shift: bool, win: bool, vk: u16) -> Option<String> {
    let name = match vk {
        0x30..=0x39 | 0x41..=0x5A => (vk as u8 as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => NAMED.iter().find(|(_, code)| *code == vk)?.0.to_string(),
    };
    let held = [(ctrl, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+"), (win, "Win+")];
    Some(held.iter().filter(|(on, _)| *on).map(|(_, n)| *n).chain([name.as_str()]).collect())
}

/// Parse a comma-separated list of shortcuts.
pub fn parse(text: &str) -> Result<Vec<Chord>, String> {
    let mut out = Vec::new();
    for combo in text.split(',').map(str::trim).filter(|c| !c.is_empty()) {
        let parts: Vec<String> = combo.split('+').map(|p| p.trim().to_lowercase()).collect();
        let mut chord = Chord::new();
        for (i, p) in parts.iter().enumerate() {
            let last = i + 1 == parts.len();
            // A modifier may stand alone ("Win" opens Start), so it's also valid last.
            let code = if last { key(p).or_else(|| modifier(p)) } else { modifier(p) };
            match code {
                Some(c) if !chord.contains(&c) => chord.push(c),
                _ => return Err(format!("\"{combo}\" isn't a shortcut. Use names like Ctrl+S, Alt+F4, Enter or F5")),
            }
        }
        out.push(chord);
    }
    if out.is_empty() {
        return Err("Enter a shortcut, e.g. Ctrl+S".into());
    }
    if out.len() > 50 {
        return Err("Press at most 50 shortcuts in one step".into());
    }
    Ok(out)
}

/// Keys that need the "extended" flag, or Windows reads them as the number pad.
pub fn is_extended(vk: u16) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2C..=0x2E | 0x5B | 0x5D)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shortcuts() {
        assert_eq!(parse("Ctrl+S").unwrap(), vec![vec![CTRL, 0x53]]);
        assert_eq!(parse("ctrl + shift + F5").unwrap(), vec![vec![CTRL, SHIFT, 0x74]]);
        assert_eq!(parse("Ctrl+A, Delete").unwrap(), vec![vec![CTRL, 0x41], vec![0x2E]]);
        assert_eq!(parse("Win").unwrap(), vec![vec![WIN]]);
        assert_eq!(parse("f").unwrap(), vec![vec![0x46]]);
    }

    #[test]
    fn described_keys_can_be_parsed_again() {
        assert_eq!(describe(true, false, true, false, 0x53).unwrap(), "Ctrl+Shift+S");
        assert_eq!(describe(false, true, false, false, 0x73).unwrap(), "Alt+F4");
        assert_eq!(describe(false, false, false, false, 0xAD), None);
        for vk in (0x30..=0x39).chain(0x41..=0x5A).chain(0x70..=0x87).chain(NAMED.iter().map(|n| n.1)) {
            let text = describe(true, false, false, false, vk).unwrap();
            assert_eq!(parse(&text).unwrap(), vec![vec![CTRL, vk]], "{text}");
        }
    }

    #[test]
    fn rejects_nonsense() {
        for bad in ["", " , ", "Ctrl+", "S+Ctrl", "Ctrl+Ctrl", "Hello", "F25", "Ctrl+é"] {
            assert!(parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }
}
