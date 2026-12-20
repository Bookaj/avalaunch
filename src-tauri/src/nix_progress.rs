use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuildProgressPayload {
    pub phase: String, // "evaluating" | "downloading" | "building" | "activating" | "done" | "failed"
    pub done: u64,
    pub expected: u64,
    pub running: u64,
    pub current_item: String,
}

#[derive(Debug, Default)]
pub struct NixProgressParser {
    pub phase: String,
    pub done: u64,
    pub expected: u64,
    pub running: u64,
    pub current_item: String,
}

impl NixProgressParser {
    pub fn new() -> Self {
        Self {
            phase: "evaluating".to_string(),
            done: 0,
            expected: 0,
            running: 0,
            current_item: "Evaluating flake...".to_string(),
        }
    }

    pub fn feed_line_with_log(&mut self, line: &str) -> Option<(BuildProgressPayload, Option<String>)> {
        let trimmed = line.trim();
        let idx = trimmed.find("@nix ")?;
        let json_str = &trimmed[idx + "@nix ".len()..];
        let val: serde_json::Value = serde_json::from_str(json_str).ok()?;
        let action = val.get("action").and_then(|v| v.as_str())?;
        let mut clean_log: Option<String> = None;

        match action {
            "setExpected" => {
                if let Some(exp) = val.get("expected").and_then(|v| v.as_u64()) {
                    self.expected = self.expected.max(exp);
                }
            }
            "start" => {
                self.running += 1;
                if let Some(text) = val.get("text").and_then(|v| v.as_str()) {
                    if text.contains("copying path") || text.contains("downloading") {
                        self.phase = "downloading".to_string();
                    } else if text.contains("building") {
                        self.phase = "building".to_string();
                    }
                    if let Some(short) = extract_store_name(text) {
                        self.current_item = short.clone();
                        let count_prefix = if self.expected > 0 {
                            format!("[{}/{}] ", self.done, self.expected)
                        } else {
                            String::new()
                        };
                        let verb = if self.phase == "downloading" {
                            "Downloading"
                        } else if self.phase == "building" {
                            "Building"
                        } else {
                            "Starting"
                        };
                        clean_log = Some(format!("{}{} {}...", count_prefix, verb, short));
                    } else if !text.trim().is_empty() {
                        clean_log = Some(text.trim().to_string());
                    }
                }
            }
            "stop" => {
                self.running = self.running.saturating_sub(1);
                self.done += 1;
            }
            "result" => {
                if val.get("type").and_then(|v| v.as_u64()) == Some(105) {
                    if let Some(fields) = val.get("fields").and_then(|v| v.as_array()) {
                        if let Some(d) = fields.first().and_then(|v| v.as_u64()) {
                            self.done = d;
                        }
                        if let Some(e) = fields.get(1).and_then(|v| v.as_u64()) {
                            self.expected = e;
                        }
                        if let Some(r) = fields.get(2).and_then(|v| v.as_u64()) {
                            self.running = r;
                        }
                    }
                }
            }
            _ => {}
        }

        Some((self.snapshot(), clean_log))
    }

    pub fn feed_line(&mut self, line: &str) -> Option<BuildProgressPayload> {
        self.feed_line_with_log(line).map(|(p, _)| p)
    }

    pub fn snapshot(&self) -> BuildProgressPayload {
        BuildProgressPayload {
            phase: self.phase.clone(),
            done: self.done,
            expected: self.expected,
            running: self.running,
            current_item: self.current_item.clone(),
        }
    }
}

fn extract_store_name(text: &str) -> Option<String> {
    let idx = text.find("/nix/store/")?;
    let after = &text[idx + "/nix/store/".len()..];
    // Strip 32-char nix hash + '-'
    let name_part = if after.len() > 33 && after.as_bytes()[32] == b'-' {
        &after[33..]
    } else {
        after
    };
    let clean = name_part
        .split(['\'', '"', ' ', '\n'])
        .next()
        .unwrap_or(name_part)
        .trim_end_matches(".drv");
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nix_internal_json_events() {
        let mut parser = NixProgressParser::new();

        let p1 = parser
            .feed_line(r#"@nix {"action":"setExpected","expected":12,"type":104}"#)
            .unwrap();
        assert_eq!(p1.expected, 12);

        let p2 = parser
            .feed_line(r#"@nix {"action":"start","id":1,"text":"building '/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-lxqt-panel-2.0.0.drv'","type":105}"#)
            .unwrap();
        assert_eq!(p2.phase, "building");
        assert_eq!(p2.current_item, "lxqt-panel-2.0.0");
        assert_eq!(p2.running, 1);

        let p3 = parser
            .feed_line(r#"@nix {"action":"result","fields":[5,12,2,0],"id":1,"type":105}"#)
            .unwrap();
        assert_eq!(p3.done, 5);
        assert_eq!(p3.expected, 12);
        assert_eq!(p3.running, 2);

        let p4 = parser
            .feed_line(r#"@nix {"action":"stop","id":1}"#)
            .unwrap();
        assert_eq!(p4.done, 6);
        assert_eq!(p4.running, 1);
    }
}
