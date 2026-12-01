use regex::RegexBuilder;
use std::collections::HashMap;
use std::path::PathBuf;

pub const REPLACEMENTS_FILE: &str = "replacements.txt";

pub fn replacements_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|dir| dir.join(REPLACEMENTS_FILE))
}

fn parse_replacements(content: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let (from, to) = line.split_once('=')?;
            let from = from.trim();
            if from.is_empty() {
                return None;
            }
            Some((from.to_string(), to.trim().to_string()))
        })
        .collect();
    pairs.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
    pairs
}

pub fn apply_replacements_from(text: &str, content: &str) -> String {
    let pairs = parse_replacements(content);
    if pairs.is_empty() {
        return text.to_string();
    }
    let mut targets: HashMap<String, String> = HashMap::new();
    for (from, to) in &pairs {
        targets.entry(from.to_lowercase()).or_insert_with(|| to.clone());
    }
    let alternation = pairs
        .iter()
        .map(|(from, _)| regex::escape(from))
        .collect::<Vec<_>>()
        .join("|");
    let pattern = format!(r"(^|[^\w])({})($|[^\w])", alternation);
    let re = match RegexBuilder::new(&pattern).case_insensitive(true).build() {
        Ok(re) => re,
        Err(e) => {
            log::warn!("replacements: invalid pattern, skipped: {}", e);
            return text.to_string();
        }
    };

    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while pos <= text.len() {
        let Some(caps) = re.captures_at(text, pos) else {
            break;
        };
        let word = caps.get(2).unwrap();
        let tail = caps.get(3).unwrap();
        out.push_str(&text[pos..word.start()]);
        match targets.get(&word.as_str().to_lowercase()) {
            Some(to) => out.push_str(to),
            None => out.push_str(word.as_str()),
        }
        pos = tail.start();
        if word.end() == pos && tail.is_empty() && pos == text.len() {
            break;
        }
    }
    if pos < text.len() {
        out.push_str(&text[pos..]);
    }
    out
}

pub fn apply_replacements(text: &str) -> String {
    let Some(path) = replacements_path() else {
        return text.to_string();
    };
    match std::fs::read_to_string(&path) {
        Ok(content) => {
            let replaced = apply_replacements_from(text, &content);
            if replaced != text {
                log::debug!("replacements: applied rules from {}", path.display());
            }
            replaced
        }
        Err(_) => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "# comment\nZabex = Zabbix\nзабикс = Zabbix\nGeatlab=GitLab\nна новых хоста = на новых хостах\nempty =\n";

    #[test]
    fn replaces_latin_and_cyrillic_whole_words() {
        assert_eq!(
            apply_replacements_from("Глянь в Zabex и забикс, потом Geatlab.", RULES),
            "Глянь в Zabbix и Zabbix, потом GitLab."
        );
    }

    #[test]
    fn case_insensitive_and_word_bounded() {
        assert_eq!(apply_replacements_from("ZABEX zabexx Забикс", RULES), "Zabbix zabexx Zabbix");
    }

    #[test]
    fn adjacent_matches_and_phrases() {
        assert_eq!(apply_replacements_from("Zabex Zabex", RULES), "Zabbix Zabbix");
        assert_eq!(
            apply_replacements_from("не применяется на новых хоста.", RULES),
            "не применяется на новых хостах."
        );
    }

    #[test]
    fn empty_target_deletes_word_and_no_rules_is_noop() {
        assert_eq!(apply_replacements_from("a empty b", RULES), "a  b");
        assert_eq!(apply_replacements_from("Zabex", "# nothing\n"), "Zabex");
    }
}
