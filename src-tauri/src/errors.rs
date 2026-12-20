use crate::models::NixError;
use regex::Regex;
use std::path::Path;

pub fn parse_nix_errors(output: &str, default_phase: &str) -> Vec<NixError> {
    let mut errors = Vec::new();

    // Pattern: at /path/to/file.nix:12:5:
    let loc_re = Regex::new(r"at\s+([^\s:]+\.nix):(\d+):(\d+):?").unwrap();
    // Pattern: error: <message>
    let err_re = Regex::new(r"(?m)^error:\s*(.+)$").unwrap();

    let mut last_msg = String::new();
    for cap in err_re.captures_iter(output) {
        last_msg = cap[1].trim().to_string();
        if last_msg.contains("syntax error") {
            // Try to find location near it
            if let Some(loc) = loc_re.captures(output) {
                let file = loc[1].to_string();
                let line = loc[2].parse::<usize>().unwrap_or(1);
                let item = Path::new(&file)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| file.clone());
                errors.push(NixError {
                    item,
                    file,
                    phase: "Syntax".to_string(),
                    message: last_msg.clone(),
                    line,
                });
            }
        }
    }

    for cap in loc_re.captures_iter(output) {
        let file = cap[1].to_string();
        let line = cap[2].parse::<usize>().unwrap_or(1);
        let item = Path::new(&file)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| file.clone());

        // Avoid duplicate if already added as syntax
        if errors.iter().any(|e| e.file == file && e.line == line) {
            continue;
        }

        let msg = if last_msg.is_empty() {
            "Nix evaluation/build error".to_string()
        } else {
            last_msg.clone()
        };

        errors.push(NixError {
            item,
            file,
            phase: default_phase.to_string(),
            message: msg,
            line,
        });
    }

    if errors.is_empty() && !last_msg.is_empty() {
        errors.push(NixError {
            item: "flake.nix".to_string(),
            file: "flake.nix".to_string(),
            phase: default_phase.to_string(),
            message: last_msg,
            line: 1,
        });
    }

    errors
}
