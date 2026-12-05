//! Keeps the design docs honest (TODO: "Move the docs check into the repo").
//!
//! Checks, over `docs/` and `spec.txt`:
//! 1. Every domain doc listed in `docs/domains/README.md` exists and has the 11 headings of
//!    `_template.md`, in order.
//! 2. Every relative Markdown link in `docs/` resolves to a file.
//! 3. Every shared-kit id used in the domain docs (K1 to K15) is defined in `shared-kit.md`.
//! 4. Every framework ask id used in `docs/` is a row in spec section 10.
//!
//! Runs under `cargo test`, so CI checks it on every push.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// All `.md` files under `dir`, recursively.
fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
    {
        let path = entry.unwrap().path();
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

/// The ids of a token like `K12` or `A7`: a capital letter then digits, on a word boundary.
fn ids_with_prefix(text: &str, prefix: char) -> Vec<u32> {
    let bytes = text.as_bytes();
    let mut ids = Vec::new();
    for (i, &b) in bytes.iter().enumerate() {
        let boundary_before = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if b as char == prefix && boundary_before {
            let digits: String = text[i + 1..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            let after_ok = text[i + 1 + digits.len()..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric());
            if !digits.is_empty() && after_ok {
                ids.push(digits.parse().unwrap());
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Domain doc file names listed in the README table, for example `gl.md`.
fn listed_domain_docs(readme: &str) -> Vec<String> {
    readme
        .lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| {
            let start = l.find("](")? + 2;
            let end = l[start..].find(')')? + start;
            let target = &l[start..end];
            target.ends_with(".md").then(|| target.to_string())
        })
        .filter(|t| !t.contains('/') && t != "shared-kit.md" && t != "rates.md")
        .collect()
}

#[test]
fn domain_docs_have_the_template_headings_in_order() {
    let domains = root().join("docs/domains");
    let template_headings: Vec<String> = read(&domains.join("_template.md"))
        .lines()
        .filter(|l| l.starts_with("## "))
        .map(str::to_string)
        .collect();
    assert_eq!(
        template_headings.len(),
        11,
        "template must define 11 sections"
    );

    let listed = listed_domain_docs(&read(&domains.join("README.md")));
    assert_eq!(listed.len(), 25, "README table must list 25 domain docs");

    let mut problems = Vec::new();
    for name in &listed {
        let path = domains.join(name);
        if !path.exists() {
            problems.push(format!("{name}: listed in README but missing"));
            continue;
        }
        // A status tag such as "(PROPOSED, A11)" may trail a heading; the section name must match.
        let headings: Vec<String> = read(&path)
            .lines()
            .filter(|l| l.starts_with("## "))
            .map(|l| l.split(" (").next().unwrap().to_string())
            .collect();
        if headings != template_headings {
            problems.push(format!("{name}: headings do not match _template.md"));
        }
    }
    assert!(
        problems.is_empty(),
        "domain doc problems:\n{}",
        problems.join("\n")
    );
}

#[test]
fn relative_markdown_links_resolve() {
    let docs = root().join("docs");
    let mut files = Vec::new();
    markdown_files(&docs, &mut files);

    let mut broken = Vec::new();
    for file in &files {
        let text = read(file);
        let mut rest = text.as_str();
        while let Some(start) = rest.find("](") {
            rest = &rest[start + 2..];
            let Some(end) = rest.find(')') else { break };
            let target = &rest[..end];
            rest = &rest[end..];
            if target.is_empty()
                || target.contains("://")
                || target.starts_with('#')
                || target.starts_with("mailto:")
            {
                continue;
            }
            let path_part = target.split('#').next().unwrap();
            let resolved = file.parent().unwrap().join(path_part);
            if !resolved.exists() {
                broken.push(format!(
                    "{}: ({target})",
                    file.strip_prefix(root()).unwrap().display()
                ));
            }
        }
    }
    assert!(broken.is_empty(), "broken links:\n{}", broken.join("\n"));
}

#[test]
fn shared_kit_ids_used_by_domain_docs_are_defined() {
    let domains = root().join("docs/domains");
    let defined = ids_with_prefix(&read(&domains.join("shared-kit.md")), 'K');
    assert!(!defined.is_empty(), "shared-kit.md defines no K ids");

    let mut undefined = Vec::new();
    let mut files = Vec::new();
    markdown_files(&domains, &mut files);
    for file in files
        .iter()
        .filter(|f| f.file_name().unwrap() != "shared-kit.md")
    {
        for id in ids_with_prefix(&read(file), 'K') {
            if !defined.contains(&id) {
                undefined.push(format!(
                    "K{id} in {}",
                    file.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    assert!(
        undefined.is_empty(),
        "undefined kit ids:\n{}",
        undefined.join("\n")
    );
}

#[test]
fn framework_asks_used_in_docs_are_in_the_spec_table() {
    let spec = read(&root().join("spec.txt"));
    let section: String = spec
        .split("## 10. Asks of the framework")
        .nth(1)
        .expect("spec section 10 present")
        .split("## 11.")
        .next()
        .unwrap()
        .to_string();

    // Table rows look like `| A1 |`, `| A11 to A29 |`. Collect every id a row names.
    let mut known: Vec<u32> = Vec::new();
    for line in section.lines().filter(|l| l.starts_with("| A")) {
        let first_cell = line.split('|').nth(1).unwrap();
        let ids = ids_with_prefix(first_cell, 'A');
        if first_cell.contains(" to ") {
            let (lo, hi) = (ids[0], ids[1]);
            known.extend(lo..=hi);
        } else {
            known.extend(ids);
        }
    }
    assert!(!known.is_empty(), "spec section 10 table has no ask rows");

    let mut files = Vec::new();
    markdown_files(&root().join("docs"), &mut files);
    let mut unknown = Vec::new();
    for file in &files {
        for id in ids_with_prefix(&read(file), 'A') {
            if !known.contains(&id) {
                unknown.push(format!(
                    "A{id} in {}",
                    file.strip_prefix(root()).unwrap().display()
                ));
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "asks not in spec section 10:\n{}",
        unknown.join("\n")
    );
}
