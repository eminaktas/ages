//! Rising sign (ascendant): the zodiac sign on the eastern horizon at the birth moment and place.

use chrono::{DateTime, Utc};

use crate::age::{Zodiac, birth_instant};
use crate::model::Person;

/// tzdb's zone.tab (public domain): each zone's principal city, used when no birth place is set.
const ZONE_TAB: &str = include_str!("../data/zone.tab");

/// Ecliptic longitude of the ascendant in degrees [0, 360), tropical, for an instant and place
/// (latitude north-positive, longitude east-positive, both in degrees).
pub fn ascendant(at: DateTime<Utc>, lat: f64, lon: f64) -> f64 {
    let d = at.timestamp() as f64 / 86_400.0 + 2_440_587.5 - 2_451_545.0; // days since J2000.0
    let t = d / 36_525.0;
    let gmst = 280.460_618_37 + 360.985_647_366_29 * d + 0.000_387_933 * t * t;
    let lst = (gmst + lon).to_radians();
    let eps = (23.439_291 - 0.013_004_2 * t).to_radians();
    let y = lst.cos();
    let x = -(lst.sin() * eps.cos() + lat.to_radians().tan() * eps.sin());
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

/// Coordinates of a timezone's principal city from zone.tab, e.g. Europe/Istanbul -> (41.02, 28.97).
pub fn tz_coords(name: &str) -> Option<[f64; 2]> {
    let line = ZONE_TAB
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find(|l| l.split('\t').nth(2) == Some(name))?;
    let iso = line.split('\t').nth(1)?;
    let split = iso[1..].find(['+', '-'])? + 1;
    Some([iso6709(&iso[..split], 2)?, iso6709(&iso[split..], 3)?])
}

/// `±DDMM[SS]` / `±DDDMM[SS]` to decimal degrees.
fn iso6709(s: &str, deg_digits: usize) -> Option<f64> {
    let sign = if s.starts_with('-') { -1.0 } else { 1.0 };
    let digits = s.get(1..)?;
    let num = |r: std::ops::Range<usize>| digits.get(r)?.parse::<f64>().ok();
    let deg = num(0..deg_digits)?;
    let min = num(deg_digits..deg_digits + 2)?;
    let sec = num(deg_digits + 2..deg_digits + 4).unwrap_or(0.0);
    Some(sign * (deg + min / 60.0 + sec / 3600.0))
}

/// The person's rising sign, or `None` when it is turned off, the birth time is unknown, or there
/// is neither a birth place nor a timezone with known coordinates.
// shortcut: no tz and no place (system local time) gives no rising sign; read the system IANA zone if users ask.
pub fn rising(p: &Person) -> Option<Zodiac> {
    if !p.has_time || p.hide_rising {
        return None;
    }
    let [lat, lon] = p.place.or_else(|| p.tz.and_then(|t| tz_coords(t.name())))?;
    let asc = ascendant(birth_instant(p), lat, lon);
    Some(Zodiac::ALL[(asc / 30.0) as usize % 12])
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    /// Altitude (deg) and hour angle (rad) of the ecliptic point `lambda` at the given sidereal time.
    fn horizon(lambda: f64, lst: f64, lat: f64, eps: f64) -> (f64, f64) {
        let (l, e, phi) = (lambda.to_radians(), eps.to_radians(), lat.to_radians());
        let ra = (l.sin() * e.cos()).atan2(l.cos());
        let dec = (e.sin() * l.sin()).asin();
        let h = lst.to_radians() - ra;
        let alt = (phi.sin() * dec.sin() + phi.cos() * dec.cos() * h.cos()).asin();
        (alt.to_degrees(), h)
    }

    #[test]
    fn ascendant_is_on_the_eastern_horizon() {
        for (ts, lat, lon) in [
            (0_i64, 41.0, 29.0),
            (946_728_000, 51.48, 0.0),
            (-150_000_000, -33.9, 151.2),
            (1_700_000_000, 60.0, -120.0),
            (1_234_567_890, 0.0, 77.0),
        ] {
            let at = Utc.timestamp_opt(ts, 0).unwrap();
            let asc = ascendant(at, lat, lon);
            let d = ts as f64 / 86_400.0 + 2_440_587.5 - 2_451_545.0;
            let t = d / 36_525.0;
            let lst = 280.460_618_37 + 360.985_647_366_29 * d + 0.000_387_933 * t * t + lon;
            let (alt, h) = horizon(asc, lst, lat, 23.439_291 - 0.013_004_2 * t);
            assert!(alt.abs() < 1e-6, "{ts}: altitude {alt}");
            assert!(h.sin() < 0.0, "{ts}: point is setting, not rising");
        }
    }

    #[test]
    fn gmst_at_j2000_noon() {
        // J2000.0 at 0°N 0°E: LST = 280.46°, so asc = atan2(cos LST, -sin LST cos ε) = 11.38° (Aries).
        let at = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).unwrap();
        let asc = ascendant(at, 0.0, 0.0);
        assert!((asc - 11.377).abs() < 0.05, "{asc}");
    }

    #[test]
    fn zone_tab_coords() {
        let [lat, lon] = tz_coords("Europe/Istanbul").unwrap();
        assert!((lat - 41.017).abs() < 0.01 && (lon - 28.967).abs() < 0.01);
        let [lat, lon] = tz_coords("America/New_York").unwrap();
        assert!((lat - 40.714).abs() < 0.01 && (lon + 74.006).abs() < 0.01);
        assert!(tz_coords("Mars/Olympus").is_none());
        assert!(tz_coords("UTC").is_none());
    }

    fn person(hm: Option<(u32, u32)>, tz: Option<chrono_tz::Tz>) -> Person {
        let (h, m) = hm.unwrap_or((0, 0));
        Person {
            alias: "x".into(),
            first_name: "X".into(),
            last_name: None,
            birth: NaiveDate::from_ymd_opt(1990, 6, 15)
                .unwrap()
                .and_hms_opt(h, m, 0)
                .unwrap(),
            has_time: hm.is_some(),
            tz,
            place: None,
            hide_rising: false,
            avatar: false,
            pixel: false,
        }
    }

    #[test]
    fn rising_needs_time_and_location_and_can_be_hidden() {
        let ist = Some(chrono_tz::Europe::Istanbul);
        assert!(rising(&person(Some((12, 0)), ist)).is_some());
        assert!(rising(&person(None, ist)).is_none());
        assert!(rising(&person(Some((12, 0)), None)).is_none());
        let mut p = person(Some((12, 0)), None);
        p.place = Some([41.0, 29.0]);
        assert!(rising(&p).is_some());
        p.hide_rising = true;
        assert!(rising(&p).is_none());
    }

    #[test]
    fn rising_changes_through_the_day() {
        let ist = Some(chrono_tz::Europe::Istanbul);
        let signs: std::collections::HashSet<_> = (0..24 * 6)
            .map(|i| {
                rising(&person(Some((i / 6, i % 6 * 10)), ist))
                    .unwrap()
                    .key()
            })
            .collect();
        assert_eq!(signs.len(), 12, "every sign rises once a day");
    }
}
