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
    Some(match name {
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "tab" => 0x09,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "menu" | "apps" => 0x5D,
        "printscreen" => 0x2C,
        "plus" => 0xBB,
        "comma" => 0xBC,
        "minus" => 0xBD,
        "period" => 0xBE,
        _ => return None,
    })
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
    fn rejects_nonsense() {
        for bad in ["", " , ", "Ctrl+", "S+Ctrl", "Ctrl+Ctrl", "Hello", "F25", "Ctrl+é"] {
            assert!(parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }
}
