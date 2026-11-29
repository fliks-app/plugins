//! The `certifications: [{country, value}]` field of a work record.
use serde_json::{Value, json};

/// ISO 3166-1 alpha-3 to alpha-2, for the countries that publish content ratings.
const ALPHA3: [(&str, &str); 47] = [
    ("ARE", "AE"),
    ("ARG", "AR"),
    ("AUS", "AU"),
    ("AUT", "AT"),
    ("BEL", "BE"),
    ("BGR", "BG"),
    ("BRA", "BR"),
    ("CAN", "CA"),
    ("CHE", "CH"),
    ("CHL", "CL"),
    ("CHN", "CN"),
    ("COL", "CO"),
    ("CZE", "CZ"),
    ("DEU", "DE"),
    ("DNK", "DK"),
    ("ESP", "ES"),
    ("EST", "EE"),
    ("FIN", "FI"),
    ("FRA", "FR"),
    ("GBR", "GB"),
    ("GRC", "GR"),
    ("HKG", "HK"),
    ("HRV", "HR"),
    ("HUN", "HU"),
    ("IDN", "ID"),
    ("IND", "IN"),
    ("IRL", "IE"),
    ("ISR", "IL"),
    ("ITA", "IT"),
    ("JPN", "JP"),
    ("KOR", "KR"),
    ("MEX", "MX"),
    ("MYS", "MY"),
    ("NLD", "NL"),
    ("NOR", "NO"),
    ("NZL", "NZ"),
    ("PHL", "PH"),
    ("POL", "PL"),
    ("PRT", "PT"),
    ("ROU", "RO"),
    ("RUS", "RU"),
    ("SGP", "SG"),
    ("SWE", "SE"),
    ("THA", "TH"),
    ("TUR", "TR"),
    ("TWN", "TW"),
    ("USA", "US"),
];

/// Alpha-2 or alpha-3 country to uppercase alpha-2; none for an unknown code.
fn alpha2(country: &str) -> Option<String> {
    let c = country.trim().to_ascii_uppercase();
    match c.len() {
        2 if c.bytes().all(|b| b.is_ascii_uppercase()) => Some(c),
        3 => ALPHA3
            .iter()
            .find(|(a, _)| *a == c)
            .map(|(_, b)| (*b).to_string()),
        _ => None,
    }
}

/// Drops entries with an unknown country or an empty value; the first entry of a country wins.
pub fn certifications<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> Value {
    let mut out: Vec<Value> = Vec::new();
    for (country, value) in entries {
        let value = value.trim();
        let Some(country) = alpha2(country) else {
            continue;
        };
        if value.is_empty() || out.iter().any(|e| e["country"] == country.as_str()) {
            continue;
        }
        out.push(json!({ "country": country, "value": value }));
    }
    Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_countries_and_drops_empty() {
        let v = certifications([
            ("usa", "TV-MA"),
            ("FR", " 16 "),
            ("DE", ""),
            ("xx1", "A"),
            ("US", "R"),
            ("GB", "15"),
        ]);
        assert_eq!(
            v,
            json!([
                { "country": "US", "value": "TV-MA" },
                { "country": "FR", "value": "16" },
                { "country": "GB", "value": "15" },
            ])
        );
    }
}
