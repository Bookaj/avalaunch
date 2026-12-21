use rnix::SyntaxKind;

/// Appends package attribute names into the first matching `<attr_name> = [ ... ];` or
/// `<attr_name> = with pkgs; [ ... ];` list using rnix 0.12 CST, preserving all comments.
/// Returns `Ok((updated, added_count))` or `Err(...)` if no matching array exists.
pub fn append_packages_to_array(
    source: &str,
    attr_name: &str, // e.g. "home.packages" or "environment.systemPackages"
    packages: &[String],
) -> Result<(String, usize), String> {
    if packages.is_empty() {
        return Ok((source.to_string(), 0));
    }

    let parse = rnix::Root::parse(source);
    let root = parse.syntax();

    // Find the attrpath_value node matching `attr_name`
    let target_node = root
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::NODE_ATTRPATH_VALUE)
        .find(|n| {
            n.children()
                .find(|c| c.kind() == SyntaxKind::NODE_ATTRPATH)
                .map(|ap| ap.text().to_string().trim() == attr_name)
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("Attribute '{}' not found in module", attr_name))?;

    // Locate the NODE_LIST inside that binding (supports `with pkgs; [ ... ]`)
    let list_node = target_node
        .descendants()
        .find(|n| n.kind() == SyntaxKind::NODE_LIST)
        .ok_or_else(|| format!("Attribute '{}' is not a list", attr_name))?;

    let list_text = list_node.text().to_string();
    let uses_with_pkgs = target_node.text().to_string().contains("with pkgs;");

    let mut to_add: Vec<String> = Vec::new();
    for pkg in packages {
        let clean = pkg.trim();
        if clean.is_empty() {
            continue;
        }
        let token = if uses_with_pkgs {
            clean.to_string()
        } else {
            format!("pkgs.{}", clean)
        };
        if !list_text.contains(clean) && !to_add.iter().any(|x| x == &token) {
            to_add.push(token);
        }
    }

    if to_add.is_empty() {
        return Ok((source.to_string(), 0));
    }

    let close_bracket = list_node
        .descendants_with_tokens()
        .filter_map(|el| el.into_token())
        .filter(|tok| tok.kind() == SyntaxKind::TOKEN_R_BRACK)
        .last()
        .ok_or_else(|| format!("Could not find closing ']' for '{}'", attr_name))?;

    let insert_at: usize = close_bracket.text_range().start().into();
    let mut insertion = String::new();
    let before = &source[..insert_at];
    let multiline = list_text.contains('\n');
    if multiline {
        if !before.ends_with('\n') {
            insertion.push('\n');
        }
        for p in &to_add {
            insertion.push_str(&format!("    {}\n", p));
        }
        insertion.push_str("  ");
    } else {
        if !before.ends_with(' ') && !before.ends_with('[') {
            insertion.push(' ');
        }
        insertion.push_str(&to_add.join(" "));
        insertion.push(' ');
    }

    let mut out = String::with_capacity(source.len() + insertion.len());
    out.push_str(&source[..insert_at]);
    out.push_str(&insertion);
    out.push_str(&source[insert_at..]);
    Ok((out, to_add.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_packages_preserving_comments() {
        let src = "# header comment\n{ pkgs, ... }:\n{\n  home.packages = with pkgs; [\n    # existing tool\n    git\n  ];\n}\n";
        let (updated, added) = append_packages_to_array(
            src,
            "home.packages",
            &["git".to_string(), "ripgrep".to_string(), "fd".to_string()],
        )
        .expect("append should succeed");
        assert_eq!(added, 2);
        assert!(updated.contains("# header comment"));
        assert!(updated.contains("# existing tool"));
        assert!(updated.contains("ripgrep"));
        assert!(updated.contains("fd"));
    }
}
