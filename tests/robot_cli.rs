//! `frc-sim robot derive` and `robot apply` on a robot made in code, and what it says about keys.
#[path = "support/cad.rs"]
mod support;
use serde_json::{json, Value};
use std::{
    path::Path,
    process::{Command, Output},
};

const ACCESS: &str = "ACCESSaccess0123";
const SECRET: &str = "SECRETsecret4567";

fn frc(args: &[&str], keys: bool) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_frc-sim"));
    c.arg("robot").args(args);
    for (name, value) in [
        ("ONSHAPE_ACCESS_KEY", ACCESS),
        ("ONSHAPE_SECRET_KEY", SECRET),
    ] {
        c.env_remove(name);
        if keys {
            c.env(name, value);
        }
    }
    let out = c.output().unwrap();
    let text = [&out.stdout[..], &out.stderr].concat();
    let text = String::from_utf8_lossy(&text);
    assert!(!text.contains(ACCESS) && !text.contains(SECRET), "{text}");
    out
}
fn good(args: &[&str]) -> Value {
    let out = frc(args, false);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn bad(args: &[&str], keys: bool) -> String {
    let out = frc(args, keys);
    assert!(!out.status.success(), "{args:?} worked");
    String::from_utf8_lossy(&out.stderr).into_owned()
}
fn text(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn a_robot_goes_on_a_season_from_the_command_line() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = support::robot("Test robot").write(tmp.path());
    let cad = text(&dir);
    let d = good(&["derive", "--cad", cad]);
    assert_eq!(d["cad"]["id"], json!(a.id));
    assert!(!d["findings"].as_array().unwrap().is_empty());

    let out = tmp.path().join("new/folder/season.json");
    let base = concat!(env!("CARGO_MANIFEST_DIR"), "/seasons/range.json");
    let apply = |slot: &'static str, more: &[&'static str]| {
        let mut v = vec![
            "apply",
            "--cad",
            cad,
            "--definition",
            base,
            "--slot",
            slot,
            "--out",
        ];
        v.push(text(&out));
        v.extend(more);
        v
    };
    assert!(bad(&apply("9", &[]), false).contains("E_SLOT"));
    assert!(bad(&apply("0", &["--skip", "/profile/colour"]), false).contains("does not set"));
    assert!(bad(&apply("0", &["--skip", "/profile/size"]), false).contains("size"));
    assert!(!tmp.path().join("new").exists());
    let done = good(&apply("0", &["--skip", "/profile/mass"]));
    assert!(!done["set"].to_string().contains("/profile/mass"));
    let read = |p: &Path| -> Value { serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap() };
    let (old, new) = (read(Path::new(base)), read(&out));
    let of = |s: &Value, at: &str| s["robots"][0].pointer(at).cloned();
    assert_eq!(of(&new, "/cad/id"), Some(json!(a.id)));
    let mass = |s: &Value| of(s, "/profile/mass").unwrap().as_f64();
    assert_eq!(mass(&new), mass(&old));
    assert_ne!(of(&new, "/profile/size"), of(&old, "/profile/size"));
    assert!(bad(&apply("0", &[]), false).contains("E_EXISTS"));

    // A setup from another file, also one that cannot be used.
    let mut s = json!(frc_sim::cad::links::suggest(&a));
    let file = tmp.path().join("setup.json");
    s["weighed"] = json!(50);
    std::fs::write(&file, s.to_string()).unwrap();
    let heavy = good(&["derive", "--cad", cad, "--setup", text(&file)]);
    assert_ne!(heavy["findings"], d["findings"]);
    s["front"] = s["up"].clone();
    std::fs::write(&file, s.to_string()).unwrap();
    assert!(bad(&["derive", "--cad", cad, "--setup", text(&file)], false).contains("E_SETUP"));
}

#[test]
fn onshape_keys_come_from_the_environment_and_are_never_shown() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("deep/robot");
    let link = "https://cad.onshape.com/documents/0123456789abcdef01234567/w/0123456789abcdef01234567/e/0123456789abcdef01234567";
    let from = |source: &'static str, what: &'static str| {
        ["import", source, what, "--out", text(&out)].map(String::from)
    };
    let refused = |args: [String; 5], keys: bool| bad(&args.each_ref().map(String::as_str), keys);
    let no = refused(from("--onshape", link), false);
    assert!(no.contains("ONSHAPE_ACCESS_KEY is not set"), "{no}");
    // All of these stop before anything is sent.
    for link in [
        "https://example.com/documents/a",
        "https://cad.onshape.com.evil.example/x",
    ] {
        assert!(refused(from("--onshape", link), true).contains("E_ONSHAPE"));
    }
    assert!(refused(from("--pack", "missing.zip"), true).contains("E_"));
    assert!(bad(
        &["import", "--step", "a.step", "--keep", "--out", text(&out)],
        false
    )
    .contains("--pack"));
    assert!(!tmp.path().join("deep").exists());
}
