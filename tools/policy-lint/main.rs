//! policy-lint — the project lint gate for Lectern.
//!
//! Every rule here encodes a decision from AGENTS.md and docs/lint-policy.md.
//! A finding is an error, always: these are contracts, not style preferences.
//!
//! Build (no dependencies, works before the Cargo workspace exists):
//!     rustc --edition 2021 -O tools/policy-lint/main.rs -o tools/.build/policy-lint
//!
//! Usage:
//!     policy-lint [paths...]     # default: .
//!     policy-lint --list         # markdown table of rules (kept in sync with docs)
//!     policy-lint --help
//!
//! Exit codes: 0 clean, 1 findings, 2 usage or I/O error.
//!
//! Known limitations (deliberate, documented in docs/lint-policy.md):
//! - Line based. Text inside `/* */` blocks is not understood.
//! - Test scope is approximated: files under tests/benches/examples, `*_test.rs`,
//!   and code after the first `#[cfg(test)]` in a file are exempt from
//!   production-only rules.
//! - Matching is substring based. That is precise enough for the banned tokens
//!   below; it is not a type checker, and clippy remains the first line.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    All,
    ProductionOnly,
}

struct Rule {
    id: &'static str,
    title: &'static str,
    scope: Scope,
    /// A line matches if it contains any of these.
    needles: &'static [&'static str],
    why: &'static str,
    better: &'static str,
}

/// Synthetic rule for an undocumented suppression. A suppression that does not say
/// why is itself a finding, so the culture is enforced and not merely documented.
static ALLOW_RULE: Rule = Rule {
    id: "ALLOW",
    title: "suppression without a reason",
    scope: Scope::All,
    needles: &[],
    why: "A suppression without reason= is an undocumented exception: the next reader \
          cannot tell whether the rule was wrong or the code was.",
    better: "// policy-allow: L004 reason=\"startup path; main exits immediately\"",
};

static RULES: &[Rule] = &[
    Rule {
        id: "L001",
        title: "unsafe block, function, impl or trait",
        scope: Scope::All,
        needles: &["unsafe {", "unsafe fn", "unsafe impl", "unsafe trait"],
        why: "Lectern's safety claim is that no application code contains unsafe Rust. \
              One block makes every future reader responsible for proving there is no \
              undefined behaviour in code they did not write.",
        better: "#![forbid(unsafe_code)]           // crate root\n\
                 fn checksum(bytes: &[u8]) -> [u8; 32] {\n    \
                     Sha256::digest(bytes).into()      // safe wrapper, no raw pointers\n\
                 }",
    },
    Rule {
        id: "L002",
        title: "suppression attribute for unsafe code",
        scope: Scope::All,
        needles: &[
            "allow(unsafe_code)",
            "allow(clippy::undocumented_unsafe_blocks)",
        ],
        why: "Suppressing the safety lint converts a build-time guarantee into a comment. \
              If unsafe seems necessary, that is an architectural change and needs an ADR, \
              not an attribute.",
        better: "#![forbid(unsafe_code)]           // fix the cause, not the attribute\n\
                 // If a dependency needs unsafe, record it in docs/dependency-log.md",
    },
    Rule {
        id: "L003",
        title: "mem::transmute-style reinterpretation",
        scope: Scope::All,
        needles: &["::transmute", "mem::transmute"],
        why: "Transmute is the shortest path to undefined behaviour and the first thing to \
              break under a type change nobody noticed.",
        better: "let n = u32::from_le_bytes(header);   // explicit, checked, documented\n\
                 let kind = Kind::try_from(raw)?;      // TryFrom instead of reinterpret",
    },
    Rule {
        id: "L004",
        title: "unwrap() or expect() on a fallible call",
        scope: Scope::ProductionOnly,
        needles: &[".unwrap()", ".expect("],
        why: "A panic in a handler becomes a 500 at best. It also poisons shared locks and, \
              under a panic=abort profile, takes the whole process down for one bad row.",
        better: "let book = repo.find(id).await.ok_or(ApiError::NotFound(id))?;\n\
                 // or map the error explicitly:\n\
                 let row = stmt\n    \
                     .query_row((id,), map_row)\n    \
                     .map_err(ApiError::Database)?;",
    },
    Rule {
        id: "L005",
        title: "panic!, todo!, unimplemented! in production code",
        scope: Scope::ProductionOnly,
        needles: &["panic!(", "todo!(", "unimplemented!("],
        why: "These turn an unimplemented edge case into a crashed request or a crashed \
              process, and they are invisible to callers because they are not in the type.",
        better: "return Err(PublishError::NotValidated(book_id));  // caller maps it to 409\n\
                 // Model impossible states in the type instead:\n\
                 enum Doc { Quarantined(PathBuf), Published(StorageKey) }",
    },
    Rule {
        id: "L006",
        title: "whole-file read into memory",
        scope: Scope::All,
        needles: &["fs::read(", "fs::read_to_string("],
        why: "A 200 MB PDF times 25 concurrent readers is 5 GB of RSS for bytes that only \
              need to pass through. This is the single fastest way to lose the memory budget.",
        better: "let mut file = tokio::fs::File::open(path).await?;\n\
                 let mut limited = file.take(max_bytes);          // bounded\n\
                 let body = ReaderStream::new(limited);           // streamed, not buffered",
    },
    Rule {
        id: "L007",
        title: "task or thread spawned outside a bounded set",
        scope: Scope::All,
        needles: &["tokio::spawn(", "thread::spawn("],
        why: "Unbounded spawns defeat backpressure: the limit you configured is bypassed by \
              the code inside the handler, and memory and file descriptors grow until OOM.",
        better: "let permits = Arc::new(Semaphore::new(MAX_JOBS));\n\
                 let permit = permits.clone().acquire_owned().await?;\n\
                 let mut set = JoinSet::new();     // bounded by permits, drained each loop\n\
                 set.spawn(async move { let _p = permit; job.run().await });",
    },
    Rule {
        id: "L008",
        title: "OFFSET-based pagination",
        scope: Scope::All,
        // Uppercase only: lowercase "offset " appears in prose and diagnostics, and a
        // rule that cries wolf gets ignored. SQL in this repository uses uppercase
        // keywords by convention, which this rule now depends on.
        needles: &["OFFSET "],
        why: "Deep offsets scan and discard rows, so page 500 costs 500 pages of work, and \
              concurrent inserts shift rows between pages so readers see duplicates or gaps.",
        better: "SELECT id, title, sort_key FROM books\n \
                 WHERE (sort_key, id) > (?1, ?2)   -- keyset cursor\n \
                 ORDER BY sort_key, id LIMIT ?3",
    },
    Rule {
        id: "L009",
        title: "SQL assembled with format!",
        scope: Scope::All,
        needles: &[
            "format!(\"SELECT",
            "format!(\"INSERT",
            "format!(\"UPDATE",
            "format!(\"DELETE",
            "format!(\"select",
            "format!(\"insert",
            "format!(\"update",
            "format!(\"delete",
        ],
        why: "Formatting SQL defeats prepared-statement caching, makes EXPLAIN QUERY PLAN \
              review impossible, and turns any unescaped value into an injection path.",
        better: "let stmt = conn.prepare_cached(\n    \
                     \"SELECT id, title FROM books WHERE title LIKE ?1 LIMIT ?2\",\n\
                 )?;\n\
                 stmt.query((prefix, limit))",
    },
    Rule {
        id: "L010",
        title: "external process spawned",
        scope: Scope::All,
        needles: &["Command::new(", "process::Command"],
        why: "Shelling out turns a request into an arbitrary execution surface with no \
              timeout, no memory limit, and no way to reason about the input.",
        better: "let job = Job::new(upload_id);   // worker owns sandboxing + timeouts\n\
                 queue.send(job).await?;         // never spawn from a request handler",
    },
    Rule {
        id: "L011",
        title: "intentional memory leak",
        scope: Scope::All,
        needles: &["Box::leak(", "mem::forget("],
        why: "A leak looks like the quick way past the borrow checker and silently converts \
              a bounded-memory design into an unbounded one that only fails in production.",
        better: "let config: Arc<Config> = Arc::new(loaded);  // share once, drop normally\n\
                 // Or restructure ownership so the borrow ends before the await.",
    },
    Rule {
        id: "L012",
        title: "unstructured stdout logging",
        scope: Scope::ProductionOnly,
        needles: &["println!(", "eprintln!(", "dbg!("],
        why: "stdout output bypasses tracing fields, levels and request correlation, and \
              under systemd it is indistinguishable from a panic message.",
        better: "tracing::info!(book_id, bytes, \"published document\");\n\
                 tracing::warn!(upload_id, reason = %err, \"validation rejected\");",
    },
    Rule {
        id: "L013",
        title: "blocking call on an async worker",
        scope: Scope::ProductionOnly,
        needles: &["std::fs::", "thread::sleep(", "std::net::TcpStream"],
        why: "A blocking call parks a runtime worker thread. With 4 vCPU and a few dozen \
              workers, a handful of blocking reads stall every in-flight request.",
        better: "tokio::fs::read_to_string(path).await?     // async equivalent\n\
                 tokio::time::sleep(retry_delay).await\n\
                 spawn_blocking(move || pdf::extract(path)).await?",
    },
];

const SKIP_DIRS: &[&str] = &[
    "target",
    ".git",
    "node_modules",
    ".lake",
    ".build",
    "docs",
    "web",
];

struct Finding<'a> {
    rule: &'a Rule,
    path: String,
    line_no: usize,
    line: String,
    col: usize,
}

#[derive(Default)]
struct Stats {
    files: usize,
    errors: usize,
    allowed: usize,
}

fn main() {
    let mut args: Vec<String> = env::args().skip(1).collect();

    if args.iter().any(|a| a == "--list") {
        print_rules();
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }

    let paths: Vec<String> = if args.is_empty() {
        vec![".".to_string()]
    } else {
        args.drain(..).collect()
    };

    let mut files = Vec::new();
    for p in &paths {
        if let Err(e) = collect(Path::new(p), &mut files) {
            eprintln!("policy-lint: cannot read {p}: {e}");
            process::exit(2);
        }
    }

    let mut stats = Stats::default();
    let mut all = Vec::new();
    for file in &files {
        let rel = display_path(file);
        scan_file(file, &rel, &mut all, &mut stats);
    }

    for f in &all {
        report(f);
    }

    if stats.errors > 0 {
        println!();
        println!(
            "policy-lint: {} error(s) in {} file(s) — {} documented suppression(s)",
            stats.errors, stats.files, stats.allowed
        );
        println!("Every rule has a rationale and a corrected example: docs/lint-policy.md");
        process::exit(1);
    }

    println!(
        "policy-lint: clean ({} file(s), {} rule(s), {} documented suppression(s))",
        stats.files,
        RULES.len(),
        stats.allowed
    );
}

fn print_help() {
    println!("policy-lint [paths...] | --list | --help");
    println!("  paths   files or directories to scan (default: .)");
    println!("  --list  print the rule table as markdown");
    println!("Exit: 0 clean, 1 findings, 2 usage or I/O error.");
}

fn print_rules() {
    println!("| ID | scope | rule |");
    println!("| --- | --- | --- |");
    for r in RULES {
        let scope = match r.scope {
            Scope::All => "all code",
            Scope::ProductionOnly => "production only",
        };
        println!("| {} | {} | {} |", r.id, scope, r.title);
    }
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if SKIP_DIRS.contains(&name) {
            return Ok(());
        }
        let printable = display_path(path);
        if printable.contains("tools/policy-lint") {
            return Ok(());
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(path)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        entries.sort();
        for entry in entries {
            collect(&entry, out)?;
        }
    } else if meta.is_file() && path.extension().and_then(|e| e.to_str()) == Some("rs") {
        out.push(path.to_path_buf());
    }
    Ok(())
}

fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("./").unwrap_or(&s).to_string();
    s
}

fn is_test_file(rel: &str) -> bool {
    rel.starts_with("tests/")
        || rel.contains("/tests/")
        || rel.starts_with("benches/")
        || rel.contains("/benches/")
        || rel.starts_with("examples/")
        || rel.ends_with("_test.rs")
}

fn parse_allow(line: &str) -> Option<(Vec<&str>, bool)> {
    let idx = line.find("policy-allow:")?;
    let rest = line[idx + "policy-allow:".len()..].trim();
    let ids_part = rest.split_whitespace().next().unwrap_or("");
    let ids: Vec<&str> = ids_part
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    Some((ids, rest.contains("reason=")))
}

/// `Some(true)` when suppressed with a reason, `Some(false)` when suppressed without one.
fn allowance(rule_id: &str, directives: &[Option<(Vec<&str>, bool)>]) -> Option<bool> {
    directives.iter().flatten().find_map(|(ids, has_reason)| {
        let hit = ids
            .iter()
            .any(|id| *id == rule_id || *id == "*" || id.eq_ignore_ascii_case(rule_id));
        if hit {
            Some(*has_reason)
        } else {
            None
        }
    })
}

fn scan_file(path: &Path, rel: &str, out: &mut Vec<Finding<'static>>, stats: &mut Stats) {
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("policy-lint: cannot read {}: {e}", rel);
            return;
        }
    };
    stats.files += 1;

    let lines: Vec<&str> = src.lines().collect();
    let mut in_test = is_test_file(rel);

    for (i, raw) in lines.iter().enumerate() {
        let line_no = i + 1;
        let trimmed = raw.trim_start();

        if trimmed.starts_with("//") {
            if let Some((_, has_reason)) = parse_allow(raw) {
                if !has_reason {
                    out.push(Finding {
                        rule: &ALLOW_RULE,
                        path: rel.to_string(),
                        line_no,
                        line: raw.trim_end().to_string(),
                        col: raw.find("policy-allow:").unwrap_or(0) + 1,
                    });
                    stats.errors += 1;
                }
            }
            continue;
        }

        let here = parse_allow(raw);
        let above = if i > 0 { parse_allow(lines[i - 1]) } else { None };
        let directives = [here.clone(), above];

        for rule in RULES {
            if rule.scope == Scope::ProductionOnly && in_test {
                continue;
            }
            let hit = rule.needles.iter().find(|n| raw.contains(**n));
            let needle = match hit {
                Some(n) => *n,
                None => continue,
            };
            match allowance(rule.id, &directives) {
                Some(true) => {
                    stats.allowed += 1;
                    continue;
                }
                // Already reported once as an ALLOW error: reporting the line twice would
                // obscure the single fix that is needed (add reason=).
                Some(false) => continue,
                None => {}
            }

            let lead = raw.len() - raw.trim_start().len();
            let col = raw.find(needle).unwrap_or(lead).saturating_sub(lead) + 1;
            out.push(Finding {
                rule,
                path: rel.to_string(),
                line_no,
                line: raw.trim_end().to_string(),
                col,
            });
            stats.errors += 1;
        }

        if raw.contains("#[cfg(test)]") {
            in_test = true;
        }
    }
}

fn report(f: &Finding) {
    println!("error[{}] {}", f.rule.id, f.rule.title);
    println!("  --> {}:{}:{}", f.path, f.line_no, f.col);
    println!("   |");
    println!("{:>3} | {}", f.line_no, truncate(&f.line, 160));
    let caret_pad = f.col.saturating_sub(1).min(158);
    let caret_len = deepest_needle_len(f).max(1).min(157usize.saturating_sub(caret_pad));
    println!(
        "   | {}{}",
        " ".repeat(caret_pad),
        "^".repeat(caret_len.max(1))
    );
    println!("   |");
    println!("  why:");
    for line in wrap(f.rule.why, 88) {
        println!("    {line}");
    }
    println!("  instead:");
    for line in f.rule.better.lines() {
        println!("    {line}");
    }
    if f.rule.id == "ALLOW" {
        // There is no "exception to the suppression rule": fix it by adding reason=.
        println!("  rule: docs/lint-policy.md#4-exceptions");
    } else {
        println!("  rule: docs/lint-policy.md#{}", f.rule.id.to_lowercase());
        println!(
            "  exception: // policy-allow: {} reason=\"...\" above this line",
            f.rule.id
        );
    }
    println!();
}

fn deepest_needle_len(f: &Finding) -> usize {
    f.rule
        .needles
        .iter()
        .filter(|n| f.line.contains(**n))
        .map(|n| n.len())
        .max()
        .unwrap_or(1)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}
