use super::*;
use crate::{deletion, models::StoreData};

struct Fixture {
    home: PathBuf,
    src: PathBuf,
}

const BODY: &str = "---\nname: demo\ndescription: A sample guide\n---\nSee docs/guide.md";

impl Fixture {
    fn new() -> Self {
        Self::under(std::env::temp_dir())
    }

    fn under(parent: PathBuf) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = parent.join(format!("Skill 安装-{}-{nonce}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let src = scanner::known_roots(&home)
            .into_iter()
            .find(|r| r.agent_key == "antigravity-builtin")
            .unwrap()
            .path
            .join("demo");
        fs::create_dir_all(src.join("docs")).unwrap();
        fs::write(src.join("SKILL.md"), BODY).unwrap();
        fs::write(src.join("docs").join("guide.md"), "说明").unwrap();
        Self { home, src }
    }

    fn scan(&self) -> ScanReport {
        scanner::scan_roots(&StoreData::default(), &scanner::known_roots(&self.home))
    }

    fn install(&self, keys: &[&str], mode: Mode) -> Result<(Vec<PathBuf>, Vec<String>), String> {
        let report = self.scan();
        let skill = report.skills.iter().find(|s| s.id == "demo").unwrap();
        install_selected(
            &self.home,
            &report,
            skill,
            self.src.to_str().unwrap(),
            keys.iter().map(|s| s.to_string()).collect(),
            mode,
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn project_skills_stay_separate_and_install_into_global_agents() {
    let f = Fixture::new();
    let mut roots = scanner::known_roots(&f.home);
    for (name, layout) in [
        ("项目 A", "skills/category/demo"),
        ("项目 B", ".agents/skills/demo"),
        ("项目 B", ".claude/skills/demo"),
    ] {
        let dir = f.home.join(name).join(layout);
        fs::create_dir_all(dir.join("docs")).unwrap();
        fs::write(dir.join("SKILL.md"), BODY).unwrap();
        fs::write(dir.join("docs/guide.md"), name).unwrap();
        roots.extend(scanner::workspaces::skill_roots(&f.home.join(name)));
    }
    let scan = || scanner::scan_roots(&StoreData::default(), &roots);
    let report = scan();
    assert_eq!((report.total_unique, report.total_installs), (3, 4));
    let project = f.home.join("项目 B");
    let skill = report.skills.iter()
        .find(|s| s.project_path.as_deref() == project.to_str()).unwrap();
    assert_eq!(skill.installs.len(), 2);
    let src = skill.installs.iter().find(|i| i.agent_key == "agents").unwrap();
    let install = |report: &ScanReport| install_selected(
        &f.home, report, skill, &src.dir_path, vec!["agents".into(), "claude".into()], Mode::Copy
    ).unwrap();
    let (paths, failures) = install(&report);
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(paths.len(), 2);
    for path in paths {
        assert_eq!(fs::read_to_string(path.join("docs/guide.md")).unwrap(), "项目 B");
    }
    let after = scan();
    assert_eq!((after.total_unique, after.total_installs), (3, 6));
    assert_eq!(after.skills.iter().find(|s| s.id == "demo").unwrap().installs.len(), 3);
    assert_eq!(install(&after).1.len(), 2);
    assert_eq!(fs::read_to_string(&src.skill_md_path).unwrap(), BODY);
}

#[test]
fn deep_copy_installs_only_the_selected_skill_subdirectory() {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&parent).unwrap();
    let f = Fixture::under(parent);
    let workspace = f.home.join("extra-project");
    let dir = workspace.join("tools/sample-skill");
    fs::create_dir_all(dir.join("references")).unwrap();
    fs::write(dir.join("SKILL.md"), BODY).unwrap();
    fs::write(dir.join("references/guide.md"),"included").unwrap();
    fs::write(workspace.join("notes.txt"),"private").unwrap();
    let mut store = StoreData::default();
    store.settings.custom_dirs.push(workspace.to_string_lossy().into_owned());
    let mut index = scanner::DeepIndex::default();
    let now = scanner::scan_indexed(&store,&mut index,true);
    let skill=now.skills.iter().find(|s|Path::new(&s.primary_path)==dir).unwrap();
    assert!(skill.deep);
    let (paths,err)=install_selected(&f.home,&now,skill,&skill.primary_path,vec!["claude".into()],Mode::Copy).unwrap();
    assert!(err.is_empty(),"{err:?}");
    assert_eq!(paths.len(),1);
    assert!(paths[0].join("references/guide.md").is_file());
    assert!(!paths[0].join("notes.txt").exists());
    assert!(dir.join("SKILL.md").is_file());
    let refreshed=scanner::scan_indexed(&store,&mut index,false);
    assert!(refreshed.skills.iter().any(|s|s.id==skill.id));
}

#[test]
#[ignore = "requires SKILL_ISLAND_TEST_PROJECT pointing to a local workspace"]
fn copies_discovered_workspace_to_temporary_home() {
    let project = PathBuf::from(std::env::var_os("SKILL_ISLAND_TEST_PROJECT").unwrap());
    let report = scanner::scan_all_skills(&StoreData::default());
    let mut count = 0;
    for skill in report.skills.iter().filter(|s| s.project_path.as_deref() == project.to_str()) {
        let f = Fixture::new();
        let (paths, failed) = install_selected(&f.home, &report, skill, &skill.primary_path,
            vec!["agents".into()], Mode::Copy).unwrap();
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(paths.len(), 1);
        assert_eq!(fs::read(paths[0].join("SKILL.md")).unwrap(), fs::read(&skill.primary_skill_md).unwrap());
        let global_id = scanner::normalize_skill_id(&skill.slug, &skill.name);
        assert!(f.scan().skills.iter().any(|s| s.id == global_id));
        println!("Verified workspace copy: {}", skill.name);
        count += 1;
    }
    assert!(count > 0);
}

#[test]
#[cfg(unix)]
fn publication_never_replaces_an_existing_destination() {
    let f = Fixture::new();
    let stage = f.home.join("stage");
    let dest = f.home.join("dest");
    fs::create_dir(&stage).unwrap();
    fs::create_dir(&dest).unwrap();
    assert!(publish_new(&stage, &dest).is_err());
    assert!(stage.exists() && dest.exists());
}

#[test]
#[cfg(unix)]
fn copying_an_executable_preserves_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let script = f.src.join("tool.sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o750)).unwrap();
    let (ok, err) = f.install(&["agents"], Mode::Copy).unwrap();
    assert!(err.is_empty(), "{err:?}");
    assert_eq!(fs::metadata(ok[0].join("tool.sh")).unwrap().permissions().mode() & 0o777, 0o750);
}

#[test]
fn copies_bundled_docs_to_multiple_agents_then_refuses_duplicates() {
    let f = Fixture::new();
    let (paths, failed) = f
        .install(&["agents", "claude", "agents"], Mode::Copy)
        .unwrap();
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(paths.len(), 2);
    assert_eq!(f.scan().total_installs, 3);
    for path in &paths {
        assert_eq!(
            fs::read_to_string(path.join("docs/guide.md")).unwrap(),
            "说明"
        );
        assert_eq!(fs::read_to_string(path.join("SKILL.md")).unwrap(), BODY);
    }
    fs::write(paths[0].join("SKILL.md"), "user changed").unwrap();
    assert_eq!(f.install(&["agents"], Mode::Copy).unwrap().1.len(), 1);
    assert_eq!(
        fs::read_to_string(paths[0].join("SKILL.md")).unwrap(),
        "user changed"
    );
    assert_eq!(fs::read_to_string(f.src.join("SKILL.md")).unwrap(), BODY);
}

#[test]
fn prevents_unscanned_sources_and_does_not_replace_existing_folders() {
    let f = Fixture::new();
    let report = f.scan();
    let skill = &report.skills[0];
    let dir = f.home.join(".qoder/skills/demo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mine.txt"), "keep").unwrap();
    assert!(source(skill, dir.to_str().unwrap()).is_err());
    let (ok, failed) = f
        .install(
            &["qoder", "antigravity-builtin", "../other", "claude"],
            Mode::Copy,
        )
        .unwrap();
    assert_eq!((ok.len(), failed.len()), (1, 3));
    assert!(!dir.join("SKILL.md").exists());
    assert_eq!(fs::read_to_string(dir.join("mine.txt")).unwrap(), "keep");
    fs::remove_file(f.src.join("SKILL.md")).unwrap();
    assert!(source(skill, f.src.to_str().unwrap()).is_err());
}

#[test]
fn skips_private_files_and_rejects_linking_them() {
    let f = Fixture::new();
    fs::write(f.src.join(".env"), "test fixture").unwrap();
    fs::write(f.src.join("docs/credentials.json"), "{}").unwrap();
    assert!(f.install(&["claude"], Mode::Link).is_err());
    let (ok, err) = f.install(&["claude"], Mode::Copy).unwrap();
    assert!(err.is_empty());
    assert!(!ok[0].join(".env").exists() && !ok[0].join("docs/credentials.json").exists());
}

#[test]
fn live_link_can_be_uninstalled_without_deleting_guide() {
    let f = Fixture::new();
    let (ok, err) = f.install(&["agents"], Mode::Link).unwrap();
    assert!(err.is_empty(), "{err:?}");
    fs::write(f.src.join("docs/guide.md"), "new").unwrap();
    assert_eq!(
        fs::read_to_string(ok[0].join("docs/guide.md")).unwrap(),
        "new"
    );
    let report = f.scan();
    assert!(report.skills[0].installs.iter().any(|i| i.is_link));
    let (_, failed) = deletion::delete_selected(
        &report.skills[0],
        &report,
        vec![ok[0].to_str().unwrap().into()],
        true,
    );
    assert!(failed.is_empty(), "{failed:?}");
    assert!(f.src.join("SKILL.md").is_file());
    assert_eq!(f.scan().total_installs, 1);
}

#[test]
fn rejects_nested_links_and_target_aliases() {
    let f = Fixture::new();
    let external = f.home.join("other");
    fs::create_dir(&external).unwrap();
    link_directory(&external, &f.home.join(".qoder")).unwrap();
    assert_eq!(f.install(&["qoder"], Mode::Copy).unwrap().1.len(), 1);
    assert!(!external.join("skills").exists());
    link_directory(&external, &f.src.join("nested")).unwrap();
    assert!(f.install(&["agents"], Mode::Copy).is_err());
    assert!(f.install(&["agents"], Mode::Link).is_err());
}

#[test]
fn incomplete_copy_is_cleaned_up() {
    let f = Fixture::new();
    let report = f.scan();
    let skill = &report.skills[0];
    let src = &skill.installs[0];
    let (mut items, _) = contents(src).unwrap();
    items.files.push(PathBuf::from("missing"));
    let target = targets(&f.home, &report, skill, src).unwrap().remove(0);
    assert!(publish(&f.home, src, &target, &items, Mode::Copy).is_err());
    assert_eq!(
        fs::read_dir(target.path.parent().unwrap()).unwrap().count(),
        0
    );
}

#[test]
#[ignore = "requires an installed Antigravity guide; writes only into a temporary home"]
fn copies_local_antigravity_guide_to_isolated_codex_root() {
    let f = Fixture::new();
    let mut roots = scanner::known_roots(&f.home);
    roots.push(
        scanner::known_roots(&dirs::home_dir().unwrap())
            .into_iter()
            .find(|r| r.agent_key == "antigravity-builtin")
            .unwrap(),
    );
    let before = scanner::scan_roots(&StoreData::default(), &roots);
    let skill = before
        .skills
        .iter()
        .find(|s| s.name == "agy-customizations")
        .unwrap();
    let (paths, failed) = install_selected(
        &f.home,
        &before,
        skill,
        &skill.primary_path,
        vec!["agents".into()],
        Mode::Copy,
    )
    .unwrap();
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(paths[0], f.home.join(".agents/skills/agy-customizations"));
    let read = |p: &Path| fs::read(p).unwrap();
    assert_eq!(
        read(&paths[0].join("SKILL.md")),
        read(Path::new(&skill.primary_skill_md))
    );
    let mut count = 0;
    for entry in fs::read_dir(Path::new(&skill.primary_path).join("docs")).unwrap() {
        let e = entry.unwrap();
        assert_eq!(
            read(&paths[0].join("docs").join(e.file_name())),
            read(&e.path())
        );
        count += 1;
    }
    assert!(count > 0);
    println!("SKILL.md + {count} documents match");
    assert!(f
        .scan()
        .skills
        .iter()
        .any(|s| s.id == skill.id && s.agents.iter().any(|a| a == "Agents")));
}
