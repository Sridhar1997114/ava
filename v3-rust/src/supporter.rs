use directories::ProjectDirs;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SUPPORTER_MUTE_DAYS: i64 = 90;
pub const DEFAULT_RAZORPAY_URL: &str = "https://agnaa.in";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupporterUiInfo {
    pub active: bool,
    pub until_display: String,
    pub days_remaining: u32,
    pub confirmation_id: String,
    pub channel: String,
    pub masked_ref: String,
}

impl Default for SupporterUiInfo {
    fn default() -> Self {
        Self {
            active: false,
            until_display: String::new(),
            days_remaining: 0,
            confirmation_id: String::new(),
            channel: String::new(),
            masked_ref: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SupporterStore {
    pub paid_until_day: i64,
    pub paid_until_ymd: String,
    pub confirmation_id: String,
    pub channel: String,
    pub masked_ref: String,
    pub last_nudge_ymd: String,
}

impl SupporterStore {
    pub fn load() -> Self {
        let path = supporter_file_path();
        let raw = fs::read_to_string(path).unwrap_or_default();
        Self::from_storage_str(&raw)
    }

    pub fn from_storage_str(raw: &str) -> Self {
        let mut st = Self::default();
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "paid_until_day" => st.paid_until_day = v.parse().unwrap_or(0),
                "paid_until_ymd" => st.paid_until_ymd = v.to_string(),
                "confirmation_id" => st.confirmation_id = v.to_string(),
                "channel" => st.channel = v.to_string(),
                "masked_ref" => st.masked_ref = v.to_string(),
                "last_nudge_ymd" => st.last_nudge_ymd = v.to_string(),
                _ => {}
            }
        }
        st
    }

    pub fn to_storage_string(&self) -> String {
        format!(
            "paid_until_day={}\npaid_until_ymd={}\nconfirmation_id={}\nchannel={}\nmasked_ref={}\nlast_nudge_ymd={}\n",
            self.paid_until_day,
            self.paid_until_ymd,
            self.confirmation_id,
            self.channel,
            self.masked_ref,
            self.last_nudge_ymd
        )
    }

    pub fn save(&self) {
        let path = supporter_file_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, self.to_storage_string());
    }

    pub fn is_active(&self) -> bool {
        let today = today_epoch_day();
        self.is_active_on_day(today)
    }

    pub fn is_active_on_day(&self, today_day: i64) -> bool {
        self.paid_until_day >= today_day && !self.confirmation_id.is_empty()
    }

    pub fn ui_info(&self) -> SupporterUiInfo {
        self.ui_info_on_day(today_epoch_day())
    }

    pub fn ui_info_on_day(&self, today_day: i64) -> SupporterUiInfo {
        if !self.is_active_on_day(today_day) {
            return SupporterUiInfo::default();
        }
        let rem = (self.paid_until_day - today_day).clamp(1, 365) as u32;
        SupporterUiInfo {
            active: true,
            until_display: format_human_ymd(&self.paid_until_ymd),
            days_remaining: rem,
            confirmation_id: self.confirmation_id.clone(),
            channel: self.channel.clone(),
            masked_ref: self.masked_ref.clone(),
        }
    }

    pub fn should_show_daily_nudge(&self, total_words: usize, min_words: usize) -> bool {
        if self.is_active() || total_words < min_words {
            return false;
        }
        let today = format_ymd(local_today_ymd());
        self.last_nudge_ymd != today
    }

    pub fn mark_daily_nudge_shown(&mut self) {
        self.last_nudge_ymd = format_ymd(local_today_ymd());
        self.save();
    }

    pub fn verify_and_activate(&mut self, raw_ref: &str) -> Result<SupporterUiInfo, String> {
        let today_ymd = local_today_ymd();
        let res = self.verify_and_activate_on_ymd(raw_ref, today_ymd);
        if res.is_ok() {
            self.save();
        }
        res
    }

    pub fn verify_and_activate_on_ymd(
        &mut self,
        raw_ref: &str,
        today_ymd: (i32, u32, u32),
    ) -> Result<SupporterUiInfo, String> {
        let grant = verify_reference_on_ymd(raw_ref, today_ymd)?;
        self.paid_until_day = grant.until_day;
        self.paid_until_ymd = grant.until_ymd;
        self.confirmation_id = grant.confirmation_id;
        self.channel = grant.channel;
        self.masked_ref = grant.masked_ref;
        let today_day = days_from_civil(today_ymd.0 as i64, today_ymd.1, today_ymd.2);
        Ok(self.ui_info_on_day(today_day))
    }

    pub fn clear_pass(&mut self) {
        self.paid_until_day = 0;
        self.paid_until_ymd.clear();
        self.confirmation_id.clear();
        self.channel.clear();
        self.masked_ref.clear();
        self.save();
    }
}

#[derive(Clone, Debug)]
struct SupporterGrant {
    until_day: i64,
    until_ymd: String,
    confirmation_id: String,
    channel: String,
    masked_ref: String,
}

fn verify_reference_on_ymd(
    raw_ref: &str,
    today_ymd: (i32, u32, u32),
) -> Result<SupporterGrant, String> {
    let trimmed = raw_ref.trim();
    if trimmed.is_empty() {
        return Err("Copy your 12-digit UPI UTR, Razorpay ID (pay_...), or Key first".to_string());
    }

    let today_day = days_from_civil(today_ymd.0 as i64, today_ymd.1, today_ymd.2);

    // 1. Signed offline supporter key: AVA-YYYYMMDD-HHHHHHHH
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("AVA-") || upper.starts_with("AGNA-") {
        let issue_ymd = verify_signed_key(&upper)?;
        let issue_day = days_from_civil(issue_ymd.0 as i64, issue_ymd.1, issue_ymd.2);
        if issue_day > today_day + 2 {
            return Err("Supporter key issue date is in the future".to_string());
        }
        let until_day = issue_day + SUPPORTER_MUTE_DAYS;
        if until_day < today_day {
            return Err("Supporter key expired (older than 90 days)".to_string());
        }
        let (uy, um, ud) = civil_from_days(until_day);
        return Ok(SupporterGrant {
            until_day,
            until_ymd: format!("{uy:04}-{um:02}-{ud:02}"),
            confirmation_id: compute_confirmation_id(&upper, today_ymd),
            channel: "Supporter Key".to_string(),
            masked_ref: mask_ref(&upper),
        });
    }

    // 2. Razorpay Payment ID: pay_<10..24 alphanumeric>
    if trimmed.starts_with("pay_") {
        let suffix = &trimmed[4..];
        let valid_chars = (10..=24).contains(&suffix.len())
            && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
            && !all_same_byte(suffix.as_bytes())
            && suffix.bytes().any(|b| b.is_ascii_digit())
            && suffix.bytes().any(|b| b.is_ascii_alphabetic());
        if !valid_chars {
            return Err("Invalid Razorpay ID (expected format like pay_Q9xK4mN2p8Zr1A)".to_string());
        }
        let until_day = today_day + SUPPORTER_MUTE_DAYS;
        let (uy, um, ud) = civil_from_days(until_day);
        return Ok(SupporterGrant {
            until_day,
            until_ymd: format!("{uy:04}-{um:02}-{ud:02}"),
            confirmation_id: compute_confirmation_id(trimmed, today_ymd),
            channel: "Razorpay".to_string(),
            masked_ref: mask_ref(trimmed),
        });
    }

    // 3. Direct UPI RRN / UTR (NPCI 12-digit transaction reference)
    let mut digits = String::with_capacity(16);
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        }
    }
    let clean_alpha_prefix_ok = trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | ':' | 'U' | 'u' | 'T' | 't' | 'R' | 'r' | 'P' | 'p' | 'I' | 'i' | 'E' | 'e' | 'F' | 'f' | 'N' | 'n' | 'O' | 'o' | '.'));
    if clean_alpha_prefix_ok && digits.len() == 12 {
        if all_same_byte(digits.as_bytes()) || is_sequential_digits(&digits) {
            return Err("Please enter your real 12-digit UPI UTR / Ref number".to_string());
        }
        let until_day = today_day + SUPPORTER_MUTE_DAYS;
        let (uy, um, ud) = civil_from_days(until_day);
        return Ok(SupporterGrant {
            until_day,
            until_ymd: format!("{uy:04}-{um:02}-{ud:02}"),
            confirmation_id: compute_confirmation_id(&digits, today_ymd),
            channel: "UPI (8826214348@ybl)".to_string(),
            masked_ref: format!("UTR ••••{}", &digits[8..]),
        });
    }

    Err("Unrecognized reference — paste 12-digit UPI UTR, Razorpay ID (pay_...), or AVA Key".to_string())
}

#[cfg(test)]
pub fn generate_supporter_key(issue_ymd: (i32, u32, u32)) -> String {
    let date_part = format!("{:04}{:02}{:02}", issue_ymd.0, issue_ymd.1, issue_ymd.2);
    let sig = key_signature(&date_part);
    format!("AVA-{date_part}-{sig:08X}")
}

fn verify_signed_key(upper: &str) -> Result<(i32, u32, u32), String> {
    let parts: Vec<&str> = upper.split('-').collect();
    if parts.len() != 3 || parts[1].len() != 8 || parts[2].len() != 8 {
        return Err("Invalid Supporter Key format (expected AVA-YYYYMMDD-XXXXXXXX)".to_string());
    }
    let y: i32 = parts[1][0..4].parse().map_err(|_| "Invalid year in key".to_string())?;
    let m: u32 = parts[1][4..6].parse().map_err(|_| "Invalid month in key".to_string())?;
    let d: u32 = parts[1][6..8].parse().map_err(|_| "Invalid day in key".to_string())?;
    if !(2025..=2099).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err("Invalid date in Supporter Key".to_string());
    }
    let got_sig = u32::from_str_radix(parts[2], 16)
        .map_err(|_| "Invalid checksum in Supporter Key".to_string())?;
    if got_sig != key_signature(parts[1]) {
        return Err("Supporter Key checksum mismatch".to_string());
    }
    Ok((y, m, d))
}

fn key_signature(date_yyyymmdd: &str) -> u32 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in b"AGNAA-FOUNDATION-AVA-SUPPORTER-90D|" {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    for b in date_yyyymmdd.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h >> 32) ^ h) as u32
}

fn compute_confirmation_id(norm_ref: &str, today_ymd: (i32, u32, u32)) -> String {
    let mut h: u64 = 0x9e3779b97f4a7c15;
    for b in norm_ref.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let stamp = format!("{:04}{:02}{:02}", today_ymd.0, today_ymd.1, today_ymd.2);
    for b in stamp.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let code = ((h >> 32) ^ h) as u32;
    format!("AGNA-{:04X}-{:04X}", (code >> 16) as u16, code as u16)
}

fn mask_ref(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 8 {
        return s.to_string();
    }
    let head: String = chars[..5].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}•••{tail}")
}

fn all_same_byte(bytes: &[u8]) -> bool {
    bytes.first().map(|&first| bytes.iter().all(|&b| b == first)).unwrap_or(true)
}

fn is_sequential_digits(s: &str) -> bool {
    let b = s.as_bytes();
    let asc = b.windows(2).all(|w| (w[1] as i16 - w[0] as i16).rem_euclid(10) == 1);
    let desc = b.windows(2).all(|w| (w[0] as i16 - w[1] as i16).rem_euclid(10) == 1);
    asc || desc
}

pub fn razorpay_support_url() -> String {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        let p = dirs.data_dir().join("razorpay_url.txt");
        if let Ok(url) = fs::read_to_string(p) {
            let trimmed = url.trim();
            if trimmed.starts_with("https://") {
                return trimmed.to_string();
            }
        }
    }
    DEFAULT_RAZORPAY_URL.to_string()
}

fn supporter_file_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().join("supporter_state.txt");
    }
    PathBuf::from("ava_supporter_state.txt")
}

pub fn today_epoch_day() -> i64 {
    let (y, m, d) = local_today_ymd();
    days_from_civil(y as i64, m, d)
}

pub fn local_today_ymd() -> (i32, u32, u32) {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct SystemTimeWin {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe {
            GetLocalTime(&mut st);
        }
        if st.year >= 2020 && (1..=12).contains(&st.month) && (1..=31).contains(&st.day) {
            return (st.year as i32, st.month as u32, st.day as u32);
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    (y as i32, m, d)
}

fn format_ymd(ymd: (i32, u32, u32)) -> String {
    format!("{:04}-{:02}-{:02}", ymd.0, ymd.1, ymd.2)
}

fn format_human_ymd(ymd: &str) -> String {
    let parts: Vec<&str> = ymd.split('-').collect();
    if parts.len() != 3 {
        return ymd.to_string();
    }
    let y: i32 = parts[0].parse().unwrap_or(2026);
    let m: usize = parts[1].parse().unwrap_or(1);
    let d: u32 = parts[2].parse().unwrap_or(1);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun",
        "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MONTHS.get(m.saturating_sub(1)).copied().unwrap_or("Jan");
    format!("{mon} {d}, {y}")
}

/// Howard Hinnant's civil-from/to-days algorithms (exact across leap years).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let m = m as i64;
    let d = d as i64;
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_upi_utr_and_mutes_90_days() {
        let mut st = SupporterStore::default();
        let today = (2026, 12, 15);
        assert!(st.verify_and_activate_on_ymd("000000000000", today).is_err());
        assert!(st.verify_and_activate_on_ymd("123456789012", today).is_err());
        assert!(st.verify_and_activate_on_ymd("short", today).is_err());

        let info = st
            .verify_and_activate_on_ymd("UTR 635048192034", today)
            .expect("valid 12-digit UTR");
        assert!(info.active);
        assert_eq!(info.until_display, "Mar 15, 2027");
        assert_eq!(info.days_remaining, 90);
        assert_eq!(info.masked_ref, "UTR ••••2034");
        assert!(info.confirmation_id.starts_with("AGNA-"));

        let d_today = days_from_civil(2026, 12, 15);
        assert!(st.is_active_on_day(d_today));
        assert!(st.is_active_on_day(d_today + 90));
        assert!(!st.is_active_on_day(d_today + 91));
    }

    #[test]
    fn validates_razorpay_payment_id_and_signed_key() {
        let mut st = SupporterStore::default();
        let today = (2026, 12, 15);

        let info = st
            .verify_and_activate_on_ymd("pay_Q9xK4mN2p8Zr1A", today)
            .expect("valid Razorpay payment ID");
        assert_eq!(info.channel, "Razorpay");
        assert_eq!(info.until_display, "Mar 15, 2027");

        let key = generate_supporter_key(today);
        let key_info = st
            .verify_and_activate_on_ymd(&key, today)
            .expect("valid signed supporter key");
        assert_eq!(key_info.channel, "Supporter Key");
        assert_eq!(key_info.until_display, "Mar 15, 2027");
    }

    #[test]
    fn daily_nudge_fires_once_per_day_and_respects_paid_mute() {
        let mut st = SupporterStore::default();
        let today = format_ymd(local_today_ymd());

        assert!(!st.should_show_daily_nudge(5, 15));
        assert!(st.should_show_daily_nudge(40, 15));

        st.last_nudge_ymd = today.clone();
        assert!(!st.should_show_daily_nudge(40, 15));

        st.last_nudge_ymd = "2020-01-01".to_string();
        let today_ymd = local_today_ymd();
        let key = generate_supporter_key(today_ymd);
        st.verify_and_activate_on_ymd(&key, today_ymd).unwrap();
        assert!(!st.should_show_daily_nudge(500, 15));
    }

    #[test]
    fn roundtrips_storage_string() {
        let mut st = SupporterStore::default();
        st.verify_and_activate_on_ymd("635048192034", (2026, 12, 15)).unwrap();
        st.last_nudge_ymd = "2026-12-15".to_string();
        let raw = st.to_storage_string();
        let parsed = SupporterStore::from_storage_str(&raw);
        assert_eq!(parsed.paid_until_day, st.paid_until_day);
        assert_eq!(parsed.paid_until_ymd, "2027-03-15");
        assert_eq!(parsed.confirmation_id, st.confirmation_id);
        assert_eq!(parsed.last_nudge_ymd, "2026-12-15");
    }
}