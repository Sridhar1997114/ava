use directories::ProjectDirs;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub timestamp: String,
    pub text: String,
}

impl HistoryEntry {
    pub fn word_count(&self) -> usize {
        self.text.split_whitespace().count()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GamifyProfile {
    pub level: u8,
    pub rank: &'static str,
    pub next_rank: Option<&'static str>,
    pub words_to_next: usize,
    pub progress_pct: f32,
    pub lifetime_words: usize,
    pub lifetime_words_formatted: String,
    pub lifetime_dictations: usize,
    pub time_saved_short: String,
    pub time_compare_sub: String,
    pub installed_ymd: String,
    pub streak_days: u32,
    pub tags: Vec<String>,
}

impl Default for GamifyProfile {
    fn default() -> Self {
        compute_gamify_profile(&LifetimeStats::default(), false)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LifetimeStats {
    pub installed_ymd: String,
    pub lifetime_words: usize,
    pub lifetime_dictations: usize,
    pub streak_days: u32,
    pub last_active_ymd: String,
    pub hands_free_used: bool,
    pub read_aloud_used: bool,
}

impl LifetimeStats {
    pub fn from_storage_str(raw: &str) -> Self {
        let mut st = Self::default();
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "installed_ymd" => st.installed_ymd = v.to_string(),
                "lifetime_words" => st.lifetime_words = v.parse().unwrap_or(0),
                "lifetime_dictations" => st.lifetime_dictations = v.parse().unwrap_or(0),
                "streak_days" => st.streak_days = v.parse().unwrap_or(0),
                "last_active_ymd" => st.last_active_ymd = v.to_string(),
                "hands_free_used" => st.hands_free_used = v == "1" || v == "true",
                "read_aloud_used" => st.read_aloud_used = v == "1" || v == "true",
                _ => {}
            }
        }
        st
    }

    pub fn to_storage_string(&self) -> String {
        format!(
            "installed_ymd={}\nlifetime_words={}\nlifetime_dictations={}\nstreak_days={}\nlast_active_ymd={}\nhands_free_used={}\nread_aloud_used={}\n",
            self.installed_ymd,
            self.lifetime_words,
            self.lifetime_dictations,
            self.streak_days,
            self.last_active_ymd,
            if self.hands_free_used { 1 } else { 0 },
            if self.read_aloud_used { 1 } else { 0 },
        )
    }

    pub fn touch_active_day(&mut self, today_ymd: (i32, u32, u32)) {
        let today_str = format_ymd(today_ymd);
        if self.installed_ymd.is_empty() {
            self.installed_ymd = today_str.clone();
        }
        if self.last_active_ymd == today_str {
            if self.streak_days == 0 {
                self.streak_days = 1;
            }
            return;
        }
        let today_days = days_from_civil(today_ymd.0 as i64, today_ymd.1, today_ymd.2);
        let consecutive = parse_ymd(&self.last_active_ymd)
            .map(|(py, pm, pd)| days_from_civil(py as i64, pm, pd) + 1 == today_days)
            .unwrap_or(false);
        self.streak_days = if consecutive {
            self.streak_days.saturating_add(1).max(1)
        } else {
            1
        };
        self.last_active_ymd = today_str;
    }
}

pub fn compute_gamify_profile(stats: &LifetimeStats, supporter_active: bool) -> GamifyProfile {
    const TIERS: [(usize, u8, &str); 7] = [
        (0, 1, "Starter"),
        (100, 2, "Spark"),
        (500, 3, "Flow"),
        (1_000, 4, "Velocity"),
        (5_000, 5, "Maestro"),
        (20_000, 6, "Mythic"),
        (50_000, 7, "Legend"),
    ];

    let words = stats.lifetime_words;
    let mut idx = 0usize;
    for (i, &(min_w, _, _)) in TIERS.iter().enumerate() {
        if words >= min_w {
            idx = i;
        }
    }
    let (cur_min, level, rank) = TIERS[idx];
    let (next_rank, words_to_next, progress_pct) = if idx + 1 < TIERS.len() {
        let (nxt_min, _, nxt_name) = TIERS[idx + 1];
        let span = (nxt_min - cur_min).max(1) as f32;
        let frac = ((words.saturating_sub(cur_min)) as f32 / span).clamp(0.0, 1.0);
        (Some(nxt_name), nxt_min.saturating_sub(words), frac)
    } else {
        (None, 0, 1.0)
    };

    let saved_secs = saved_secs_for_words(words);
    let typing_secs = typing_secs_for_words(words);

    let mut tags = Vec::new();
    if supporter_active {
        tags.push("Supporter".to_string());
    }
    if saved_secs >= 86_400 {
        tags.push("24h Saved".to_string());
    } else if saved_secs >= 18_000 {
        tags.push("5h Saved".to_string());
    } else if saved_secs >= 3_600 {
        tags.push("1h Saved".to_string());
    } else if saved_secs >= 900 {
        tags.push("15m Saved".to_string());
    } else if saved_secs >= 60 {
        tags.push("1m Saved".to_string());
    }

    if words >= 20_000 {
        tags.push("20K Words".to_string());
    } else if words >= 5_000 {
        tags.push("5K Club".to_string());
    } else if words >= 1_000 {
        tags.push("1K Club".to_string());
    } else if words >= 100 {
        tags.push("100 Words".to_string());
    } else if stats.lifetime_dictations >= 1 {
        tags.push("First Voice".to_string());
    } else {
        tags.push("Day 1".to_string());
    }

    if stats.streak_days >= 30 {
        tags.push("30d Streak".to_string());
    } else if stats.streak_days >= 7 {
        tags.push("7d Streak".to_string());
    } else if stats.streak_days >= 3 {
        tags.push("3d Streak".to_string());
    } else if stats.hands_free_used {
        tags.push("Hands-Free".to_string());
    } else if stats.read_aloud_used {
        tags.push("Voice Reader".to_string());
    } else {
        tags.push("100% Offline".to_string());
    }

    GamifyProfile {
        level,
        rank,
        next_rank,
        words_to_next,
        progress_pct,
        lifetime_words: words,
        lifetime_words_formatted: format_with_commas(words),
        lifetime_dictations: stats.lifetime_dictations,
        time_saved_short: if words == 0 {
            "0s".to_string()
        } else {
            format_duration_short(saved_secs)
        },
        time_compare_sub: format!("vs {} typing", format_duration_short(typing_secs)),
        installed_ymd: stats.installed_ymd.clone(),
        streak_days: stats.streak_days.max(1),
        tags,
    }
}

fn typing_secs_for_words(words: usize) -> u64 {
    ((words as f64) * 3.0).round() as u64
}

fn voice_secs_for_words(words: usize) -> u64 {
    ((words as f64) * (60.0 / 85.0)).round() as u64
}

fn saved_secs_for_words(words: usize) -> u64 {
    if words == 0 {
        0
    } else {
        ((words as f64) * (3.0 - (60.0 / 85.0))).round() as u64
    }
}

pub struct HistoryStore {
    path: PathBuf,
    journal_md_path: PathBuf,
    journal_txt_path: PathBuf,
    stats_path: PathBuf,
    pub stats: LifetimeStats,
    pub entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn load() -> Self {
        let path = history_file_path();
        let data_dir = path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let journal_md_path = data_dir.join("AVA_Journal.md");
        let journal_txt_path = data_dir.join("AVA_Journal.txt");
        let stats_path = data_dir.join("stats.txt");
        Self::load_from_paths(path, stats_path, journal_md_path, journal_txt_path, false)
    }

    pub fn load_from_paths(
        path: PathBuf,
        stats_path: PathBuf,
        journal_md_path: PathBuf,
        journal_txt_path: PathBuf,
        supporter_active: bool,
    ) -> Self {
        let mut entries = Vec::new();
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                if let Some((ts, escaped)) = line.split_once('\t') {
                    let text = unescape(escaped);
                    if !text.is_empty() {
                        entries.push(HistoryEntry {
                            timestamp: ts.to_string(),
                            text,
                        });
                    }
                }
            }
        }

        let mut stats = fs::read_to_string(&stats_path)
            .map(|s| LifetimeStats::from_storage_str(&s))
            .unwrap_or_default();
        let today = local_today_ymd();
        if stats.installed_ymd.is_empty() {
            stats.installed_ymd = format_ymd(today);
        }
        let feed_words: usize = entries.iter().map(HistoryEntry::word_count).sum();
        if feed_words > stats.lifetime_words {
            stats.lifetime_words = feed_words;
        }
        if entries.len() > stats.lifetime_dictations {
            stats.lifetime_dictations = entries.len();
        }
        if stats.streak_days == 0 {
            stats.streak_days = 1;
        }

        let store = Self {
            path,
            journal_md_path,
            journal_txt_path,
            stats_path,
            stats,
            entries,
        };
        store.save_stats();
        store.sync_journals(supporter_active);
        store
    }

    #[allow(dead_code)]
    pub fn append(&mut self, text: &str) {
        self.append_with_supporter(text, false, false);
    }

    pub fn append_with_supporter(&mut self, text: &str, hands_free: bool, supporter_active: bool) {
        let clean = text.trim();
        if clean.is_empty() {
            return;
        }
        let timestamp = format_local_timestamp();
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = writeln!(file, "{}\t{}", timestamp, escape(clean));
        }
        let added_words = clean.split_whitespace().count();
        self.entries.push(HistoryEntry {
            timestamp,
            text: clean.to_string(),
        });
        self.stats.lifetime_words = self.stats.lifetime_words.saturating_add(added_words);
        self.stats.lifetime_dictations = self.stats.lifetime_dictations.saturating_add(1);
        if hands_free {
            self.stats.hands_free_used = true;
        }
        self.stats.touch_active_day(local_today_ymd());
        self.save_stats();
        self.sync_journals(supporter_active);
    }

    pub fn mark_read_aloud(&mut self, supporter_active: bool) {
        if !self.stats.read_aloud_used {
            self.stats.read_aloud_used = true;
            self.save_stats();
            self.sync_journals(supporter_active);
        }
    }

    #[allow(dead_code)]
    pub fn remove_at(&mut self, index: usize) -> bool {
        self.remove_at_with_supporter(index, false)
    }

    pub fn remove_at_with_supporter(&mut self, index: usize, supporter_active: bool) -> bool {
        if index >= self.entries.len() {
            return false;
        }
        self.entries.remove(index);
        self.persist_all();
        self.sync_journals(supporter_active);
        true
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.clear_with_supporter(false);
    }

    pub fn clear_with_supporter(&mut self, supporter_active: bool) {
        self.entries.clear();
        let _ = fs::write(&self.path, "");
        self.sync_journals(supporter_active);
    }

    fn save_stats(&self) {
        if let Some(parent) = self.stats_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&self.stats_path, self.stats.to_storage_string());
    }

    pub fn sync_journals(&self, supporter_active: bool) {
        if let Some(parent) = self.journal_md_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&self.journal_md_path, self.to_markdown_with_supporter(supporter_active));
        let _ = fs::write(&self.journal_txt_path, self.to_plain_text(supporter_active));
    }

    pub fn open_live_journal(&self) -> Result<String, String> {
        self.sync_journals(false);
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer.exe")
                .args([format!("/select,{}", self.journal_md_path.display())])
                .spawn();
        }
        Ok(self
            .journal_md_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.journal_md_path.display().to_string()))
    }

    fn persist_all(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut buf = String::new();
        for entry in &self.entries {
            buf.push_str(&format!("{}\t{}\n", entry.timestamp, escape(&entry.text)));
        }
        let _ = fs::write(&self.path, buf);
    }

    pub fn latest(&self) -> Option<&str> {
        self.entries.last().map(|e| e.text.as_str())
    }

    pub fn gamify_profile(&self, supporter_active: bool) -> GamifyProfile {
        compute_gamify_profile(&self.stats, supporter_active)
    }

    pub fn total_words(&self) -> usize {
        self.stats.lifetime_words
    }

    pub fn total_words_formatted(&self) -> String {
        format_with_commas(self.total_words())
    }

    /// Compares typing at 20 WPM vs voice dictation at ~85 WPM (70-100 WPM).
    pub fn typing_time_short(&self) -> String {
        format_duration_short(typing_secs_for_words(self.total_words()))
    }

    pub fn voice_time_short(&self) -> String {
        format_duration_short(voice_secs_for_words(self.total_words()))
    }

    pub fn time_saved_short(&self) -> String {
        let words = self.total_words();
        if words == 0 {
            return "0s".to_string();
        }
        format_duration_short(saved_secs_for_words(words))
    }

    #[allow(dead_code)]
    pub fn to_markdown(&self) -> String {
        self.to_markdown_with_supporter(false)
    }

    pub fn to_markdown_with_supporter(&self, supporter_active: bool) -> String {
        let prof = self.gamify_profile(supporter_active);
        let tags_line = prof.tags.join(" · ");
        let mut out = String::from("# AVA — Complete Dictation Log\n\n");
        out.push_str(&format!(
            "- **Installed Since:** {}\n- **Rank Badge:** {} (Lv {})\n- **Earned Tags:** {}\n- **Streak:** {}d\n- **Total Words:** {}\n- **Lifetime Dictations:** {}\n- **Estimated Typing Time (20 WPM):** {}\n- **Estimated Voice Time (70–100 WPM avg ~85 WPM):** {}\n- **Net Time Saved:** {}\n\n---\n\n",
            prof.installed_ymd,
            prof.rank,
            prof.level,
            tags_line,
            prof.streak_days,
            prof.lifetime_words_formatted,
            prof.lifetime_dictations,
            self.typing_time_short(),
            self.voice_time_short(),
            self.time_saved_short(),
        ));
        if self.entries.is_empty() {
            out.push_str("_No dictations recorded in active log yet._\n");
            return out;
        }
        for entry in &self.entries {
            let wc = entry.word_count();
            let unit = if wc == 1 { "word" } else { "words" };
            out.push_str(&format!("### {} ({} {})\n\n{}\n\n", entry.timestamp, wc, unit, entry.text));
        }
        out
    }

    pub fn to_plain_text(&self, supporter_active: bool) -> String {
        let prof = self.gamify_profile(supporter_active);
        let mut out = format!(
            "AVA - AGNAA(TM) VOICE AGENT — DAY-1 LOG\r\n\
             =======================================\r\n\
             Installed Since : {}\r\n\
             Rank Badge      : {} (Lv {})\r\n\
             Earned Tags     : {}\r\n\
             Streak          : {}d\r\n\
             Lifetime Words  : {} ({} dictations)\r\n\
             Typing (20 WPM) : {}\r\n\
             Voice (~85 WPM) : {}\r\n\
             Net Time Saved  : {}\r\n\
             ---------------------------------------\r\n\r\n",
            prof.installed_ymd,
            prof.rank,
            prof.level,
            prof.tags.join(", "),
            prof.streak_days,
            prof.lifetime_words_formatted,
            prof.lifetime_dictations,
            self.typing_time_short(),
            self.voice_time_short(),
            self.time_saved_short(),
        );
        if self.entries.is_empty() {
            out.push_str("(No active dictations yet — hold Ctrl + Win anywhere to speak.)\r\n");
            return out;
        }
        for entry in &self.entries {
            let wc = entry.word_count();
            let unit = if wc == 1 { "word" } else { "words" };
            let clean_body = entry.text.replace('\r', "").replace('\n', "\r\n");
            out.push_str(&format!("[{}] ({} {})\r\n{}\r\n\r\n", entry.timestamp, wc, unit, clean_body));
        }
        out
    }

    #[allow(dead_code)]
    pub fn export_markdown_to_downloads(&self) -> Result<PathBuf, String> {
        self.export_markdown_to_downloads_with_supporter(false)
    }

    pub fn export_markdown_to_downloads_with_supporter(&self, supporter_active: bool) -> Result<PathBuf, String> {
        let base_dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().or_else(|| u.desktop_dir()).map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Failed to prepare folder {}: {e}", base_dir.display()))?;
        let stamp = format_filename_stamp();
        let file_path = base_dir.join(format!("AVA_Conversations_{stamp}.md"));
        fs::write(&file_path, self.to_markdown_with_supporter(supporter_active))
            .map_err(|e| format!("Failed to write {}: {e}", file_path.display()))?;
        Ok(file_path)
    }

    #[allow(dead_code)]
    pub fn time_saved_label(&self) -> String {
        format!("{} saved", self.time_saved_short())
    }

    #[allow(dead_code)]
    pub fn format_display(&self) -> String {
        if self.entries.is_empty() {
            return "No dictations yet.".to_string();
        }
        let mut out = String::new();
        for entry in self.entries.iter().rev() {
            let normalized = entry.text.replace('\r', "").replace('\n', "\r\n");
            out.push_str(&format!("[{}]\r\n{}\r\n\r\n", entry.timestamp, normalized));
        }
        out.trim_end().to_string()
    }
}

fn format_duration_short(secs: u64) -> String {
    if secs == 0 {
        return "0s".to_string();
    }
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        let mins = secs / 60;
        let rem_s = secs % 60;
        if rem_s == 0 {
            format!("{mins}m")
        } else {
            format!("{mins}m {rem_s}s")
        }
    } else if secs < 86_400 {
        let hrs = secs / 3600;
        let mins = (secs % 3600) / 60;
        format!("{hrs}h {mins}m")
    } else {
        let days = secs / 86_400;
        let hrs = (secs % 86_400) / 3600;
        let mins = (secs % 3600) / 60;
        if hrs > 0 && mins > 0 {
            format!("{days}d {hrs}h {mins}m")
        } else if hrs > 0 {
            format!("{days}d {hrs}h")
        } else if mins > 0 {
            format!("{days}d {mins}m")
        } else {
            format!("{days}d")
        }
    }
}

pub fn format_with_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn load_dark_mode() -> bool {
    let path = prefs_file_path();
    fs::read_to_string(path)
        .map(|s| s.trim() == "dark")
        .unwrap_or(true)
}

pub fn save_dark_mode(dark: bool) {
    let path = prefs_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, if dark { "dark" } else { "light" });
}

pub fn load_model_pref() -> Option<String> {
    let path = model_pref_file_path();
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_model_pref(tier_key: &str) {
    let path = model_pref_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, tier_key);
}

fn model_pref_file_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().join("model_pref_v3.txt");
    }
    PathBuf::from("ava_model_pref.txt")
}

pub fn load_lang_pref() -> Option<String> {
    let path = lang_pref_file_path();
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_lang_pref(lang_key: &str) {
    let path = lang_pref_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, lang_key);
}

fn lang_pref_file_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().join("lang_pref.txt");
    }
    PathBuf::from("ava_lang_pref.txt")
}

pub fn load_mic_pref() -> Option<String> {
    let path = mic_pref_file_path();
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "default")
}

pub fn save_mic_pref(mic_name: Option<&str>) {
    let path = mic_pref_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let val = mic_name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("default");
    let _ = fs::write(path, val);
}

fn mic_pref_file_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().join("mic_pref.txt");
    }
    PathBuf::from("ava_mic_pref.txt")
}

pub fn load_mic_gain_pref() -> Option<String> {
    let path = mic_gain_pref_file_path();
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_mic_gain_pref(gain_key: &str) {
    let path = mic_gain_pref_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, gain_key);
}

fn mic_gain_pref_file_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().join("mic_gain_pref.txt");
    }
    PathBuf::from("ava_mic_gain_pref.txt")
}

fn history_file_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().join("history.tsv");
    }
    PathBuf::from("ava_history.tsv")
}

fn data_file_path(filename: &str) -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().join(filename);
    }
    PathBuf::from(format!("ava_{filename}"))
}

fn load_bool_pref(filename: &str, default: bool) -> bool {
    fs::read_to_string(data_file_path(filename))
        .ok()
        .and_then(|s| match s.trim() {
            "1" | "true" | "on" => Some(true),
            "0" | "false" | "off" => Some(false),
            _ => None,
        })
        .unwrap_or(default)
}

fn save_bool_pref(filename: &str, val: bool) {
    let path = data_file_path(filename);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, if val { "1" } else { "0" });
}

pub fn load_hud_enabled() -> bool {
    load_bool_pref("hud_pref.txt", true)
}

pub fn save_hud_enabled(val: bool) {
    save_bool_pref("hud_pref.txt", val);
}

pub fn load_live_preview_enabled() -> bool {
    load_bool_pref("live_preview_pref.txt", true)
}

pub fn save_live_preview_enabled(val: bool) {
    save_bool_pref("live_preview_pref.txt", val);
}

#[cfg(target_os = "windows")]
pub fn has_package_identity() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    unsafe {
        let k32 = GetModuleHandleW([b'k' as u16, b'e' as u16, b'r' as u16, b'n' as u16, b'e' as u16, b'l' as u16, b'3' as u16, b'2' as u16, 0].as_ptr());
        if k32.is_null() {
            return false;
        }
        let proc_ptr = GetProcAddress(k32, b"GetCurrentPackageFullName\0".as_ptr());
        if proc_ptr.is_none() {
            return false;
        }
        let get_pkg: extern "system" fn(*mut u32, *mut u16) -> i32 = std::mem::transmute(proc_ptr);
        let mut len: u32 = 0;
        let rc = get_pkg(&mut len, std::ptr::null_mut());
        rc == 0 || rc == 122
    }
}

#[cfg(target_os = "windows")]
pub fn is_autostart_enabled() -> bool {
    if has_package_identity() {
        return false;
    }
    std::process::Command::new("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "AVA",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
pub fn set_autostart_enabled(enable: bool) -> Result<(), String> {
    if has_package_identity() {
        let _ = std::process::Command::new("explorer.exe")
            .arg("ms-settings:startupapps")
            .spawn();
        return Ok(());
    }
    if enable {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Failed to locate ava.exe: {e}"))?;
        let val = format!("\"{}\"", exe.display());
        let st = std::process::Command::new("reg.exe")
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "AVA",
                "/t",
                "REG_SZ",
                "/d",
                &val,
                "/f",
            ])
            .status()
            .map_err(|e| format!("Failed to run reg.exe: {e}"))?;
        if !st.success() {
            return Err("Could not enable Windows startup entry".to_string());
        }
    } else {
        let _ = std::process::Command::new("reg.exe")
            .args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "AVA",
                "/f",
            ])
            .status();
    }
    Ok(())
}

fn prefs_file_path() -> PathBuf {
    data_file_path("prefs.txt")
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn format_ymd(ymd: (i32, u32, u32)) -> String {
    format!("{:04}-{:02}-{:02}", ymd.0, ymd.1, ymd.2)
}

fn parse_ymd(s: &str) -> Option<(i32, u32, u32)> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    Some((
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ))
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let d = i64::from(d);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn local_today_ymd() -> (i32, u32, u32) {
    #[cfg(target_os = "windows")]
    {
        if let Some((y, m, d, _, _)) = win_local_datetime_full() {
            return (y as i32, m as u32, d as u32);
        }
    }
    (2026, 12, 17)
}

fn format_filename_stamp() -> String {
    #[cfg(target_os = "windows")]
    {
        if let Some((year, mon, day, hh, mm)) = win_local_datetime_full() {
            return format!("{year:04}-{mon:02}-{day:02}_{hh:02}{mm:02}");
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn format_local_timestamp() -> String {
    #[cfg(target_os = "windows")]
    {
        if let Some((_, mon, day, hh, mm)) = win_local_datetime_full() {
            const MONTHS: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun",
                "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            let m_str = MONTHS
                .get((mon as usize).saturating_sub(1))
                .copied()
                .unwrap_or("Day");
            return format!("{m_str} {day:02}, {hh:02}:{mm:02}");
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mins = (secs / 60) % (24 * 60);
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

#[cfg(target_os = "windows")]
fn win_local_datetime_full() -> Option<(u16, u16, u16, u16, u16)> {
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
    Some((st.year, st.month, st.day, st.hour, st.minute))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_escape() {
        let original = "Plan:\n- First item\twith tab\n- C:\\path";
        assert_eq!(unescape(&escape(original)), original);
    }

    #[test]
    fn formats_comma_numbers() {
        assert_eq!(format_with_commas(0), "0");
        assert_eq!(format_with_commas(999), "999");
        assert_eq!(format_with_commas(1248), "1,248");
        assert_eq!(format_with_commas(1_000_000), "1,000,000");
    }

    #[test]
    fn exports_clean_markdown_and_20_vs_85_wpm_math() {
        let store = HistoryStore {
            path: PathBuf::from("unused"),
            journal_md_path: PathBuf::from("unused.md"),
            journal_txt_path: PathBuf::from("unused.txt"),
            stats_path: PathBuf::from("unused_stats.txt"),
            stats: LifetimeStats {
                installed_ymd: "2026-12-17".into(),
                lifetime_words: 170,
                lifetime_dictations: 1,
                streak_days: 1,
                last_active_ymd: "2026-12-17".into(),
                hands_free_used: false,
                read_aloud_used: false,
            },
            entries: vec![HistoryEntry {
                timestamp: "Dec 04, 17:20".into(),
                text: vec!["word"; 170].join(" "),
            }],
        };
        assert_eq!(store.typing_time_short(), "8m 30s"); // 170 / 20 = 8.5 min
        assert_eq!(store.voice_time_short(), "2m"); // 170 / 85 = 2.0 min
        assert_eq!(store.time_saved_short(), "6m 30s");
        let md = store.to_markdown();
        assert!(md.contains("# AVA — Complete Dictation Log"));
        assert!(md.contains("**Rank Badge:** Spark (Lv 2)"));
        assert!(md.contains("### Dec 04, 17:20 (170 words)"));
        let txt = store.to_plain_text(false);
        assert!(txt.contains("Net Time Saved  : 6m 30s"));
    }

    #[test]
    fn gamification_ranks_tags_and_day1_journals_persist_after_clear() {
        let tmp = std::env::temp_dir().join("ava_hist_gamify_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let h_path = tmp.join("history.tsv");
        let s_path = tmp.join("stats.txt");
        let md_path = tmp.join("AVA_Journal.md");
        let txt_path = tmp.join("AVA_Journal.txt");

        let mut store = HistoryStore::load_from_paths(h_path, s_path, md_path.clone(), txt_path.clone(), false);
        let words_1100 = vec!["voice"; 1100].join(" ");
        store.append_with_supporter(&words_1100, true, true);

        let prof = store.gamify_profile(true);
        assert_eq!(prof.rank, "Velocity");
        assert_eq!(prof.level, 4);
        assert_eq!(prof.next_rank, Some("Maestro"));
        assert_eq!(prof.words_to_next, 3900);
        assert!(prof.tags.contains(&"Supporter".to_string()));
        assert!(prof.tags.contains(&"15m Saved".to_string()));
        assert!(prof.tags.contains(&"1K Club".to_string()));

        // Clearing active cards keeps lifetime Day-1 words & time saved in .md/.txt journals!
        store.clear_with_supporter(true);
        assert_eq!(store.total_words(), 1100);
        let md = fs::read_to_string(&md_path).unwrap();
        let txt = fs::read_to_string(&txt_path).unwrap();
        assert!(md.contains("Velocity (Lv 4)"));
        assert!(txt.contains("Velocity (Lv 4)"));
        assert!(txt.contains("Lifetime Words  : 1,100 (1 dictations)"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn durations_over_24h_use_days_and_top_tiers_are_legendary() {
        assert_eq!(format_duration_short(86_399), "23h 59m");
        assert_eq!(format_duration_short(86_400), "1d");
        assert_eq!(format_duration_short(87_300), "1d 15m");
        assert_eq!(format_duration_short(90_000), "1d 1h");
        assert_eq!(format_duration_short(110_700), "1d 6h 45m");

        let stats_t6 = LifetimeStats {
            lifetime_words: 20_000,
            ..LifetimeStats::default()
        };
        let p6 = compute_gamify_profile(&stats_t6, false);
        assert_eq!(p6.level, 6);
        assert_eq!(p6.rank, "Mythic");
        assert_eq!(p6.next_rank, Some("Legend"));

        let stats_t7 = LifetimeStats {
            lifetime_words: 50_000,
            ..LifetimeStats::default()
        };
        let p7 = compute_gamify_profile(&stats_t7, false);
        assert_eq!(p7.level, 7);
        assert_eq!(p7.rank, "Legend");
        assert_eq!(p7.next_rank, None);
    }
}
