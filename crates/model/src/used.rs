//! Which accounts stand in the sign of what is used (`arrange-9`, R-8).
use weavr_client::ToolUsage;
use weavr_types::UsageLimit;

/// So many rings can be told apart.
pub const MOST: usize = 3;

/// A limit that has begun anew since it was told says nothing about now.
pub fn counts(limit: &UsageLimit, now: i64) -> bool {
    limit.renews_at_ms.is_none_or(|at| at > now)
}

pub fn fullest(tool: &ToolUsage, now: i64) -> Option<&UsageLimit> {
    tool.limits.iter().filter(|limit| counts(limit, now)).max_by_key(|limit| limit.used_percent)
}

/// Those whose agent `runs` here come first, then those that told last. They stand by their names:
/// a colour stays with its account when a number changes.
pub fn shown(all: &[ToolUsage], runs: impl Fn(&ToolUsage) -> bool, now: i64) -> Vec<(&ToolUsage, &UsageLimit)> {
    let mut some: Vec<_> = all.iter().filter_map(|tool| Some((tool, fullest(tool, now)?))).collect();
    some.sort_by_key(|(tool, _)| (!runs(tool), std::cmp::Reverse(tool.read_at_ms), tool.name.clone()));
    some.truncate(MOST);
    some.sort_by(|a, b| (&a.0.name, &a.0.tool).cmp(&(&b.0.name, &b.0.tool)));
    some
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, used: &[(u8, i64)], read_at_ms: i64) -> ToolUsage {
        let limit = |(used_percent, renews): &(u8, i64)| UsageLimit {
            window_mins: None,
            about: None,
            used_percent: *used_percent,
            renews_at_ms: Some(*renews),
        };
        ToolUsage {
            tool: name.to_lowercase(),
            name: name.into(),
            says: true,
            limits: used.iter().map(limit).collect(),
            read_at_ms: Some(read_at_ms),
            trouble: None,
        }
    }

    /// AC-4.
    #[test]
    fn three_of_five_stand_there_and_keep_their_places() {
        let mut all = vec![
            tool("Codex", &[(10, 99)], 1),
            tool("Antigravity", &[(20, 99), (40, 99), (90, 5)], 2),
            tool("Claude", &[(99, 99)], 3),
            tool("Demo", &[(5, 99)], 4),
            tool("None", &[], 9),
            tool("Over", &[(50, 5)], 9),
        ];
        let of = |all: &[ToolUsage], runs: &str| -> Vec<(String, u8)> {
            let all = shown(all, |tool| tool.name == runs, 50);
            all.into_iter().map(|(tool, limit)| (tool.name.clone(), limit.used_percent)).collect()
        };
        let three = |a: (&str, u8), b: (&str, u8), c: (&str, u8)| [a, b, c].map(|(name, used)| (name.to_owned(), used));
        assert_eq!(of(&all, "Codex"), three(("Claude", 99), ("Codex", 10), ("Demo", 5)));
        assert_eq!(of(&all, ""), three(("Antigravity", 40), ("Claude", 99), ("Demo", 5)));
        all[2].limits[0].used_percent = 1;
        assert_eq!(of(&all, "")[1], ("Claude".to_owned(), 1), "its place stays");
        assert!(of(&all[4..], "").is_empty());
    }
}
