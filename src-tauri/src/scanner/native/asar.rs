//! Read Electron's pickle header and seek only to selected, bounded SKILL.md entries.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Deserialize, Default)]
struct Node {
    #[serde(default)]
    files: BTreeMap<String, Node>,
    offset: Option<String>,
    size: Option<u64>,
    #[serde(default)]
    unpacked: bool,
}

fn component(name: &str) -> bool {
    !name.is_empty() && !matches!(name, "." | "..") && !name.contains(['/', '\\', ':', '\0'])
}

fn walk<'a>(node: &'a Node, path: &Path, pattern: &str, out: &mut Vec<(PathBuf, &'a Node)>) {
    let (part, rest) = pattern.split_once('/').unwrap_or((pattern, ""));
    let mut visit = |name: &str, n: &'a Node| {
        let dir = path.join(name);
        if rest.is_empty() {
            for (slug, child) in &n.files {
                if component(slug) {
                    if let Some(md) = child.files.get("SKILL.md").filter(|m| !m.unpacked) {
                        out.push((dir.join(slug), md));
                    }
                }
            }
        } else {
            walk(n, &dir, rest, out)
        }
    };
    if let Some(prefix) = part.strip_suffix('*') {
        for (name, n) in &node.files {
            if component(name) && name.starts_with(prefix) {
                visit(name, n);
            }
        }
    } else if let Some(n) = node.files.get(part) {
        visit(part, n);
    }
}

pub(super) fn read(path: &Path, key: &str) -> Option<Vec<(PathBuf, Option<String>)>> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut header = [0; 16];
    f.read_exact(&mut header).ok()?;
    let word = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap()) as u64;
    let (block, json) = (word(4), word(12));
    let start = 8 + block;
    if word(0) != 4
        || word(8) + 4 != block
        || block != (json + 8).next_multiple_of(4)
        || start > len
        || json > 16 * 1024 * 1024
    {
        return None;
    }
    let mut buf = vec![0; json as usize];
    f.read_exact(&mut buf).ok()?;
    let index: Node = serde_json::from_slice(&buf).ok()?;
    let mut entries = Vec::new();
    for pattern in super::layouts(key) {
        walk(&index, path, pattern, &mut entries)
    }
    let mut docs = Vec::new();
    let mut remaining = 16 * 1024 * 1024;
    for (dir, md) in entries {
        let Some(size) = md.size.filter(|s| *s <= 2 * 1024 * 1024 && *s <= remaining) else {
            continue;
        };
        let Some(pos) = md
            .offset
            .as_ref()
            .and_then(|v| v.parse::<u64>().ok())
            .and_then(|v| start.checked_add(v))
        else {
            continue;
        };
        if pos > len || size > len - pos {
            continue;
        }
        remaining -= size;
        let mut content = String::new();
        if f.seek(SeekFrom::Start(pos)).is_ok()
            && (&mut f).take(size).read_to_string(&mut content).ok() == Some(size as usize)
        {
            docs.push((dir, Some(content)));
        }
    }
    Some(docs)
}
