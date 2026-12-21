use assert_cmd::Command;

fn sws() -> Command {
    Command::cargo_bin("sws").unwrap()
}

fn id_of(stdout: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(stdout).expect("stdout is UniverseInfo JSON");
    v["id"].as_str().unwrap().to_owned()
}

#[test]
fn init_then_info() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("my universe");
    let init = sws()
        .arg("init")
        .arg(&dir)
        .args(["--name", "Test Universe"])
        .assert()
        .success();
    let info = sws().arg("info").arg(&dir).assert().success();
    assert_eq!(
        id_of(&init.get_output().stdout),
        id_of(&info.get_output().stdout)
    );
}

#[test]
fn info_on_empty_dir_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let out = sws().arg("info").arg(tmp.path()).assert().code(1);
    let stderr = String::from_utf8_lossy(&out.get_output().stderr).to_string();
    assert!(stderr.contains("not a universe"), "stderr: {stderr}");
}
