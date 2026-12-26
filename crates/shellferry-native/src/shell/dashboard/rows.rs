//! What the dashboard list shows, in order: the search filter, the folder filter and grouping.

use std::collections::HashSet;

use shellferry_core::storage::SavedConnection;

pub const UNCATEGORIZED: &str = "Uncategorized";

#[derive(Clone, PartialEq, Debug)]
pub enum Row {
    /// Title, actions, banner, search and folder chips.
    Top,
    Locked,
    Loading,
    Empty,
    Folder {
        name: String,
        count: usize,
        collapsed: bool,
    },
    /// `index` into the connection list; `first` and `last` round the card's corners.
    Connection {
        index: usize,
        first: bool,
        last: bool,
    },
}

pub fn folder_of(conn: &SavedConnection) -> &str {
    conn.folder
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .unwrap_or(UNCATEGORIZED)
}

/// The named folders, sorted.
pub fn folders(connections: &[SavedConnection]) -> Vec<&str> {
    let mut names: Vec<&str> = connections
        .iter()
        .map(folder_of)
        .filter(|f| *f != UNCATEGORIZED)
        .collect();
    names.sort_by_key(|name| (name.to_lowercase(), *name));
    names.dedup();
    names
}

/// The connection rows: folders alphabetically, uncategorised last, items in stored order.
/// `folder` is `None` for "All".
pub fn connection_rows(
    connections: &[SavedConnection],
    search: &str,
    folder: Option<&str>,
    collapsed: &HashSet<String>,
) -> Vec<Row> {
    let needle = search.to_lowercase();
    let shown: Vec<usize> = (0..connections.len())
        .filter(|&i| {
            let c = &connections[i];
            let found = needle.is_empty()
                || [
                    c.name.as_str(),
                    &c.host,
                    &c.username,
                    c.folder.as_deref().unwrap_or_default(),
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&needle));
            found && folder.is_none_or(|f| folder_of(c) == f)
        })
        .collect();

    let mut groups = folders(connections);
    groups.push(UNCATEGORIZED);
    let groups: Vec<(&str, Vec<usize>)> = groups
        .into_iter()
        .map(|name| {
            let items = shown
                .iter()
                .copied()
                .filter(|&i| folder_of(&connections[i]) == name)
                .collect::<Vec<_>>();
            (name, items)
        })
        .filter(|(_, items)| !items.is_empty())
        .collect();

    let mut rows = Vec::new();
    for (name, items) in &groups {
        // A lone uncategorised group needs no heading.
        let heading = groups.len() > 1 || *name != UNCATEGORIZED;
        let is_collapsed = heading && collapsed.contains(*name);
        if heading {
            rows.push(Row::Folder {
                name: name.to_string(),
                count: items.len(),
                collapsed: is_collapsed,
            });
        }
        if !is_collapsed {
            rows.extend(items.iter().enumerate().map(|(n, &index)| Row::Connection {
                index,
                first: n == 0,
                last: n + 1 == items.len(),
            }));
        }
    }
    rows
}

/// Year, month and day (UTC) of milliseconds since 1970 (H. Hinnant, "civil_from_days").
pub fn civil_date(ms: u64) -> (i64, usize, i64) {
    let z = (ms / 86_400_000) as i64 + 719_468;
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = (shifted as usize + 2) % 12 + 1;
    let year = year_of_era + 400 * z.div_euclid(146_097) + i64::from(month <= 2);
    (year, month, day)
}

/// "May 28". "-" for none.
pub fn short_date(ms: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if ms == 0 {
        return "-".into();
    }
    let (_, month, day) = civil_date(ms);
    format!("{} {day}", MONTHS[month - 1])
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use shellferry_core::models::AuthType;
    use shellferry_core::storage::SavedConnection;

    use super::{civil_date, connection_rows, short_date, Row};

    fn conn(name: &str, folder: Option<&str>) -> SavedConnection {
        SavedConnection {
            id: name.into(),
            name: name.into(),
            host: "example.invalid".into(),
            port: 22,
            username: "user".into(),
            auth_type: AuthType::Password,
            private_key_path: None,
            password: None,
            passphrase: None,
            folder: folder.map(String::from),
            bookmarks: Vec::new(),
            quick_commands: Vec::new(),
            original_key_codes: false,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn shape(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                Row::Folder { name, count, .. } => format!("{name}:{count}"),
                Row::Connection { index, .. } => index.to_string(),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn folders_sort_with_uncategorized_last_and_filters_apply() {
        let list = [
            conn("loose", None),
            conn("web", Some("Work")),
            conn("db", Some("alpha")),
            conn("cache", Some("Work")),
        ];
        let none = HashSet::new();
        assert_eq!(
            shape(&connection_rows(&list, "", None, &none)),
            ["alpha:1", "2", "Work:2", "1", "3", "Uncategorized:1", "0"]
        );
        assert_eq!(
            shape(&connection_rows(&list, "CACHE", None, &none)),
            ["Work:1", "3"]
        );
        assert_eq!(
            shape(&connection_rows(&list, "", Some("Uncategorized"), &none)),
            ["0"]
        );
        let collapsed = HashSet::from(["Work".to_string()]);
        assert_eq!(
            shape(&connection_rows(&list, "", Some("Work"), &collapsed)),
            ["Work:2"]
        );
    }

    #[test]
    fn dates_print_month_and_day() {
        assert_eq!(short_date(0), "-");
        assert_eq!(short_date(86_400_000), "Jan 2");
        // 2024-02-29T12:00:00Z
        assert_eq!(short_date(1_709_208_000_000), "Feb 29");
        assert_eq!(civil_date(1_709_208_000_000), (2024, 2, 29));
        assert_eq!(civil_date(86_400_000 * 20_454), (2026, 1, 1));
    }
}
