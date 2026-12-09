//! Bus names (KiCad syntax) and label auto-increment.

use std::collections::BTreeMap;

/// Most members one vector bus may have.
const MAX_MEMBERS: u64 = 1024;

/// The member nets of a bus name, or `None` when `name` is not a bus:
/// - `D[0..7]` → `D0` … `D7` (also descending, `D[7..0]`);
/// - `{SDA SCL}` → `SDA`, `SCL` (members may be vectors);
/// - `I2C{SDA SCL}` → `I2C.SDA`, `I2C.SCL`.
pub fn expand_bus(name: &str) -> Option<Vec<String>> {
    expand_bus_with(name, &BTreeMap::new())
}

/// [`expand_bus`] with KiCad bus aliases: an alias name, bare or inside
/// `{…}`, stands for its members.
pub fn expand_bus_with(name: &str, aliases: &BTreeMap<String, Vec<String>>) -> Option<Vec<String>> {
    let name = name.trim();
    let member = |m: &str| -> Vec<String> {
        match aliases.get(m) {
            Some(list) => list
                .iter()
                .flat_map(|x| expand_vector(x).unwrap_or_else(|| vec![x.clone()]))
                .collect(),
            None => expand_vector(m).unwrap_or_else(|| vec![m.to_string()]),
        }
    };
    if let Some(open) = name.find('{') {
        let inner = name[open..].strip_prefix('{')?.strip_suffix('}')?;
        let prefix = &name[..open];
        let mut out = Vec::new();
        for m in inner.split_whitespace() {
            for x in member(m) {
                out.push(if prefix.is_empty() {
                    x
                } else {
                    format!("{prefix}.{x}")
                });
            }
        }
        return (!out.is_empty()).then_some(out);
    }
    if aliases.contains_key(name) {
        let out = member(name);
        return (!out.is_empty()).then_some(out);
    }
    expand_vector(name)
}

/// `PREFIX[a..b]`.
fn expand_vector(name: &str) -> Option<Vec<String>> {
    let body = name.strip_suffix(']')?;
    let open = body.find('[')?;
    let prefix = &body[..open];
    if prefix.is_empty() || prefix.contains(['[', ']', '{', '}', ' ']) {
        return None;
    }
    let (a, b) = body[open + 1..].split_once("..")?;
    let (a, b): (u64, u64) = (a.parse().ok()?, b.parse().ok()?);
    if a.abs_diff(b) >= MAX_MEMBERS {
        return None;
    }
    let range: Vec<u64> = if a <= b {
        (a..=b).collect()
    } else {
        (b..=a).rev().collect()
    };
    Some(range.into_iter().map(|i| format!("{prefix}{i}")).collect())
}

/// The next label after `text`: a trailing number goes up by one, keeping
/// its zero padding while it fits (`D0` → `D1`, `A9` → `A10`, `D09` → `D10`).
/// Text without a trailing number stays the same.
pub fn next_label(text: &str) -> String {
    let digits = text.chars().rev().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return text.to_string();
    }
    let (head, num) = text.split_at(text.len() - digits);
    match num.parse::<u128>() {
        Ok(n) => format!("{head}{:0width$}", n + 1, width = digits),
        Err(_) => text.to_string(),
    }
}
