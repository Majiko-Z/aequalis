//! Pure rule logic: matching and validation. No Win32, no database.

use aequalis_ipc::{Rule, RuleDraft};

/// Case-insensitive glob with `*` (any run) and `?` (one character).
pub fn wildcard_match(pattern: &str, value: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let value: Vec<char> = value.to_lowercase().chars().collect();

    let (mut p, mut v) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;

    while v < value.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == value[v]) {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, v));
            p += 1;
        } else if let Some((star_p, star_v)) = star {
            p = star_p + 1;
            v = star_v + 1;
            star = Some((star_p, star_v + 1));
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

pub fn rule_matches_full(
    rule: &Rule,
    name: &str,
    image: Option<&str>,
    command_line: Option<&str>,
    publisher: Option<&str>,
) -> bool {
    let value = match rule.match_kind.as_str() {
        "path" => match image {
            Some(path) => path,
            None => return false,
        },
        "command" => match command_line {
            Some(value) => value,
            None => return false,
        },
        "publisher" => match publisher {
            Some(value) => value,
            None => return false,
        },
        _ => name,
    };
    wildcard_match(&rule.match_pattern, value)
}

pub fn rule_matches(rule: &Rule, name: &str, image: Option<&str>) -> bool {
    rule_matches_full(rule, name, image, None, None)
}

/// Validate a draft and convert it into a persistable rule.
pub fn draft_to_rule(draft: &RuleDraft, id: String, created_at: u64) -> Result<Rule, String> {
    if draft.name.trim().is_empty() {
        return Err("规则名不能为空".to_string());
    }
    let pattern = draft.match_pattern.trim();
    if pattern.is_empty() {
        return Err("匹配模式不能为空".to_string());
    }
    if !["name", "path", "command", "publisher"].contains(&draft.match_kind.as_str()) {
        return Err("匹配方式必须是 name/path/command/publisher".to_string());
    }
    if draft.priority.is_none()
        && draft.affinity.is_none()
        && !draft.keep_running
        && draft.watchdog_cpu.is_none()
        && draft.cpu_limit.is_none()
        && draft.max_instances.is_none()
        && draft.efficiency_mode.is_none()
        && draft.io_priority.is_none()
        && draft.memory_priority.is_none()
        && draft.cpu_sets.is_none()
        && draft.gpu_priority.is_none()
    {
        return Err(
            "至少需要一个动作（优先级/亲和性/实例上限/Watchdog/保活/CPU 上限/调度维度）"
                .to_string(),
        );
    }
    if let Some(level) = &draft.io_priority {
        if !["veryLow", "low", "normal", "high", "critical"].contains(&level.as_str()) {
            return Err("I/O 优先级必须是 veryLow/low/normal/high/critical".to_string());
        }
    }
    if let Some(level) = &draft.memory_priority {
        if !["veryLow", "low", "medium", "belowNormal", "normal"].contains(&level.as_str()) {
            return Err("内存优先级必须是 veryLow/low/medium/belowNormal/normal".to_string());
        }
    }
    if let Some(ids) = &draft.cpu_sets {
        if ids.is_empty() || ids.len() > 256 {
            return Err("CPU Sets 需要 1–256 个 CPU Set ID".to_string());
        }
    }
    if let Some(level) = &draft.gpu_priority {
        if !["idle", "belowNormal", "normal", "aboveNormal", "high"].contains(&level.as_str()) {
            return Err("GPU 优先级必须是 idle/belowNormal/normal/aboveNormal/high".to_string());
        }
    }
    if let Some(priority) = &draft.priority {
        let allowed = [
            "idle",
            "belowNormal",
            "normal",
            "aboveNormal",
            "high",
            "realtime",
        ];
        if !allowed.contains(&priority.as_str()) {
            return Err(format!("未知优先级 {priority}"));
        }
    }
    if let Some(mask) = draft.affinity {
        if mask == 0 {
            return Err("亲和性掩码不能为空".to_string());
        }
    }
    if !["any", "ac", "battery"].contains(&draft.power_source.as_str()) {
        return Err("电源条件必须是 any/ac/battery".to_string());
    }
    if let Some(max) = draft.max_instances {
        if max == 0 {
            return Err("实例上限必须大于 0".to_string());
        }
    }
    if let Some(cpu) = draft.watchdog_cpu {
        if !(1.0..=100.0).contains(&cpu) {
            return Err("Watchdog CPU 阈值必须在 1–100 之间".to_string());
        }
    }
    if !["none", "lower", "terminate", "notify"].contains(&draft.watchdog_action.as_str()) {
        return Err("Watchdog 动作必须是 none/lower/terminate/notify".to_string());
    }
    if let Some(percent) = draft.cpu_limit {
        if !(1..=100).contains(&percent) {
            return Err("CPU 上限必须在 1–100 之间".to_string());
        }
    }

    Ok(Rule {
        id,
        name: draft.name.trim().to_string(),
        enabled: draft.enabled,
        match_kind: draft.match_kind.clone(),
        match_pattern: pattern.to_string(),
        priority: draft.priority.clone(),
        affinity: draft.affinity.map(|mask| format!("0x{mask:X}")),
        foreground_only: draft.foreground_only,
        power_source: draft.power_source.clone(),
        max_instances: draft.max_instances,
        keep_running: draft.keep_running,
        watchdog_cpu: draft.watchdog_cpu,
        watchdog_secs: draft.watchdog_secs.max(1),
        watchdog_action: draft.watchdog_action.clone(),
        cpu_limit: draft.cpu_limit,
        efficiency_mode: draft.efficiency_mode,
        io_priority: draft.io_priority.clone(),
        memory_priority: draft.memory_priority.clone(),
        cpu_sets: draft.cpu_sets.clone(),
        gpu_priority: draft.gpu_priority.clone(),
        created_at,
        hit_count: 0,
        last_hit_ms: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: &str, pattern: &str) -> Rule {
        Rule {
            id: "r".into(),
            name: "r".into(),
            enabled: true,
            match_kind: kind.into(),
            match_pattern: pattern.into(),
            priority: Some("high".into()),
            affinity: None,
            foreground_only: false,
            power_source: "any".into(),
            max_instances: None,
            keep_running: false,
            watchdog_cpu: None,
            watchdog_secs: 10,
            watchdog_action: "none".into(),
            cpu_limit: None,
            efficiency_mode: None,
            io_priority: None,
            memory_priority: None,
            cpu_sets: None,
            gpu_priority: None,
            created_at: 0,
            hit_count: 0,
            last_hit_ms: None,
        }
    }

    #[test]
    fn wildcard_basics() {
        assert!(wildcard_match("chrome.exe", "CHROME.EXE"));
        assert!(wildcard_match("*.exe", "game.exe"));
        assert!(wildcard_match("*game*", "my-game-launcher.exe"));
        assert!(wildcard_match("game?.exe", "game1.exe"));
        assert!(!wildcard_match("game?.exe", "game10.exe"));
        assert!(!wildcard_match("chrome.exe", "chrome2.exe"));
        assert!(wildcard_match("*", "anything"));
    }

    #[test]
    fn matches_name_and_path() {
        let by_name = rule("name", "game*.exe");
        assert!(rule_matches(
            &by_name,
            "GameClient.exe",
            Some("D:\\Games\\GameClient.exe")
        ));
        assert!(!rule_matches(
            &by_name,
            "launcher.exe",
            Some("D:\\Games\\launcher.exe")
        ));

        let by_path = rule("path", "d:\\games\\*");
        assert!(rule_matches(
            &by_path,
            "anything.exe",
            Some("D:\\Games\\a\\b.exe")
        ));
        assert!(!rule_matches(
            &by_path,
            "anything.exe",
            Some("C:\\Games\\a.exe")
        ));
        assert!(!rule_matches(&by_path, "anything.exe", None));
    }

    #[test]
    fn draft_validation() {
        let base = RuleDraft {
            id: None,
            name: "x".into(),
            enabled: true,
            match_kind: "name".into(),
            match_pattern: "x.exe".into(),
            priority: Some("high".into()),
            affinity: None,
            foreground_only: false,
            power_source: "any".into(),
            max_instances: None,
            keep_running: false,
            watchdog_cpu: None,
            watchdog_secs: 10,
            watchdog_action: "none".into(),
            cpu_limit: None,
            efficiency_mode: None,
            io_priority: None,
            memory_priority: None,
            cpu_sets: None,
            gpu_priority: None,
        };
        assert!(draft_to_rule(&base, "id".into(), 1).is_ok());

        let mut bad = base.clone();
        bad.priority = None;
        assert!(draft_to_rule(&bad, "id".into(), 1).is_err());

        let mut bad = base.clone();
        bad.priority = Some("urgent".into());
        assert!(draft_to_rule(&bad, "id".into(), 1).is_err());
    }
}
