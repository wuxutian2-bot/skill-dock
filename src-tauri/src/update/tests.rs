use super::*;
use ring::signature::KeyPair;
use std::{fs, path::PathBuf};

fn asset(name: &str) -> Asset {
    Asset {
        name: name.into(),
        size: 3,
        state: "uploaded".into(),
        digest: None,
    }
}

#[test]
fn newer_stable_release_requires_exact_platform_and_manifest() {
    let mut release = Release {
        tag_name: "v1.10.0".into(),
        draft: false,
        prerelease: false,
        assets: vec![
            asset("SkillIsland-1.10.0-Windows-x64-Test-Portable.exe"),
            asset("SkillIsland-1.10.0-Windows-x64-Setup.exe"),
        ],
    };
    let portable = &["Windows-x64-Portable.exe", "Windows-x64-Test-Portable.exe"];
    assert!(release
        .offer("1.9.5", portable)
        .unwrap()
        .unwrap()
        .package
        .is_none());
    release.assets.push(asset(MANIFEST));
    let offer = release.offer("1.9.5", portable).unwrap().unwrap();
    assert_eq!(offer.package.unwrap().0.name, release.assets[0].name);
    assert!(release.offer("1.10.0", portable).unwrap().is_none());
    assert!(release.offer("1.11.0", portable).unwrap().is_none());
    assert!(release
        .offer("1.9.5", &["Ubuntu-24.04-amd64.deb"])
        .unwrap()
        .unwrap()
        .package
        .is_none());
    release.assets[0].size = MAX_PACKAGE + 1;
    assert!(release
        .offer("1.9.5", portable)
        .unwrap()
        .unwrap()
        .package
        .is_none());
    release.prerelease = true;
    assert!(release.offer("1.9.5", portable).unwrap().is_none());
    release.prerelease = false;
    release.tag_name = "v2.0.0-rc.1".into();
    assert!(release.offer("1.9.5", portable).unwrap().is_none());
    release.tag_name = "v1.10.0+build".into();
    assert!(release.offer("1.10.0", portable).unwrap().is_none());
    release.tag_name = "../../not-a-version".into();
    assert!(release.offer("1.9.5", portable).is_err());
}

#[test]
fn only_github_release_redirects_are_accepted() {
    for url in [
        "http://github.com/file",
        "https://github.com.example.org/file",
        "https://github.com@bad.example",
        "https://example.org/file",
        "https://github.com:444/x",
    ] {
        assert!(!trusted_url(&Url::parse(url).unwrap()));
    }
    assert!(trusted_url(
        &Url::parse("https://release-assets.githubusercontent.com/path").unwrap()
    ));
}

#[test]
fn binds_package_name_and_bytes_to_the_signing_key() {
    let pair = signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
    let key = STANDARD.encode(pair.public_key());
    let mut package = asset("SkillIsland-1.5.0-Windows-x64-Test-Setup.exe");
    let hash = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let signed = STANDARD.encode(pair.sign(format!("{}\n{hash}", package.name).as_bytes()));
    let signed = serde_json::json!({"size":3,"signature":signed});
    let manifest = serde_json::to_vec(&HashMap::from([
        (package.name.clone(), signed.clone()),
        ("other.exe".into(), signed),
    ]))
    .unwrap();
    verify(&package, b"abc", &manifest, &key).unwrap();
    assert!(verify(&package, b"abd", &manifest, &key).is_err());
    assert!(verify(&package, b"abc", &manifest, PUBLIC_KEY).is_err());
    package.digest = Some("sha256:wrong".into());
    assert!(verify(&package, b"abc", &manifest, &key).is_err());
    package.digest = Some(hash.into());
    package.name = "other.exe".into();
    assert!(verify(&package, b"abc", &manifest, &key).is_err());
}

#[tokio::test]
#[ignore = "requires GitHub connectivity"]
async fn github_latest_and_real_asset_download() {
    let client = client().unwrap();
    let release = latest(&client).await.unwrap();
    println!("GitHub latest: {}", release.tag_name);
    assert_eq!(
        release.tag_name,
        latest_from_redirect(&client).await.unwrap().tag_name
    );
    // The pre-updater release serves as a stable download fixture, never executed.
    let mut asset = asset("SkillIsland-1.3.1-Windows-x64-Test-Portable.exe");
    asset.size = 6698816;
    asset.digest =
        Some("sha256:cc2f80092dcb05890f26f76f10ef17d44fa908318b0f3728901a2078f01a440b".into());
    let data = fetch(
        &client,
        &format!("{DOWNLOAD}/v1.3.1/{}", asset.name),
        asset.size,
        None,
    )
    .await
    .unwrap();
    let hash: String = digest::digest(&digest::SHA256, &data)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(asset.digest, Some(format!("sha256:{hash}")));
    println!("Verified {} bytes from {}", data.len(), asset.name);
}

#[test]
#[ignore = "requires final local release artifacts"]
fn verify_staged_packages() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../release")
        .join(CURRENT);
    let file = fs::read(dir.join(MANIFEST)).unwrap();
    let map: Manifest = serde_json::from_slice(&file).unwrap();
    assert!(!map.is_empty());
    for name in map.keys() {
        let bytes = fs::read(dir.join(name))
            .or_else(|_| fs::read(dir.join("self-signed-test").join(name)))
            .unwrap();
        let mut package = asset(name);
        package.size = bytes.len() as u64;
        verify(&package, &bytes, &file, PUBLIC_KEY).unwrap();
        println!("Signature verified: {name}");
    }
}

#[cfg(windows)]
#[test]
fn portable_update_replaces_a_running_copy_and_restarts() {
    use std::{process::Command, time::Instant};
    let exe = std::env::current_exe().unwrap();
    if exe.file_name().unwrap() == "Island-Portable-Test.exe"
        && std::env::var_os("ISLAND_TEST_REPLACE").is_some()
    {
        let bytes = fs::read(exe.with_extension("next")).unwrap();
        platform::install("SkillIsland-1.5.0-Windows-x64-Portable.exe", &bytes).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Island-Portable-Test.exe");
    fs::copy(&exe, &target).unwrap();
    let source = dir.path().join("next.rs");
    let next = dir.path().join("next.exe");
    fs::write(
        &source,
        r#"fn main() {
        assert!(std::env::var_os("SKILL_ISLAND_PREVIOUS_PID").is_some());
        std::fs::write(std::env::current_exe().unwrap().with_extension("started"),"ok").unwrap();
    }"#,
    )
    .unwrap();
    assert!(Command::new("rustc")
        .arg(source)
        .arg("-o")
        .arg(&next)
        .status()
        .unwrap()
        .success());
    fs::copy(&next, target.with_extension("next")).unwrap();
    let output = Command::new(&target)
        .env("ISLAND_TEST_REPLACE", "1")
        .arg("portable_update_replaces_a_running_copy_and_restarts")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let start = Instant::now();
    while !target.with_extension("started").exists() && start.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(target.with_extension("started").exists());
    assert_eq!(fs::read(&target).unwrap(), fs::read(next).unwrap());
    assert_eq!(
        fs::read(target.with_extension("exe.skillisland-previous")).unwrap(),
        fs::read(exe).unwrap()
    );
}
