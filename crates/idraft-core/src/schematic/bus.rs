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
    bus_members_with(name, aliases).map(|b| b.members.into_iter().map(|m| m.net).collect())
}

/// One member of a bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusMember {
    /// Its net name (`I2C.SCL`, `D3`).
    pub net: String,
    /// The name buses match it by: the member without the group's prefix
    /// (`SCL`); in a vector, the net name.
    pub local: String,
}

/// The members of a bus name, with whether it is a vector bus (`D[0..7]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusMembers {
    pub vector: bool,
    pub members: Vec<BusMember>,
}

impl BusMembers {
    /// Whether `a` (of `self`) and `b` (of `other`) are one net where the
    /// two buses meet: KiCad pairs two vectors by index (`D3` ↔ `A3`) and
    /// anything else by the member's own name.
    pub fn pairs(&self, other: &BusMembers, a: &BusMember, b: &BusMember) -> bool {
        if self.vector && other.vector {
            vector_index(&a.local).is_some() && vector_index(&a.local) == vector_index(&b.local)
        } else {
            a.local == b.local
        }
    }
}

fn vector_index(name: &str) -> Option<u64> {
    let digits = name.chars().rev().take_while(char::is_ascii_digit).count();
    name[name.len() - digits..].parse().ok()
}

/// [`expand_bus_with`], keeping what KiCad matches members by.
pub fn bus_members_with(name: &str, aliases: &BTreeMap<String, Vec<String>>) -> Option<BusMembers> {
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
    let group = |prefix: &str, names: Vec<String>| {
        let members: Vec<BusMember> = names
            .into_iter()
            .map(|x| BusMember {
                net: if prefix.is_empty() {
                    x.clone()
                } else {
                    format!("{prefix}.{x}")
                },
                local: x,
            })
            .collect();
        (!members.is_empty()).then_some(BusMembers {
            vector: false,
            members,
        })
    };
    if let Some((prefix, members)) = split_group(name) {
        return group(&prefix, members.iter().flat_map(|m| member(m)).collect());
    }
    if aliases.contains_key(name) {
        return group("", member(name));
    }
    expand_vector(name).map(|nets| BusMembers {
        vector: true,
        members: nets
            .into_iter()
            .map(|n| BusMember {
                local: n.clone(),
                net: n,
            })
            .collect(),
    })
}

/// A bus group `PREFIX{A B …}` split into its prefix and members, read as
/// KiCad reads it: `~{…}`, `^{…}` and `_{…}` are text formatting, members
/// part at spaces or commas, and a prefix holds no space or brackets.
fn split_group(name: &str) -> Option<(String, Vec<String>)> {
    let chars: Vec<char> = name.chars().collect();
    let formatting =
        |i: usize| matches!(chars[i], '~' | '^' | '_') && chars.get(i + 1) == Some(&'{');
    let mut i = 0;
    let mut depth = 0usize;
    let mut prefix = String::new();
    loop {
        let c = *chars.get(i)?;
        if formatting(i) {
            prefix.push(c);
            prefix.push('{');
            depth += 1;
            i += 2;
            continue;
        }
        match c {
            '}' if depth > 0 => depth -= 1,
            '{' if depth == 0 => break,
            ' ' | '[' | ']' | '{' | '}' => return None,
            _ => {}
        }
        prefix.push(c);
        i += 1;
    }
    let mut members = Vec::new();
    let mut cur = String::new();
    i += 1;
    while let Some(&c) = chars.get(i) {
        if formatting(i) {
            cur.push(c);
            cur.push('{');
            depth += 1;
            i += 2;
            continue;
        }
        match c {
            '}' if depth > 0 => {
                depth -= 1;
                cur.push(c);
            }
            '}' => {
                if !cur.is_empty() {
                    members.push(cur);
                }
                return (i + 1 == chars.len()).then_some((prefix, members));
            }
            ' ' | ',' => {
                if !cur.is_empty() {
                    members.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    None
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
