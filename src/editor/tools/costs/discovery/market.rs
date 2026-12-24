//! Suggest a country without a network or GPS lookup. A project's sun
//! position is often the default example and says nothing about the shopper.
use super::*;

fn region(locale: &str) -> Option<String> {
    let base = locale.trim().split(['.', '@', ':']).next()?;
    let code = base
        .split(['_', '-'])
        .skip(1)
        .find(|token| token.len() == 2 && token.bytes().all(|c| c.is_ascii_alphabetic()))?
        .to_ascii_uppercase();
    shopping::COUNTRIES
        .lines()
        .any(|row| row.starts_with(&code))
        .then_some(code)
}

fn zone_region(zone: &str, table: &str) -> Option<String> {
    let zone = zone
        .trim()
        .trim_start_matches(':')
        .trim_start_matches("/usr/share/zoneinfo/");
    table
        .lines()
        .filter(|row| !row.starts_with('#'))
        .find_map(|row| {
            let mut cols = row.split('\t');
            let country = cols.next()?;
            (cols.nth(1)? == zone && country.len() == 2).then(|| country.to_owned())
        })
}

fn local_zone() -> Option<String> {
    let zone = std::env::var("TZ")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| {
            let path = std::fs::read_link("/etc/localtime").ok()?;
            Some(path.to_str()?.split_once("/zoneinfo/")?.1.to_owned())
        })
        .or_else(|| std::fs::read_to_string("/etc/timezone").ok())?;
    zone_region(
        &zone,
        &std::fs::read_to_string("/usr/share/zoneinfo/zone.tab").ok()?,
    )
}

pub(in crate::editor::tools::costs) fn suggested() -> Market {
    let country = [
        "LC_ALL",
        "LC_ADDRESS",
        "LC_MONETARY",
        "LC_TIME",
        "LANG",
        "LC_MESSAGES",
    ]
    .into_iter()
    .filter_map(|key| std::env::var(key).ok())
    .find_map(|s| region(&s))
    .or_else(local_zone)
    .unwrap_or_default();
    Market {
        country,
        city: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn market_is_a_region_not_a_language_or_a_default_home() {
        for (locale, expected) in [
            ("en_FR.UTF-8", "FR"),
            ("fr_CA@euro", "CA"),
            ("zh-Hans-tw", "TW"),
            ("de-ch", "CH"),
        ] {
            assert_eq!(region(locale).as_deref(), Some(expected));
        }
        for value in ["en", "fr", "C.UTF-8", "POSIX", "en_ZZ", "es_419"] {
            assert_eq!(region(value), None);
        }
        let table = "# ignored\nFR\t+48\tEurope/Paris\nCA\t+44\tAmerica/Toronto";
        assert_eq!(
            zone_region(":/usr/share/zoneinfo/America/Toronto", table).as_deref(),
            Some("CA")
        );
        assert_eq!(zone_region("UTC", table), None);
    }
    #[test]
    fn country_menu_covers_each_code_once_in_every_language() {
        let mut seen = BTreeSet::new();
        for row in shopping::COUNTRIES.lines() {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 5);
            assert!(fields.iter().all(|f| !f.trim().is_empty()));
            assert!(
                seen.insert(fields[0])
                    && fields[0].len() == 2
                    && fields[0].bytes().all(|c| c.is_ascii_uppercase())
            );
        }
        assert_eq!(seen.len(), 249);
    }
}
