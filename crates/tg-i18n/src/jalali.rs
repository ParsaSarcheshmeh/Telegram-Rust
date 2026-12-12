//! Exact Gregorian <-> Jalali (Persian Solar Hijri / Shamsi) calendar conversion
//! and Persian/Arabic numeral formatting.

use chrono::{DateTime, Datelike, Local, Timelike, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JalaliDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl JalaliDate {
    /// Convert a Gregorian `(year, month, day)` date to a Jalali (Solar Hijri) date.
    /// Uses the well-verified Borkowski / Kazimierz algorithm accurate across centuries.
    pub fn from_gregorian(g_y: i32, g_m: u32, g_d: u32) -> Self {
        let g_d_m = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let gy2 = if g_m > 2 { g_y + 1 } else { g_y };
        let mut days = 355666
            + (365 * g_y)
            + ((gy2 + 3) / 4)
            - ((gy2 + 99) / 100)
            + ((gy2 + 399) / 400)
            + g_d as i32
            + g_d_m[(g_m.clamp(1, 12) - 1) as usize];

        let mut jy = -1595 + (33 * (days / 12053));
        days %= 12053;
        jy += 4 * (days / 1461);
        days %= 1461;
        if days > 365 {
            jy += (days - 1) / 365;
            days = (days - 1) % 365;
        }
        let (jm, jd) = if days < 186 {
            (1 + days / 31, 1 + (days % 31))
        } else {
            (7 + (days - 186) / 30, 1 + ((days - 186) % 30))
        };

        Self {
            year: jy,
            month: jm as u32,
            day: jd as u32,
        }
    }

    pub fn month_name_fa(&self) -> &'static str {
        match self.month {
            1 => "فروردین",
            2 => "اردیبهشت",
            3 => "خرداد",
            4 => "تیر",
            5 => "مرداد",
            6 => "شهریور",
            7 => "مهر",
            8 => "آبان",
            9 => "آذر",
            10 => "دی",
            11 => "بهمن",
            12 => "اسفند",
            _ => "",
        }
    }

    pub fn month_name_en(&self) -> &'static str {
        match self.month {
            1 => "Farvardin",
            2 => "Ordibehesht",
            3 => "Khordad",
            4 => "Tir",
            5 => "Mordad",
            6 => "Shahrivar",
            7 => "Mehr",
            8 => "Aban",
            9 => "Azar",
            10 => "Dey",
            11 => "Bahman",
            12 => "Esfand",
            _ => "",
        }
    }

    pub fn format_fa(&self, persian_digits: bool) -> String {
        let s = format!("{} {} {}", self.day, self.month_name_fa(), self.year);
        if persian_digits {
            to_persian_digits(&s)
        } else {
            s
        }
    }

    pub fn format_en(&self) -> String {
        format!("{} {} {}", self.day, self.month_name_en(), self.year)
    }
}

/// Convert ASCII digits `0..=9` to Persian digits `۰..=۹`.
pub fn to_persian_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '0' => '۰',
            '1' => '۱',
            '2' => '۲',
            '3' => '۳',
            '4' => '۴',
            '5' => '۵',
            '6' => '۶',
            '7' => '۷',
            '8' => '۸',
            '9' => '۹',
            other => other,
        })
        .collect()
}

/// Convert ASCII digits `0..=9` to Eastern Arabic digits `٠..=٩`.
pub fn to_arabic_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '0' => '٠',
            '1' => '١',
            '2' => '٢',
            '3' => '٣',
            '4' => '٤',
            '5' => '٥',
            '6' => '٦',
            '7' => '٧',
            '8' => '٨',
            '9' => '٩',
            other => other,
        })
        .collect()
}

/// Format a Unix timestamp as `HH:MM`, optionally using Persian digits.
pub fn format_time_hm(unix_secs: i64, persian_digits: bool) -> String {
    let dt = DateTime::<Utc>::from_timestamp(unix_secs, 0)
        .unwrap_or_else(Utc::now)
        .with_timezone(&Local);
    let raw = format!("{:02}:{:02}", dt.hour(), dt.minute());
    if persian_digits {
        to_persian_digits(&raw)
    } else {
        raw
    }
}

/// Format a Unix timestamp as a date divider (Jalali or Gregorian).
pub fn format_date_divider(
    unix_secs: i64,
    use_jalali: bool,
    is_persian: bool,
    persian_digits: bool,
) -> String {
    let dt = DateTime::<Utc>::from_timestamp(unix_secs, 0)
        .unwrap_or_else(Utc::now)
        .with_timezone(&Local);
    if use_jalali {
        let j = JalaliDate::from_gregorian(dt.year(), dt.month(), dt.day());
        if is_persian {
            j.format_fa(persian_digits)
        } else {
            j.format_en()
        }
    } else {
        let raw = dt.format("%B %d, %Y").to_string();
        if persian_digits {
            to_persian_digits(&raw)
        } else {
            raw
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nowruz_1403() {
        // 2024-03-20 is 1 Farvardin 1403
        let j = JalaliDate::from_gregorian(2024, 3, 20);
        assert_eq!(
            j,
            JalaliDate {
                year: 1403,
                month: 1,
                day: 1
            }
        );
    }

    #[test]
    fn test_known_date_1405() {
        // 2026-12-12 is 21 Azar 1405
        let j = JalaliDate::from_gregorian(2026, 12, 12);
        assert_eq!(j.year, 1405);
        assert_eq!(j.month, 9);
        assert_eq!(j.day, 21);
        assert_eq!(j.format_fa(true), "۲۱ آذر ۱۴۰۵");
    }

    #[test]
    fn test_persian_digits() {
        assert_eq!(to_persian_digits("14:39"), "۱۴:۳۹");
    }
}
