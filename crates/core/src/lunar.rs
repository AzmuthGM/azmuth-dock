//! Vietnamese lunisolar calendar, using the UTC+7 civil day of the new moon.
//! Astronomical method: Jean Meeus, as described for Vietnam by Hồ Ngọc Đức.
use crate::date::Date;
use std::f64::consts::PI;

const EPOCH: f64 = 2_415_021.076_998_695;
const MONTH: f64 = 29.530_588_853;
const ZONE: f64 = 7.0 / 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LunarDate {
    pub day: u8,
    pub month: u8,
    pub year: i32,
    pub leap: bool,
}

impl LunarDate {
    pub fn year_can_chi(&self) -> String {
        let stems = ["Canh", "Tân", "Nhâm", "Quý", "Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ"];
        let branches = ["Thân", "Dậu", "Tuất", "Hợi", "Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi"];
        format!("{} {}", stems[self.year.rem_euclid(10) as usize], branches[self.year.rem_euclid(12) as usize])
    }

    pub fn cell_label(&self) -> String {
        if self.day == 1 {
            format!("1/{}{}", self.month, if self.leap { "N" } else { "" })
        } else {
            self.day.to_string()
        }
    }

    pub fn is_special(&self) -> bool {
        matches!(self.day, 1 | 15)
    }

    pub fn full_label(&self) -> String {
        format!("{}/{}{} Âm lịch · {}", self.day, self.month, if self.leap { " nhuận" } else { "" }, self.year_can_chi())
    }
}

pub fn holiday_on(date: Date) -> Option<&'static str> {
    let lunar = from_solar(date);
    let festival: Option<&str> = if lunar.leap {
        None
    } else {
        match (lunar.month, lunar.day) {
            (1, 1) => "Tết Nguyên Đán",
            (1, 2) => "Mùng 2 Tết",
            (1, 3) => "Mùng 3 Tết",
            (1, 15) => "Rằm tháng Giêng",
            (3, 3) => "Tết Hàn Thực",
            (3, 10) => "Giỗ Tổ Hùng Vương",
            (4, 15) => "Lễ Phật Đản",
            (5, 5) => "Tết Đoan Ngọ",
            (7, 15) => "Lễ Vu Lan",
            (8, 15) => "Tết Trung Thu",
            (10, 15) => "Tết Hạ Nguyên",
            (12, 23) => "Ông Công Ông Táo",
            (12, 29 | 30) if is_tet(from_solar(date.add(1))) => "Giao thừa",
            _ => "",
        }
        .into()
    };
    festival.filter(|label| !label.is_empty()).or(match (date.m, date.d) {
        (1, 1) => Some("Tết Dương lịch"),
        (4, 30) => Some("Giải phóng miền Nam"),
        (5, 1) => Some("Quốc tế Lao động"),
        (9, 2) => Some("Quốc khánh"),
        _ => None,
    })
}

/// Parse a complete civil date, or use the supplied year for day/month.
pub fn parse_solar(s: &str, default_year: i32) -> Option<Date> {
    let s = s.trim();
    let separator = if s.contains('/') { '/' } else { '-' };
    let parts: Vec<_> = s.split(separator).collect();
    if !parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let (year, month, day) = match parts.as_slice() {
        [y, m, d] if y.len() == 4 && separator == '-' => (y.parse().ok()?, *m, *d),
        [d, m, y] if y.len() == 4 => (y.parse().ok()?, *m, *d),
        [d, m] => (default_year, *m, *d),
        _ => return None,
    };
    let date = Date::new(year, month.parse().ok()?, day.parse().ok()?);
    ((1..=9999).contains(&year) && (1..=12).contains(&date.m) && (1..=date.month_len()).contains(&date.d)).then_some(date)
}

fn is_tet(lunar: LunarDate) -> bool {
    lunar.month == 1 && lunar.day == 1 && !lunar.leap
}

pub fn next_tet(from: Date) -> Option<(Date, i64, String)> {
    (0..=386).find_map(|offset| {
        let d = from.add(offset);
        let lunar = from_solar(d);
        is_tet(lunar).then(|| (d, offset, lunar.year_can_chi()))
    })
}

fn julian_day(date: Date) -> i64 {
    date.days() + 2_440_588
}

fn lunation(day: i64) -> i64 {
    ((day as f64 - EPOCH) / MONTH).floor() as i64
}

fn sin(degrees: f64) -> f64 {
    degrees.to_radians().sin()
}

fn new_moon(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let mean = 2_415_020.759_33 + 29.530_588_68 * k + 0.000_117_8 * t2 - 0.000_000_155 * t3 + 0.000_33 * sin(166.56 + 132.87 * t - 0.009_173 * t2);
    let m = 359.2242 + 29.105_356_08 * k - 0.000_033_3 * t2 - 0.000_003_47 * t3;
    let moon = 306.0253 + 385.816_918_06 * k + 0.010_730_6 * t2 + 0.000_012_36 * t3;
    let f = 21.2964 + 390.670_506_46 * k - 0.001_652_8 * t2 - 0.000_002_39 * t3;
    let correction = (0.1734 - 0.000_393 * t) * sin(m) + 0.0021 * sin(2.0 * m) - 0.4068 * sin(moon) + 0.0161 * sin(2.0 * moon) - 0.0004 * sin(3.0 * moon) + 0.0104 * sin(2.0 * f)
        - 0.0051 * sin(m + moon)
        - 0.0074 * sin(m - moon)
        + 0.0004 * sin(2.0 * f + m)
        - 0.0004 * sin(2.0 * f - m)
        - 0.0006 * sin(2.0 * f + moon)
        + 0.0010 * sin(2.0 * f - moon)
        + 0.0005 * sin(2.0 * moon + m);
    let delta = if t < -11.0 { 0.001 + 0.000_839 * t + 0.000_226_1 * t2 - 0.000_008_45 * t3 - 0.000_000_081 * t3 * t } else { -0.000_278 + 0.000_265 * t + 0.000_262 * t2 };
    (mean + correction - delta + 0.5 + ZONE).floor() as i64
}

/// Solar longitude sector at midnight in Vietnam.
fn sector(day: i64) -> u8 {
    let t = (day as f64 - 2_451_545.5 - ZONE) / 36_525.0;
    let t2 = t * t;
    let m = 357.5291 + 35_999.050_3 * t - 0.000_155_9 * t2 - 0.000_000_48 * t2 * t;
    let mean = 280.46645 + 36_000.769_83 * t + 0.000_303_2 * t2;
    let center = (1.9146 - 0.004_817 * t - 0.000_014 * t2) * sin(m) + (0.019_993 - 0.000_101 * t) * sin(2.0 * m) + 0.000_290 * sin(3.0 * m);
    ((mean + center).to_radians().rem_euclid(2.0 * PI) / (PI / 6.0)).floor() as u8
}

fn month_eleven(year: i32) -> i64 {
    let k = ((julian_day(Date::new(year, 12, 31)) as f64 - 2_415_021.0) / MONTH).floor() as i64;
    let day = new_moon(k);
    if sector(day) >= 9 {
        new_moon(k - 1)
    } else {
        day
    }
}

/// The first month of a leap year with no major solar term repeats its predecessor.
fn leap_offset(first: i64) -> i64 {
    let k = ((first as f64 - EPOCH) / MONTH + 0.5).floor() as i64;
    let mut previous = sector(new_moon(k + 1));
    for offset in 2..=14 {
        let current = sector(new_moon(k + offset));
        if current == previous {
            return offset - 1;
        }
        previous = current;
    }
    13
}

pub fn from_solar(date: Date) -> LunarDate {
    let day = julian_day(date);
    let k = lunation(day);
    let mut start = new_moon(k + 1);
    if start > day {
        start = new_moon(k);
    }
    let mut first = month_eleven(date.y);
    let mut next = first;
    let mut year = date.y;
    if first >= start {
        first = month_eleven(date.y - 1);
    } else {
        year += 1;
        next = month_eleven(date.y + 1);
    }
    let offset = (start - first) / 29;
    let mut month = offset + 11;
    let mut leap = false;
    if next - first > 365 {
        let repeated = leap_offset(first);
        if offset >= repeated {
            month -= 1;
            leap = offset == repeated;
        }
    }
    if month > 12 {
        month -= 12;
    }
    if month >= 11 && offset < 4 {
        year -= 1;
    }
    LunarDate { day: (day - start + 1) as u8, month: month as u8, year, leap }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_calendar_reference_dates() {
        for (solar, expected) in [
            ((2024, 2, 10), (1, 1, 2024, false)),
            ((2025, 1, 28), (29, 12, 2024, false)),
            ((2025, 1, 29), (1, 1, 2025, false)),
            ((2025, 7, 25), (1, 6, 2025, true)),
            ((2026, 2, 17), (1, 1, 2026, false)),
            ((2026, 4, 26), (10, 3, 2026, false)),
            ((2026, 9, 25), (15, 8, 2026, false)),
            ((2026, 12, 30), (22, 11, 2026, false)),
            ((2027, 2, 6), (1, 1, 2027, false)),
        ] {
            let d = from_solar(Date::new(solar.0, solar.1, solar.2));
            assert_eq!((d.day, d.month, d.year, d.leap), expected, "{solar:?}");
        }
    }

    #[test]
    fn festivals_and_tet_countdown() {
        for (d, label) in [
            (Date::new(2024, 2, 9), "Giao thừa"),
            (Date::new(2025, 1, 28), "Giao thừa"),
            (Date::new(2026, 2, 10), "Ông Công Ông Táo"),
            (Date::new(2026, 4, 26), "Giỗ Tổ Hùng Vương"),
            (Date::new(2026, 9, 25), "Tết Trung Thu"),
        ] {
            assert_eq!(holiday_on(d), Some(label), "{d:?}");
        }
        for date in [Date::new(2024, 2, 10), Date::new(2025, 1, 29), Date::new(2026, 2, 17), Date::new(2027, 2, 6)] {
            assert_eq!(holiday_on(date), Some("Tết Nguyên Đán"));
        }
        assert_eq!(holiday_on(Date::new(2025, 8, 8)), None);
        let tet = Date::new(2027, 2, 6);
        assert_eq!(next_tet(Date::new(2026, 12, 30)), Some((tet, 38, "Đinh Mùi".into())));
        assert_eq!(next_tet(tet), Some((tet, 0, "Đinh Mùi".into())));
    }

    #[test]
    fn solar_holidays_and_date_input() {
        for (m, d, label) in [(1, 1, "Tết Dương lịch"), (4, 30, "Giải phóng miền Nam"), (5, 1, "Quốc tế Lao động"), (9, 2, "Quốc khánh")] {
            assert_eq!(holiday_on(Date::new(2026, m, d)), Some(label));
        }
        for text in ["2/9/2026", "02-09-2026", "2026-09-02", "2/9"] {
            assert_eq!(parse_solar(text, 2026), Some(Date::new(2026, 9, 2)));
        }
        assert_eq!(parse_solar("29/2/2024", 2026), Some(Date::new(2024, 2, 29)));
        for text in ["31/2/2026", "29/2/2026", "0/9", "2/13", "2026-09-02 extra", "2/9-2026", "2026-09-00"] {
            assert_eq!(parse_solar(text, 2026), None, "{text}");
        }
    }

    #[test]
    fn labels() {
        let date = Date::new;
        for (solar, name) in [((2024, 2, 10), "Giáp Thìn"), ((2025, 1, 29), "Ất Tỵ"), ((2026, 2, 17), "Bính Ngọ"), ((2027, 2, 6), "Đinh Mùi")] {
            assert_eq!(from_solar(date(solar.0, solar.1, solar.2)).year_can_chi(), name);
        }
        let leap = from_solar(date(2025, 7, 25));
        assert_eq!(leap.cell_label(), "1/6N");
        assert!(leap.is_special());
        assert!(leap.full_label().starts_with("1/6"));
        assert!(!from_solar(date(2025, 7, 26)).is_special());
    }
}
