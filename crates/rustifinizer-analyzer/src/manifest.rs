use rustifinizer_core::{DependencyIR, JsonValue};

/// Returns true if the filename is a supported dependency/build manifest.
pub fn is_manifest_file(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    lower == "requirements.txt"
        || (lower.starts_with("requirements") && lower.ends_with(".txt"))
        || lower == "pyproject.toml"
        || lower == "package.json"
        || lower == "cmakelists.txt"
        || lower == "makefile"
        || lower == "gnumakefile"
        || lower == "go.mod"
}

/// Parse dependencies from a recognized manifest file.
pub fn parse_manifest(file_name: &str, relative_path: &str, content: &str) -> Vec<DependencyIR> {
    let lower = file_name.to_ascii_lowercase();
    if lower == "requirements.txt" || (lower.starts_with("requirements") && lower.ends_with(".txt"))
    {
        parse_requirements_txt(relative_path, content)
    } else if lower == "pyproject.toml" {
        parse_pyproject_toml(relative_path, content)
    } else if lower == "package.json" {
        parse_package_json(relative_path, content)
    } else if lower == "cmakelists.txt" {
        parse_cmake(relative_path, content)
    } else if lower == "makefile" || lower == "gnumakefile" {
        parse_makefile(relative_path, content)
    } else if lower == "go.mod" {
        parse_go_mod(relative_path, content)
    } else {
        Vec::new()
    }
}

fn parse_requirements_txt(manifest: &str, content: &str) -> Vec<DependencyIR> {
    let mut deps = Vec::new();
    for raw_line in content.lines() {
        let line = strip_hash_comment(raw_line).trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        if let Some((name, version)) = parse_pep508_spec(line) {
            deps.push(DependencyIR {
                name,
                version,
                ecosystem: "pypi".to_string(),
                source_manifest: manifest.to_string(),
            });
        }
    }
    deps
}

fn parse_pyproject_toml(manifest: &str, content: &str) -> Vec<DependencyIR> {
    let mut deps = Vec::new();
    let mut section = String::new();
    let mut in_dep_array = false;

    for raw_line in content.lines() {
        let line = strip_hash_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') && !in_dep_array {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }

        // Handle PEP 621 `[project]` dependencies = [...] and `[project.optional-dependencies]`
        if section == "project" || section == "project.optional-dependencies" {
            if in_dep_array {
                extract_quoted_pep508_items(line, manifest, &mut deps);
                if line.contains(']') {
                    in_dep_array = false;
                }
                continue;
            }
            if let Some((lhs, rhs)) = line.split_once('=') {
                let key = lhs.trim();
                let val = rhs.trim();
                let is_dep_key =
                    (section == "project" && key == "dependencies") || section == "project.optional-dependencies";
                if is_dep_key && val.starts_with('[') {
                    extract_quoted_pep508_items(val, manifest, &mut deps);
                    if !val.contains(']') {
                        in_dep_array = true;
                    }
                }
            }
        } else if section == "tool.poetry.dependencies"
            || section == "tool.poetry.dev-dependencies"
            || section.starts_with("tool.poetry.group.") && section.ends_with(".dependencies")
        {
            if let Some((lhs, rhs)) = line.split_once('=') {
                let name = lhs.trim().trim_matches('"').trim_matches('\'');
                if name.is_empty() || name.eq_ignore_ascii_case("python") {
                    continue;
                }
                let val = rhs.trim();
                let version = if val.starts_with('"') || val.starts_with('\'') {
                    Some(val.trim_matches('"').trim_matches('\'').to_string())
                } else if let Some(idx) = val.find("version") {
                    extract_first_quoted(&val[idx..])
                } else {
                    None
                };
                deps.push(DependencyIR {
                    name: name.to_string(),
                    version,
                    ecosystem: "pypi".to_string(),
                    source_manifest: manifest.to_string(),
                });
            }
        }
    }

    deps
}

fn extract_quoted_pep508_items(line: &str, manifest: &str, out: &mut Vec<DependencyIR>) {
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let mut item = String::new();
            for c in chars.by_ref() {
                if c == quote {
                    break;
                }
                item.push(c);
            }
            if let Some((name, version)) = parse_pep508_spec(item.trim()) {
                out.push(DependencyIR {
                    name,
                    version,
                    ecosystem: "pypi".to_string(),
                    source_manifest: manifest.to_string(),
                });
            }
        }
    }
}

fn parse_pep508_spec(spec: &str) -> Option<(String, Option<String>)> {
    // Strip environment markers after ';'
    let core = spec.split(';').next()?.trim();
    if core.is_empty() {
        return None;
    }

    // Find first version operator
    let ops = ["==", ">=", "<=", "~=", "!=", ">", "<", "@"];
    let mut split_idx: Option<usize> = None;
    for op in ops {
        if let Some(idx) = core.find(op) {
            split_idx = Some(match split_idx {
                Some(prev) => prev.min(idx),
                None => idx,
            });
        }
    }

    let (raw_name, version) = match split_idx {
        Some(idx) => {
            let n = core[..idx].trim();
            let v = core[idx..].trim();
            (n, if v.is_empty() { None } else { Some(v.to_string()) })
        }
        None => (core, None),
    };

    // Strip extras like `uvicorn[standard]`
    let clean_name = raw_name.split('[').next()?.trim();
    if clean_name.is_empty() {
        return None;
    }
    Some((clean_name.to_string(), version))
}

fn parse_package_json(manifest: &str, content: &str) -> Vec<DependencyIR> {
    let mut deps = Vec::new();
    let Ok(json) = JsonValue::parse(content) else {
        return deps;
    };

    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(JsonValue::Object(map)) = json.get(section) {
            for (name, val) in map {
                let version = val.as_str().map(|s| s.to_string());
                deps.push(DependencyIR {
                    name: name.clone(),
                    version,
                    ecosystem: "npm".to_string(),
                    source_manifest: manifest.to_string(),
                });
            }
        }
    }
    deps
}

fn parse_cmake(manifest: &str, content: &str) -> Vec<DependencyIR> {
    let mut deps = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    for raw_line in content.lines() {
        let line = strip_hash_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();

        if let Some(args) = extract_cmake_call(&lower, line, "find_package") {
            let tokens: Vec<&str> = args.split_whitespace().collect();
            if let Some(&pkg) = tokens.first() {
                let pkg_clean = pkg.trim_matches('"');
                if !pkg_clean.is_empty() && seen.insert(pkg_clean.to_ascii_lowercase()) {
                    let version = tokens
                        .get(1)
                        .copied()
                        .filter(|t| t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
                        .map(|s| s.to_string());
                    deps.push(DependencyIR {
                        name: pkg_clean.to_string(),
                        version,
                        ecosystem: "cmake".to_string(),
                        source_manifest: manifest.to_string(),
                    });
                }
            }
        } else if let Some(args) = extract_cmake_call(&lower, line, "fetchcontent_declare") {
            if let Some(pkg) = args.split_whitespace().next() {
                let pkg_clean = pkg.trim_matches('"');
                if !pkg_clean.is_empty() && seen.insert(pkg_clean.to_ascii_lowercase()) {
                    deps.push(DependencyIR {
                        name: pkg_clean.to_string(),
                        version: None,
                        ecosystem: "cmake".to_string(),
                        source_manifest: manifest.to_string(),
                    });
                }
            }
        } else if let Some(args) = extract_cmake_call(&lower, line, "pkg_check_modules") {
            let tokens: Vec<&str> = args.split_whitespace().collect();
            // Skip first token (prefix) and CMake keywords
            for &tok in tokens.iter().skip(1) {
                let upper = tok.to_ascii_uppercase();
                if matches!(
                    upper.as_str(),
                    "REQUIRED" | "QUIET" | "NO_CMAKE_PATH" | "NO_CMAKE_ENVIRONMENT_PATH" | "IMPORTED_TARGET" | "GLOBAL"
                ) {
                    continue;
                }
                let clean = tok.trim_matches('"');
                if let Some((name, ver)) = parse_pep508_spec(clean) {
                    if seen.insert(name.to_ascii_lowercase()) {
                        deps.push(DependencyIR {
                            name,
                            version: ver,
                            ecosystem: "cmake".to_string(),
                            source_manifest: manifest.to_string(),
                        });
                    }
                }
            }
        }
    }

    deps
}

fn extract_cmake_call<'a>(lower: &str, original: &'a str, fn_name: &str) -> Option<&'a str> {
    let start = lower.find(fn_name)?;
    let after_name = &original[start + fn_name.len()..];
    let trimmed = after_name.trim_start();
    if !trimmed.starts_with('(') {
        return None;
    }
    let inner = &trimmed[1..];
    let end = inner.find(')').unwrap_or(inner.len());
    Some(inner[..end].trim())
}

fn parse_makefile(manifest: &str, content: &str) -> Vec<DependencyIR> {
    let mut deps = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    for raw_line in content.lines() {
        let line = strip_hash_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        for token in line.split_whitespace() {
            if let Some(lib) = token.strip_prefix("-l") {
                let lib_clean = lib.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-' && c != '+');
                if !lib_clean.is_empty() && seen.insert(lib_clean.to_string()) {
                    deps.push(DependencyIR {
                        name: lib_clean.to_string(),
                        version: None,
                        ecosystem: "make".to_string(),
                        source_manifest: manifest.to_string(),
                    });
                }
            }
        }
    }

    deps
}

fn parse_go_mod(manifest: &str, content: &str) -> Vec<DependencyIR> {
    let mut deps = Vec::new();
    let mut in_require_block = false;

    for raw_line in content.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        if in_require_block {
            if line == ")" || line.starts_with(')') {
                in_require_block = false;
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                deps.push(DependencyIR {
                    name: parts[0].to_string(),
                    version: Some(parts[1].to_string()),
                    ecosystem: "go".to_string(),
                    source_manifest: manifest.to_string(),
                });
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("require") {
            let rest = rest.trim();
            if rest.starts_with('(') {
                in_require_block = true;
            } else {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2 {
                    deps.push(DependencyIR {
                        name: parts[0].to_string(),
                        version: Some(parts[1].to_string()),
                        ecosystem: "go".to_string(),
                        source_manifest: manifest.to_string(),
                    });
                }
            }
        }
    }

    deps
}

fn strip_hash_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    for (i, ch) in line.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => return &line[..i],
            _ => {}
        }
    }
    line
}

fn extract_first_quoted(s: &str) -> Option<String> {
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let mut out = String::new();
            for c in chars.by_ref() {
                if c == quote {
                    return Some(out);
                }
                out.push(c);
            }
        }
    }
    None
}
