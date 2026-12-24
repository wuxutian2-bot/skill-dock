use super::*;
use crate::{
    deletion::delete_selected,
    models::StoreData,
    scanner::{known_roots, scan_roots},
};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("island-native-{}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, relative: &str, data: impl AsRef<[u8]>) {
        let p = self.0.join(relative);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn workbuddy_active_version_plugins_and_fallback() {
    let t = Temp::new();
    let base =
        format!("versions/5.9.0/{RESOURCES}/app.asar.unpacked/resources/plugins/workbuddy-builtin");
    t.write(
        "activation.record",
        "WB-ACTIVATION-1\r\n1\r\nhealthy\r\n5.9.0\r\n-\r\n0",
    );
    t.write(
        &format!("versions/5.10.0/{RESOURCES}/skills/new/SKILL.md"),
        "# staged",
    );
    for rel in [
        "skills/library",
        "skills/shared",
        "builtin-plugins/doc/skills/shared",
        "builtin-plugins/doc/skills/other",
        "builtin-plugins/doc",
        "builtin-plugins/doc/experts/skip",
        "skills/library/rules/skip",
    ] {
        t.write(&format!("{base}/{rel}/SKILL.md"), "# demo");
    }
    let scan = || {
        let mut roots = vec![];
        append(
            &mut roots,
            "WorkBuddy",
            "workbuddy-builtin",
            &resources(&t.0).unwrap(),
        );
        scan_roots(&StoreData::default(), &roots)
    };
    let report = scan();
    assert_eq!((report.total_unique, report.total_installs), (3, 4));
    assert!(report.skills.iter().all(|s| s.agents == ["WorkBuddy"]
        && s.installs
            .iter()
            .all(|i| i.builtin && i.archive_dir.is_none())));
    t.write("activation.record", "invalid");
    assert_eq!(scan().skills[0].slug, "new");
}

#[test]
fn croli_manifest_protects_only_owned_copy_on_bulk_delete() {
    let t = Temp::new();
    t.write(".croli/skills/.manifest.json", r#"{"experts":{"demo":{}}}"#);
    t.write(".croli/skills/demo/SKILL.md", "# native");
    t.write(".croli/skills/user/SKILL.md", "# user");
    t.write(".dsh/skills/demo/SKILL.md", "# copy");
    let report = scan_roots(&StoreData::default(), &known_roots(&t.0));
    assert!(
        !report
            .skills
            .iter()
            .find(|s| s.slug == "user")
            .unwrap()
            .installs[0]
            .builtin
    );
    let demo = report.skills.iter().find(|s| s.slug == "demo").unwrap();
    let paths = demo.installs.iter().map(|i| i.dir_path.clone()).collect();
    let (deleted, failed) = delete_selected(demo, &report, paths, false);
    assert_eq!((deleted.len(), failed.len()), (1, 1));
    assert!(t.0.join(".croli/skills/demo/SKILL.md").is_file());
    assert!(!t.0.join(".dsh/skills/demo").exists());
}

fn archive(index: serde_json::Value, body: &str) -> Vec<u8> {
    let text = index.to_string();
    let block = (8 + text.len() as u32).next_multiple_of(4);
    let mut buf: Vec<u8> = [4, block, block - 4, text.len() as u32]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    buf.extend(text.as_bytes());
    buf.resize(8 + block as usize, 0);
    buf.extend(body.as_bytes());
    buf
}

#[test]
fn packed_skills_are_bounded_read_only_and_scoped_to_the_app() {
    let t = Temp::new();
    let body = "---\nname: 文档\ndescription: example\n---\n# Test";
    let skill = json!({"files":{"SKILL.md":{"offset":"3","size":body.len()}}});
    let assets = json!({"files":{
        "office":skill, "../escape":skill,
        "external":{"files":{"SKILL.md":{"unpacked":true,"size":1,"offset":"0"}}},
        "bad":{"files":{"SKILL.md":{"size":200,"offset":"18446744073709551615"}}}
    }});
    let package = json!({"files":{"assets":assets}});
    let scope = json!({"files":{"dsh-skill-office":package,"third-party":package}});
    let index = json!({"files":{
        "dsh":{"files":{"node_modules":{"files":{"@deepseek-ai":scope}}}},
        "skills":{"files":{"general":skill}}
    }});
    t.write("app.asar", archive(index, &format!("abc{body}")));
    let scan = |agent, key| {
        let mut roots = vec![];
        append(&mut roots, agent, key, &t.0);
        scan_roots(&StoreData::default(), &roots)
    };
    let report = scan("DSH", "dsh-builtin");
    assert_eq!(report.total_installs, 2);
    let office = report.skills.iter().find(|s| s.slug == "office").unwrap();
    assert_eq!(office.local_markdown, body);
    let inst = &office.installs[0];
    assert!(inst.builtin && inst.snapshot.is_none());
    assert_eq!(inst.archive_dir.as_deref(), t.0.to_str());
    let grok = scan("Grok", "grok-builtin");
    assert_eq!(grok.total_installs, 1);
    assert_eq!(grok.skills[0].slug, "general");
    t.write("app.asar", [255; 16]);
    assert_eq!(scan("DSH", "dsh-builtin").total_installs, 0);
}
