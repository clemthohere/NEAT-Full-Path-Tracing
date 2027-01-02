//! Anonymizer for problem reports: strips Windows/Linux user paths, usernames, computer names,
//! custom folder paths, emails, hardware instance IDs, MAC/IP addresses, webhook URLs, bearer
//! tokens, and secret key-value pairs before any diagnostic file is written to a report archive.
//!
//! Ported from Tequila v1.0.0 (`recompdev/tequila`, `launcher/src-tauri/src/support.rs`,
//! GPL-3.0-or-later).

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::{Captures, Regex};

pub(crate) const CUT_MARK: &str = " [...]";
const REDACTED: &str = "<REDACTED>";
const SECRET_WORDS: &[&str] = &[
    "token", "secret", "password", "passwd", "pwd", "webhook", "apikey", "api_key", "auth",
    "cookie", "session", "bearer", "private",
];

/// Generic names that say nothing about who the player is and appear in normal logs; only their
/// full profile folder path is redacted when they match.
const NOBODY: &[&str] = &[
    "user", "users", "admin", "administrator", "owner", "guest", "default", "public", "player",
    "gamer", "game", "home", "pc", "test", "windows", "native", "classic", "neat", "tequila",
    "launcher",
];

/// Replaces user identity, custom PC paths, device identifiers, and secrets in diagnostic text.
#[derive(Clone)]
pub struct Anonymizer {
    /// Lower-cased folders and their placeholders, using `\\` separators, longest first.
    folders: Vec<(Vec<char>, &'static str)>,
    /// Lower-cased account/host names and their placeholders, replaced on word boundaries.
    names: Vec<(Vec<char>, &'static str)>,
    /// Whether paths outside known folders and standard OS directories are shortened to `<path>\`.
    pub(crate) short_paths: bool,
}

impl Anonymizer {
    pub fn from_env() -> Self {
        let var = |key| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
        let profile = var("USERPROFILE").or_else(|| var("HOME"));
        let name = var("USERNAME").or_else(|| var("USER"));
        let mut made = Self::new(profile.as_deref(), name.as_deref());
        if let Some(pc) = var("COMPUTERNAME").or_else(|| var("HOSTNAME")) {
            made.add_name(&pc, "<PC>");
        }
        made
    }

    pub fn new(profile: Option<&str>, name: Option<&str>) -> Self {
        let mut made = Self {
            folders: Vec::new(),
            names: Vec::new(),
            short_paths: false,
        };
        if let Some(profile) = profile {
            made.add_folder(profile, "<USER>");
            // Profile folder leaf may differ from the account username.
            made.add_name(
                profile
                    .trim_end_matches(['\\', '/'])
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or_default(),
                "<USER>",
            );
        }
        made.add_name(name.unwrap_or_default(), "<USER>");
        made
    }

    /// Replaces `folder` with `with` in all cleaned text.
    pub(crate) fn add_folder(&mut self, folder: &str, with: &'static str) {
        let back = folder.trim_end_matches(['\\', '/']).replace('/', "\\");
        for path in [self.clean_folders(&back), back] {
            let path = folded(&path);
            if path.len() > 3
                && path.contains(&'\\')
                && !self.folders.iter().any(|(known, _)| *known == path)
            {
                self.folders.push((path, with));
            }
        }
        self.folders
            .sort_by_key(|(folder, _)| std::cmp::Reverse(folder.len()));
    }

    fn clean_folders(&self, line: &str) -> String {
        self.folders
            .iter()
            .fold(line.to_owned(), |line, (folder, with)| {
                replace_matches(&line, folder, with, ends_part)
            })
    }

    pub(crate) fn add_name(&mut self, name: &str, with: &'static str) {
        let name = name.trim();
        let folded = folded(name);
        if name.chars().count() < 2
            || name.contains(':')
            || NOBODY.iter().any(|nobody| name.eq_ignore_ascii_case(nobody))
            || self.names.iter().any(|(known, _)| *known == folded)
        {
            return;
        }
        self.names.push((folded, with));
    }

    pub fn clean(&self, text: &str) -> String {
        text.lines()
            .map(|line| self.clean_line(line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn clean_line(&self, line: &str) -> String {
        let mut out = self.clean_folders(&without_cut_path(line));
        for (name, with) in &self.names {
            out = replace_matches(&out, name, with, |after| !after.is_some_and(is_word));
        }
        out = redact_ids(&out);
        if self.short_paths {
            out = short_paths(&out);
        }
        redact_secrets(&out)
    }
}

fn without_cut_path(line: &str) -> Cow<'_, str> {
    static CUT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\b[a-z]:[\\/][^:*?"<>|]*( \[\.\.\.\])$"#).expect("valid cut path regex")
    });
    if line.ends_with(CUT_MARK) {
        CUT.replace(line, "<path>${1}")
    } else {
        line.into()
    }
}

fn folded(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

fn ends_part(after: Option<char>) -> bool {
    !after.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

fn end_of(text: &str, needle: &[char]) -> Option<usize> {
    let mut wanted = needle.iter().copied();
    let mut next = wanted.next();
    let mut chars = text.char_indices().peekable();
    while let Some(want) = next {
        let (at, c) = chars.next()?;
        if want == '\\' {
            if !matches!(c, '\\' | '/') {
                return None;
            }
            while chars.next_if(|(_, c)| matches!(c, '\\' | '/')).is_some() {}
        } else {
            for lower in c.to_lowercase() {
                if next != Some(lower) {
                    return None;
                }
                next = wanted.next();
            }
            if next.is_none() {
                return Some(at + c.len_utf8());
            }
            continue;
        }
        next = wanted.next();
    }
    Some(chars.peek().map_or(text.len(), |(at, _)| *at))
}

fn replace_matches(
    text: &str,
    needle: &[char],
    with: &str,
    ends: impl Fn(Option<char>) -> bool,
) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut last, mut before) = (0, None);
    for (at, c) in text.char_indices() {
        if at >= last
            && !before.is_some_and(is_word)
            && let Some(len) = end_of(&text[at..], needle)
            && ends(text[at + len..].chars().next())
        {
            out.push_str(&text[last..at]);
            out.push_str(with);
            last = at + len;
        }
        before = Some(c);
    }
    out.push_str(&text[last..]);
    out
}

fn redact_ids(line: &str) -> String {
    static RULES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r#"(?i)\b([a-z]:[\\/]+users[\\/]+)[^\\/:*?"<>|]+([\\/])"#, "${1}<USER>${2}"),
            (r#"(?i)\b([a-z]:[\\/]+users[\\/]+)[^\\/:*?"<>|\s]+"#, "${1}<USER>"),
            (r#"(^|[\s"'=(])(/home/|/Users/)[^/:"\s]+"#, "${1}${2}<USER>"),
            (r#"(?i)((?:^|[\s"'=(]|\b[a-z]:)[\\/]+(?:home|run[\\/]+media)[\\/]+)[^\\/:"<\s]+"#, "${1}<USER>"),
            (r"(?i)\b[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}\b", "<EMAIL>"),
            (r"(?i)((?:hid|usb|bthenum|bthledevice|swd|pci)[#\\][^#\\\s]+[#\\])[^#\\\s]+", "${1}<ID>"),
            (r"(?i)\b[0-9a-f]{2}(?:[:-][0-9a-f]{2}){5}\b", "<ID>"),
            (r"(?i)\bGPU-[0-9a-f]{8}-[0-9a-f-]{20,}", "<ID>"),
            (r"\b(?:192\.168|172\.(?:1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}\b", "<IP>"),
            (r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}(:\d{2,5})\b", "<IP>${1}"),
            (r"(?i)(`xbox\.id`, value: `)[^`]*", "${1}<ID>"),
            (r#"(?i)\b(serial(?:[ _-]?(?:number|no))?|gamer_?tag|xuid|machine_?guid|hwid)("?\s*[:=]\s*"?)[^\s",;}]+"#, "${1}${2}<ID>"),
        ]
        .map(|(rule, with)| (Regex::new(rule).expect("valid redaction regex"), with))
        .into()
    });
    let mut out = Cow::Borrowed(line);
    for (rule, with) in RULES.iter() {
        if let Cow::Owned(new) = rule.replace_all(&out, *with) {
            out = new.into();
        }
    }
    out.into_owned()
}

fn short_paths(line: &str) -> String {
    static PATHS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\b[a-z]:[\\/]+((?:[^\\/:*?"<>|]+[\\/]+)+)"#)
            .expect("valid short paths regex")
    });
    PATHS
        .replace_all(line, |found: &Captures| {
            let first = found[1]
                .split(['\\', '/'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let same = [
                "windows",
                "program files",
                "program files (x86)",
                "programdata",
                "users",
                "home",
                "run",
            ]
            .contains(&first.as_str());
            if same {
                found[0].to_owned()
            } else {
                "<path>\\".to_owned()
            }
        })
        .into_owned()
}

fn looks_secret(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    SECRET_WORDS.iter().any(|word| key.contains(word))
}

fn redact_secrets(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    if ["/api/webhooks/", "/webhooks/", "hooks.slack.com"]
        .iter()
        .any(|m| lower.contains(m))
    {
        return format!("{REDACTED} (line with a webhook URL removed)");
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(pos) = rest.find(['=', ':']) {
        let (head, tail) = rest.split_at(pos);
        let sep = &tail[..1];
        let after = &tail[1..];
        let key = head
            .trim_end()
            .trim_end_matches(['"', '\''])
            .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .next()
            .unwrap_or("");
        out.push_str(head);
        out.push_str(sep);
        let is_pair = !key.is_empty() && !after.starts_with("//") && !after.starts_with('\\');
        if is_pair && looks_secret(key.trim_matches('"')) {
            let trimmed = after.trim_start();
            let skipped = after.len() - trimmed.len();
            let value_len = if let Some(inner) = trimmed.strip_prefix('"') {
                inner.find('"').map_or(trimmed.len(), |end| end + 2)
            } else {
                let scheme = if trimmed.to_ascii_lowercase().starts_with("bearer ") {
                    "bearer ".len()
                } else {
                    0
                };
                scheme
                    + trimmed[scheme..]
                        .find(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '}')
                        .unwrap_or(trimmed.len() - scheme)
            };
            let candidate = &trimmed[..value_len];
            let tail_after = &trimmed[value_len..];
            // A log prefix like `Token: "api_key": "..."` or `Auth: Authorization: Bearer ...`
            // precedes a nested secret key rather than the secret value itself; let the next
            // iteration redact the nested key's value instead of eating the key name.
            let nested_key = if sep == ":" {
                if let Some(k) = candidate.strip_suffix(':') {
                    (!tail_after.trim_start().is_empty()).then_some(k)
                } else if tail_after.trim_start().starts_with([':', '=']) {
                    Some(candidate.trim_matches(['"', '\'']))
                } else {
                    None
                }
            } else {
                None
            };
            if value_len > 0 && !nested_key.is_some_and(looks_secret) {
                out.push_str(&after[..skipped]);
                out.push_str(REDACTED);
                rest = tail_after;
                continue;
            }
        }
        rest = after;
    }
    out.push_str(rest);
    redact_bearer(&out)
}

fn redact_bearer(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    match lower.find("bearer ") {
        Some(at) => {
            let start = at + "bearer ".len();
            let end = line[start..]
                .find(char::is_whitespace)
                .map_or(line.len(), |e| start + e);
            format!("{}{REDACTED}{}", &line[..start], &line[end..])
        }
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymizer_strips_user_paths_names_host_ids_and_secrets() {
        let mut anon = Anonymizer::new(Some(r"C:\Users\AliceSmith"), Some("AliceSmith"));
        anon.add_name("ALICE-RIG", "<PC>");
        anon.add_folder(r"E:\Private\GTA6Dump", "<GAME>");
        anon.short_paths = true;

        let sample = [
            r"Path: C:\Users\AliceSmith\AppData\Roaming\neat\launcher.log",
            r"JSON: C:\\Users\\AliceSmith\\Desktop\\notes.txt",
            r"Game: E:\Private\GTA6Dump\game_scarlett_master.exe",
            r"Other: D:\SecretFolder\Subdir\custom.dll",
            r"Linux: /home/bob_dev/games/test",
            r"Host: ALICE-RIG user=AliceSmith mail=alice@example.com",
            r"Device: \\?\hid#vid_054c&pid_0ce6#7&2a3b4c5d&0&0000#{4d1e55b2}",
            r"GPU: GPU-12345678-1234-5678-9abc-1234567890ab IP: 192.168.1.42",
            r"Auth: Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secret",
            r"Webhook: https://discord.com/api/webhooks/12345/abcdef",
            r#"Token: "api_key": "super-secret-value" gamertag=MySecretTag"#,
        ]
        .join("\n");

        let cleaned = anon.clean(&sample);
        for forbidden in [
            "AliceSmith",
            "ALICE-RIG",
            "Private",
            "GTA6Dump",
            "SecretFolder",
            "bob_dev",
            "alice@example.com",
            "7&2a3b4c5d&0&0000",
            "12345678-1234-5678-9abc-1234567890ab",
            "192.168.1.42",
            "eyJhbGciOiJIUzI1NiJ9",
            "discord.com/api/webhooks",
            "super-secret-value",
            "MySecretTag",
        ] {
            assert!(
                !cleaned.contains(forbidden),
                "leaked {forbidden:?} in:\n{cleaned}"
            );
        }
        assert!(cleaned.contains("<USER>"));
        assert!(cleaned.contains("<PC>"));
        assert!(cleaned.contains("<GAME>\\game_scarlett_master.exe"));
        assert!(cleaned.contains("<path>\\custom.dll"));
        assert!(cleaned.contains("<EMAIL>"));
        assert!(cleaned.contains("<IP>"));
        assert!(cleaned.contains("<REDACTED>"));
    }
}
