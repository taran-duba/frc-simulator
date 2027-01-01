//! The robot CAD, bench and key operations as the UI calls them. Each test runs in a child
//! process with its own HOME, because they work in the user's library.
use super::*;
use frc_sim::cad::Assembly;
use std::path::Path;
#[path = "../../tests/support/cad.rs"]
mod support;

const ACCESS: &str = "ACCESSaccess0123";
const SECRET: &str = "SECRETsecret4567";

/// True in the child. In the parent it runs the named test again with a private library.
fn child(name: &str) -> bool {
    if std::env::var_os("FIELDLAB_CAD_CHILD").is_some() {
        return true;
    }
    let dir = tempfile::tempdir().unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("cad_tests::{name}"),
            "--include-ignored",
        ])
        .env("HOME", dir.path())
        .env("FIELDLAB_CAD_CHILD", "1")
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let (said, logged) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{said}\n{logged}");
    assert!(said.contains("1 passed"), "{said}");
    for (what, text) in [("output", &said), ("log", &logged)] {
        assert!(
            !text.contains(ACCESS) && !text.contains(SECRET),
            "a key is in the {what}"
        );
    }
    keyless(dir.path());
    false
}
/// No file under here holds a key.
fn keyless(dir: &Path) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.file_type().unwrap().is_symlink() {
            continue;
        }
        if e.file_type().unwrap().is_dir() {
            keyless(&e.path());
            continue;
        }
        let bytes = fs::read(e.path()).unwrap();
        for key in [ACCESS, SECRET] {
            let found = bytes.windows(key.len()).any(|w| w == key.as_bytes());
            assert!(!found, "a key is in {}", e.path().display());
        }
    }
}
fn robot() -> Result<(PathBuf, Assembly)> {
    Ok(support::robot("Test robot").write(&robot_cad::library()?))
}
/// The practice field with a second robot on it.
fn session() -> Shared {
    let s = new_session(false);
    robot_cad::swap(&s, |season| {
        let mut season = season.clone();
        let mut r = season.robots[0].clone();
        r.id = "Second".into();
        r.start[1] += 1.5;
        season.robots.push(r);
        Ok(season)
    })
    .unwrap();
    s
}
fn refusal(r: Result<Value>) -> String {
    format!("{:#}", r.expect_err("this must be refused"))
}
fn wait(what: &str, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{what} took too long"
        );
        thread::sleep(Duration::from_millis(5));
    }
}
fn threads() -> usize {
    // Linux names them; elsewhere the join in `stop` is the evidence.
    fs::read_dir("/proc/self/task").map_or(0, |d| {
        d.flatten()
            .filter(|t| {
                fs::read_to_string(t.path().join("comm")).is_ok_and(|n| n.trim() == "bench")
            })
            .count()
    })
}

#[test]
fn imported_robots_list_open_and_go_on_a_robot() -> Result<()> {
    if !child("imported_robots_list_open_and_go_on_a_robot") {
        return Ok(());
    }
    let s = session();
    let op = |name: &str, data: Value| operation(&s, name, data);
    assert_eq!(op("cad_list", Value::Null)?, json!([]));
    let (dir, a) = robot()?;
    let id = a.id.as_str();
    // Leftovers and damaged folders do not hide a good one.
    let library = robot_cad::library()?;
    fs::create_dir(library.join(".tmpA1b2"))?;
    fs::create_dir(library.join("0123456789abcdef"))?;
    fs::write(library.join("fedcba9876543210"), "a file")?;
    fs::create_dir(library.join("notes"))?;
    let all = op("cad_list", Value::Null)?;
    assert_eq!(all.as_array().unwrap().len(), 1, "{all}");
    assert_eq!(
        (
            &all[0]["id"],
            &all[0]["name"],
            &all[0]["parts"],
            &all[0]["kind"]
        ),
        (
            &json!(id),
            &json!("Test robot"),
            &json!(a.parts.len()),
            &json!("Onshape")
        )
    );
    assert!(all[0]["mass"].as_f64().unwrap() > 20.);
    let day = all[0]["imported"].as_str().unwrap();
    assert!(
        day.len() == 20 && day.starts_with("20") && day.ends_with('Z'),
        "{day}"
    );

    let open = op("cad_open", json!({ "id": id }))?;
    assert_eq!(open["assembly"], json!(a));
    assert!(open["derived"]["cad"]["solids"]
        .as_array()
        .is_some_and(|s| !s.is_empty()));
    assert!(open.get("error").is_none());
    let fresh = op("cad_suggest", json!({ "id": id }))?;
    assert_eq!(open["setup"], fresh);

    // A setup that cannot be used is saved, and says why.
    let mut setup = fresh.clone();
    setup["front"] = setup["up"].clone();
    let saved = op("cad_setup", json!({"id": id, "setup": setup}))?;
    assert!(
        saved["derived"].is_null() && saved["error"].is_string(),
        "{saved}"
    );
    let open = op("cad_open", json!({ "id": id }))?;
    assert_eq!((&open["setup"], &open["error"]), (&setup, &saved["error"]));
    assert!(refusal(op("cad_apply", json!({"id": id, "slot": 0, "skip": []}))).starts_with("E_"));
    let saved = op("cad_setup", json!({"id": id, "setup": fresh}))?;
    assert!(saved["derived"]["findings"].is_array() && saved.get("error").is_none());

    // On a robot.
    let before = s.lock().unwrap().project();
    let info = op(
        "cad_apply",
        json!({"id": id, "slot": 1, "skip": ["/profile/mass"]}),
    )?;
    let r = &info["project"]["season"]["robots"][1];
    assert_eq!(r["cad"]["id"], id);
    assert_eq!(
        json!(before.season.robots[1].profile.mass),
        r["profile"]["mass"]
    );
    assert_eq!(info["epoch"], 3);
    let no = refusal(op(
        "cad_apply",
        json!({"id": id, "slot": 1, "skip": ["/profile/size"]}),
    ));
    assert!(no.contains("size"), "{no}");
    assert!(
        refusal(op("cad_apply", json!({"id": id, "slot": 99, "skip": []}))).starts_with("E_SLOT")
    );

    // The builder may not change its size, and says so in words; anything else is fine.
    let mut edited = info["project"].clone();
    edited["season"]["robots"][1]["profile"]["size"][0] = json!(0.6);
    let no = refusal(op("apply", edited));
    assert!(
        no.starts_with("E_CAD The size of ") && no.contains("take the CAD off"),
        "{no}"
    );
    let mut edited = info["project"].clone();
    edited["season"]["robots"][1]["profile"]["speed"] = json!(2.5);
    op("apply", edited)?;

    op("run", Value::Null)?;
    for (name, data) in [
        ("cad_apply", json!({"id": id, "slot": 1, "skip": []})),
        ("cad_clear", json!({"slot": 1})),
    ] {
        assert_eq!(refusal(op(name, data)), "Pause first");
    }
    op("pause", Value::Null)?;
    let kept = op("cad_clear", json!({"slot": 1}))?;
    let r2 = &kept["project"]["season"]["robots"][1];
    assert!(r2.get("cad").is_none());
    assert_eq!(
        (&r2["profile"]["size"], &r2["profile"]["speed"]),
        (&r["profile"]["size"], &json!(2.5))
    );
    assert!(refusal(op("cad_clear", json!({"slot": 99}))).starts_with("E_SLOT"));

    // A mechanism from it.
    let intake: Vec<u32> = (a.parts.iter())
        .filter(|p| p.path.iter().any(|x| x == "Intake"))
        .map(|p| p.id)
        .collect();
    let piece = op("bench_presets", Value::Null)?["pieces"][0]["piece"].clone();
    let made = op(
        "cad_bench",
        json!({"id": id, "parts": intake, "piece": piece}),
    )?;
    assert_eq!(made["bench"]["rollers"].as_array().unwrap().len(), 2);
    assert!(!made["notes"].as_array().unwrap().is_empty());
    op("bench_check", made["bench"].clone())?;
    assert!(refusal(op(
        "cad_bench",
        json!({"id": id, "parts": [], "piece": piece})
    ))
    .contains("choose"));

    op("cad_remove", json!({ "id": id }))?;
    assert!(!dir.exists());
    assert_eq!(op("cad_list", Value::Null)?, json!([]));
    let left: Vec<_> = fs::read_dir(&library)?
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left.len(), 4, "{left:?}");
    Ok(())
}

#[test]
fn ids_are_never_paths_and_stale_ones_say_so() -> Result<()> {
    if !child("ids_are_never_paths_and_stale_ones_say_so") {
        return Ok(());
    }
    let s = session();
    let (dir, a) = robot()?;
    let outside = home()?.join("0123456789abcdef");
    fs::rename(&dir, &outside)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, robot_cad::library()?.join("0123456789abcdef"))?;
    let absolute = outside.to_string_lossy().into_owned();
    let piece = json!(frc_sim::bench::materials::pieces()[0].piece);
    for id in [
        a.id.as_str(),
        "0123456789abcdef",
        "../0123456789abcdef",
        "..",
        ".",
        "",
        "0123456789ABCDEF",
        "0123456789abcde/",
        &absolute,
    ] {
        for (op, data) in [
            ("cad_open", json!({ "id": id })),
            ("cad_suggest", json!({ "id": id })),
            (
                "cad_setup",
                json!({"id": id, "setup": frc_sim::cad::links::suggest(&a)}),
            ),
            ("cad_apply", json!({"id": id, "slot": 0, "skip": []})),
            ("cad_remove", json!({ "id": id })),
            ("cad_bench", json!({"id": id, "parts": [0], "piece": piece})),
        ] {
            let no = refusal(operation(&s, op, data));
            assert!(no.starts_with("E_CAD"), "{op} {id:?}: {no}");
        }
        assert!(tauri::async_runtime::block_on(robot_cad::robot_mesh(id.into(), false)).is_err());
    }
    for id in [json!(null), json!(5), json!(["a"])] {
        assert!(operation(&s, "cad_open", json!({ "id": id })).is_err());
    }
    assert!(outside.join("assembly.json").is_file());
    Ok(())
}

#[test]
fn the_mesh_comes_as_bytes_and_a_changed_one_is_refused() -> Result<()> {
    if !child("the_mesh_comes_as_bytes_and_a_changed_one_is_refused") {
        return Ok(());
    }
    use tauri::ipc::{InvokeResponseBody, IpcResponse};
    let (dir, a) = robot()?;
    let get = |indices| {
        tauri::async_runtime::block_on(robot_cad::robot_mesh(a.id.clone(), indices))
            .map(|r| r.body().unwrap())
    };
    for (indices, name) in [(false, "positions.bin"), (true, "indices.bin")] {
        let Ok(InvokeResponseBody::Raw(bytes)) = get(indices) else {
            panic!("not bytes")
        };
        assert!(bytes == fs::read(dir.join(name))?);
    }
    fs::write(dir.join("indices.bin"), [0; 12])?;
    assert!(get(true).is_err());
    Ok(())
}

#[test]
fn catalog_search_puts_the_best_match_first() -> Result<()> {
    let s = new_session(false);
    let find = |data: Value| operation(&s, "cad_parts", data).unwrap();
    assert_eq!(find(json!({"query": ""})).as_array().unwrap().len(), 50);
    assert_eq!(
        find(json!({"query": "", "limit": 3}))
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let kraken = find(json!({"query": "kraken x60", "kind": "Motor"}));
    assert_eq!(kraken[0]["id"], "kraken-x60", "{kraken}");
    for p in kraken.as_array().unwrap() {
        assert_eq!(p["kind"], "Motor");
        assert!(p["basis"] == "vendor" || p["basis"] == "estimate");
        assert!(p["source"].is_string() && p.get("wheel").is_none());
    }
    assert_eq!(find(json!({"query": "no such part at all"})), json!([]));
    Ok(())
}

#[test]
fn a_live_bench_waits_for_its_reader_and_ends() -> Result<()> {
    if !child("a_live_bench_waits_for_its_reader_and_ends") {
        return Ok(());
    }
    let s = session();
    let op = |name: &str, data: Value| operation(&s, name, data);
    let read = |max: usize| op("bench_frames", json!({ "max": max })).unwrap();
    assert_eq!(read(10), json!({"frames": [], "done": true}));
    let presets = op("bench_presets", Value::Null)?;
    for key in ["examples", "treads", "pieces", "motors"] {
        assert!(!presets[key].as_array().unwrap().is_empty(), "{key}");
    }
    let bench = &presets["examples"][0];
    op("bench_check", bench.clone())?;
    let mut bad = bench.clone();
    bad["width"] = json!(-1);
    assert!(refusal(op("bench_check", bad.clone())).starts_with("E_BENCH"));
    assert!(op("bench_start", json!({"bench": bad, "seed": 1})).is_err());

    let shape = op("bench_start", json!({"bench": bench, "seed": 1}))?;
    assert!(shape["shape"]["nodes"].as_u64().unwrap() > 0);
    // Left alone it solves no more than half a second ahead.
    // Counted where they are solved: a read makes room, so the run goes on while it is read and
    // a read can return more than were waiting.
    let solved = || bench::SOLVED.load(std::sync::atomic::Ordering::SeqCst);
    wait("the run to fill its half second", || solved() >= 50);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(solved(), 50, "frames solved ahead");
    let ahead = read(200);
    assert!(ahead["frames"].as_array().unwrap().len() >= 49);
    let mut times: Vec<f64> = vec![];
    let mut take = |v: &Value| {
        times.extend(
            v["frames"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["time"].as_f64().unwrap()),
        )
    };
    take(&ahead);
    let mut last = ahead;
    wait("the trial", || {
        assert!(last.get("trial").is_none() || last["done"] == true);
        if last["done"] == true {
            return true;
        }
        last = read(7);
        assert!(last["frames"].as_array().unwrap().len() <= 7);
        take(&last);
        false
    });
    assert!(last["trial"]["pieces"].is_array());
    assert!(
        times.windows(2).all(|t| (t[1] - t[0] - 0.01).abs() < 1e-6),
        "a frame is missing"
    );
    assert_eq!(read(10), json!({"frames": [], "done": true}));

    // A new start takes over, and a stop leaves no thread behind.
    for seed in 0..5 {
        op("bench_start", json!({"bench": bench, "seed": seed}))?;
        assert!(threads() <= 1, "one live run at a time");
    }
    op("bench_stop", Value::Null)?;
    assert_eq!(threads(), 0);
    assert_eq!(read(10), json!({"frames": [], "done": true}));
    op("bench_stop", Value::Null)?;
    // What the closing window does.
    op("bench_start", json!({"bench": bench, "seed": 1}))?;
    wind_down();
    assert_eq!(threads(), 0);
    Ok(())
}

#[test]
fn a_bench_report_runs_behind_and_sets_a_robot() -> Result<()> {
    if !child("a_bench_report_runs_behind_and_sets_a_robot") {
        return Ok(());
    }
    let s = session();
    let op = |name: &str, data: Value| operation(&s, name, data);
    let status = || op("bench_report_status", Value::Null).unwrap();
    assert_eq!(status(), json!({"done": 0, "total": 0}));
    let bench = &op("bench_presets", Value::Null)?["examples"][0];
    for seeds in [json!([]), json!(0), json!(101), json!("5"), json!([-1])] {
        assert!(op("bench_report", json!({"bench": bench, "seeds": seeds})).is_err());
    }
    op("bench_report", json!({"bench": bench, "seeds": 100}))?;
    assert_eq!(status()["total"], 100);
    op("bench_stop", Value::Null)?;
    wait("the cancel", || {
        status()["error"]
            .as_str()
            .is_some_and(|e| e.starts_with("E_BENCH_CANCELLED"))
    });

    op(
        "bench_report",
        json!({"bench": bench, "seeds": (1..=10).collect::<Vec<u32>>()}),
    )?;
    wait("the report", || status().get("report").is_some());
    let done = status();
    assert_eq!((&done["done"], &done["total"]), (&json!(10), &json!(10)));
    let about = |stage: &str, slot: usize| json!({"bench": bench, "report": done["report"], "slot": slot, "stage": stage, "skip": []});
    let found = op("bench_findings", about("Intake", 0))?;
    let first = found[0]["field"].as_str().unwrap().to_owned();
    let info = op("bench_apply", about("Intake", 0))?;
    let robot = &info["project"]["season"]["robots"][0];
    for f in found.as_array().unwrap() {
        let now = robot.pointer(f["field"].as_str().unwrap()).unwrap();
        // The robot keeps single precision.
        let same = match (now.as_f64(), f["value"].as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-6,
            _ => now == &f["value"],
        };
        assert!(same, "{f} became {now}");
    }
    let mut skip = about("Intake", 1);
    skip["skip"] = json!([first]);
    let before = s.lock().unwrap().project().season.robots[1].clone();
    let info = op("bench_apply", skip)?;
    assert_eq!(
        info["project"]["season"]["robots"][1].pointer(&first),
        json!(before).pointer(&first)
    );
    assert!(refusal(op("bench_apply", about("Intake", 99))).starts_with("E_SLOT"));
    assert!(op("bench_apply", about("Nowhere", 0)).is_err());
    Ok(())
}

#[test]
fn benches_save_under_any_name_and_only_in_their_folder() -> Result<()> {
    if !child("benches_save_under_any_name_and_only_in_their_folder") {
        return Ok(());
    }
    let s = new_session(false);
    let op = |name: &str, data: Value| operation(&s, name, data);
    assert_eq!(op("bench_list", Value::Null)?, json!([]));
    let bench = op("bench_presets", Value::Null)?["examples"][0].clone();
    let put = |name: &str, replace: bool| {
        op(
            "bench_save",
            json!({"name": name, "bench": bench, "replace": replace}),
        )
    };
    for name in [
        "Our intake, take 2",
        "../../escape",
        "/etc/passwd",
        "C:\\x",
        "..",
        "ñ 入",
    ] {
        put(name, false)?;
    }
    let all = op("bench_list", Value::Null)?;
    assert_eq!(all.as_array().unwrap().len(), 6);
    assert!(all
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b["name"] == "../../escape" && b["bench"] == bench));
    let dir = home()?.join("benches");
    assert_eq!(fs::read_dir(&dir)?.count(), 6);
    assert_eq!(
        fs::read_dir(home()?)?.count(),
        1,
        "nothing beside the benches folder"
    );
    assert!(refusal(put(" OUR intake, take 2 ", false)).contains("already"));
    assert_eq!(
        put("OUR intake, take 2", true)?.as_array().unwrap().len(),
        6
    );
    for bad in ["", "  ", "a\nb", &"x".repeat(65)] {
        assert!(put(bad, true).is_err());
    }
    // A damaged file hides only itself.
    fs::write(dir.join("broken.json"), "{")?;
    let left = op("bench_delete", json!({"name": "../../escape"}))?;
    assert_eq!(left.as_array().unwrap().len(), 5);
    assert!(refusal(op("bench_delete", json!({"name": "../../escape"}))).contains("not saved"));
    Ok(())
}

#[test]
fn soft_pieces_are_filled_in_and_can_be_turned_off() -> Result<()> {
    if !child("soft_pieces_are_filled_in_and_can_be_turned_off") {
        return Ok(());
    }
    let s = session();
    let op = |name: &str, data: Value| operation(&s, name, data);
    assert_eq!(op("info", Value::Null)?["soft"], false);
    let on = op("soft", json!({"enabled": true}))?;
    assert_eq!(
        (&on["soft"], &on["project"]["season"]["soft_pieces"]),
        (&json!(true), &json!(true))
    );
    assert!(!on["soft_notes"].as_array().unwrap().is_empty());
    let off = op("soft", json!({"enabled": false}))?;
    assert!(off["project"]["season"].get("soft_pieces").is_none());
    assert_eq!(off["soft_notes"], json!([]));
    assert!(op("soft", Value::Null).is_err());
    Ok(())
}

fn ingest(source: &str, paths: Option<Vec<PathBuf>>, link: Option<&str>) -> Result<String, String> {
    tauri::async_runtime::block_on(robot_cad::robot_ingest(
        source.into(),
        paths,
        link.map(Into::into),
        None,
        None,
        None,
    ))
}
#[test]
fn keys_stay_in_the_keychain_through_every_operation() -> Result<()> {
    if !child("keys_stay_in_the_keychain_through_every_operation") {
        return Ok(());
    }
    let s = session();
    let private = |text: String| {
        assert!(!text.contains(ACCESS) && !text.contains(SECRET), "{text}");
        text
    };
    let op = |name: &str, data: Value| match operation(&s, name, data) {
        Ok(v) => private(v.to_string()),
        Err(e) => private(format!("{e:#} {e:?}")),
    };
    let link = "https://team.onshape.com/documents/0123456789abcdef01234567/w/0123456789abcdef01234567/e/0123456789abcdef01234567";
    let zip = home()?.join("robot.zip");
    fs::write(&zip, "not a zip")?;
    assert!(op("onshape_status", Value::Null).contains("false"));
    // Without keys nothing starts.
    for r in [
        ingest("onshape", None, Some(link)),
        ingest("pack", Some(vec![zip.clone()]), None),
    ] {
        assert!(r.unwrap_err().contains("add your Onshape API keys first"));
    }
    op(
        "onshape_keys",
        json!({"access": ACCESS, "secret": SECRET, "host": ""}),
    );
    assert_eq!(
        op("onshape_status", Value::Null),
        r#"{"host":"cad.onshape.com","saved":true}"#
    );
    // The keys are for another host, so the link never gets them.
    let no = private(ingest("onshape", None, Some(link)).unwrap_err());
    assert!(no.contains("Nothing was sent"), "{no}");
    for bad in [
        "",
        "https://evil.example/documents/a/w/b/e/c",
        "file:///etc/passwd",
    ] {
        let no = private(ingest("onshape", None, Some(bad)).unwrap_err());
        assert!(no.contains("Onshape"), "{no}");
    }
    // A file that is not a zip is refused before any call.
    let no = private(ingest("pack", Some(vec![zip]), None).unwrap_err());
    assert!(!no.is_empty());
    private(robot_cad::robot_progress());
    for (name, data) in [
        ("info", Value::Null),
        ("save", Value::Null),
        ("cad_list", Value::Null),
        ("onshape_nothing", json!({"access": ACCESS})),
    ] {
        op(name, data);
    }
    let out = home()?.join("bundle");
    portable::write(&s.lock().unwrap().project(), &out)?;
    keyless(&home()?);
    assert!(op("onshape_forget", Value::Null).contains("false"));
    assert!(ingest("onshape", None, Some(link))
        .unwrap_err()
        .contains("add your"));
    Ok(())
}

#[test]
fn one_import_runs_at_a_time_and_only_takes_its_own_files() -> Result<()> {
    if !child("one_import_runs_at_a_time_and_only_takes_its_own_files") {
        return Ok(());
    }
    // Something else is importing, a field or a robot.
    BUSY.store(true, Ordering::SeqCst);
    let some = |name: &str| Some(vec![home().unwrap().join(name)]);
    assert_eq!(ingest("step", some("a.step"), None).unwrap_err(), "Busy");
    BUSY.store(false, Ordering::SeqCst);
    for (source, paths, why) in [
        ("step", some("a.zip"), "is not one of these: .step, .stp"),
        (
            "solidworks",
            some("a.step"),
            "is not one of these: .fieldlab-robot",
        ),
        ("step", Some(vec![]), "one file at a time"),
        ("step", some("missing.step"), "missing.step"),
        ("floppy", None, "Choose where"),
    ] {
        let no = ingest(source, paths, None).unwrap_err();
        assert!(no.contains(why), "{source}: {no}");
        assert!(
            !BUSY.load(Ordering::SeqCst),
            "the next import must be able to start"
        );
    }
    let left = fs::read_dir(robot_cad::library()?)?.count();
    assert_eq!(left, 0, "a failed import leaves nothing");
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_step_file_imports_and_a_cancelled_one_leaves_nothing() -> Result<()> {
    if !child("a_step_file_imports_and_a_cancelled_one_leaves_nothing") {
        return Ok(());
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let python = root.join(if cfg!(windows) {
        "work/venv/Scripts/python.exe"
    } else {
        "work/venv/bin/python"
    });
    let made = tempfile::tempdir()?;
    let status = std::process::Command::new(python)
        .arg(root.join("tests/robot_step.py"))
        .arg("--write")
        .arg(made.path())
        .stdout(std::process::Stdio::null())
        .status()?;
    ensure!(status.success(), "the STEP file could not be made");
    let step = fs::read_dir(made.path())?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "step"))
        .context("no STEP file")?;
    let library = robot_cad::library()?;
    let count = || fs::read_dir(&library).unwrap().count();

    // Two at once: one is told to wait. The other is cancelled.
    let first = thread::spawn({
        let step = step.clone();
        move || ingest("step", Some(vec![step]), None)
    });
    wait("the start", || {
        robot_cad::robot_progress().contains("Reading")
    });
    assert_eq!(
        ingest("step", Some(vec![step.clone()]), None).unwrap_err(),
        "Busy"
    );
    cancel();
    let no = first.join().unwrap().unwrap_err();
    assert!(no.contains("ancel"), "{no}");
    assert_eq!(count(), 0);

    let id = ingest("step", Some(vec![step.clone()]), None).map_err(anyhow::Error::msg)?;
    assert_eq!(ingest("step", Some(vec![step.clone()]), None).unwrap(), id);
    assert_eq!(count(), 1);
    let s = session();
    let list = operation(&s, "cad_list", Value::Null)?;
    assert_eq!(
        (&list[0]["id"], &list[0]["kind"]),
        (&json!(id), &json!("Step"))
    );

    // D9: "this is a new revision of X" is carried out or refused, never skipped. The file is
    // here already and nobody has touched it, so choosing the earlier robot now still counts.
    let (_, old) = robot()?;
    let revising = |of: &str| {
        tauri::async_runtime::block_on(robot_cad::robot_ingest(
            "step".into(),
            Some(vec![step.clone()]),
            None,
            None,
            None,
            Some(of.into()),
        ))
    };
    assert_eq!(revising(&old.id).map_err(anyhow::Error::msg)?, id);
    let opened = operation(&s, "cad_open", json!({"id": id}))?;
    assert_eq!(opened["revision"]["from"], old.id);
    assert_eq!(opened["setup"]["revises"]["number"], 2);
    // Now it has a setup of its own: a second time is refused, and says why.
    let no = revising(&old.id).unwrap_err();
    assert!(no.contains("already here with a setup of its own"), "{no}");
    let no = revising(&id).unwrap_err();
    assert!(no.contains("the same file"), "{no}");
    Ok(())
}

#[test]
fn a_project_folder_carries_its_robots() -> Result<()> {
    if !child("a_project_folder_carries_its_robots") {
        return Ok(());
    }
    let s = session();
    let (dir, a) = robot()?;
    let id = a.id.as_str();
    for slot in [0, 1] {
        operation(&s, "cad_apply", json!({"id": id, "slot": slot, "skip": []}))?;
    }
    let project = s.lock().unwrap().project();
    let bundle = home()?.join("bundle");
    assert_eq!(portable::write(&project, &bundle)?, Vec::<String>::new());
    let inside = bundle.join("robots").join(id);
    // The user of this computer has a setup of their own, which an import does not replace.
    let setup = operation(&s, "cad_suggest", json!({ "id": id }))?;
    operation(&s, "cad_setup", json!({"id": id, "setup": setup}))?;
    portable::restore(&bundle)?;
    assert!(dir.join("setup.json").is_file());
    // On a computer without it.
    let gone = home()?.join("gone");
    fs::rename(&dir, &gone)?;
    assert_eq!(json!(portable::restore(&bundle)?), json!(project));
    assert_eq!(
        operation(&s, "cad_open", json!({ "id": id }))?["assembly"],
        json!(a)
    );

    // Anything changed, extra or outside is refused and installs nothing.
    fs::remove_dir_all(&dir)?;
    let refused = |what: &str| {
        let e = format!("{:#}", portable::restore(&bundle).err().expect(what));
        assert!(!dir.exists(), "{what}");
        assert_eq!(
            fs::read_dir(robot_cad::library().unwrap()).unwrap().count(),
            0,
            "{what}"
        );
        e
    };
    let mesh = fs::read(inside.join("positions.bin"))?;
    let mut other = mesh.clone();
    other[0] ^= 1;
    fs::write(inside.join("positions.bin"), &other)?;
    assert!(refused("a changed mesh").contains("Damaged robot CAD"));
    fs::write(inside.join("positions.bin"), &mesh)?;
    let manifest = fs::read(inside.join("manifest.json"))?;
    fs::write(inside.join("manifest.json"), [&manifest[..], b" "].concat())?;
    assert!(refused("a changed manifest").contains("Damaged robot CAD"));
    fs::write(inside.join("manifest.json"), &manifest)?;
    let top: Value = load(&bundle.join("manifest.json"))?;
    for bad in ["../gone", "0123456789abcdef", ""] {
        let mut m = top.clone();
        m["robots"][0]["id"] = json!(bad);
        save(&bundle.join("manifest.json"), &m)?;
        assert!(refused(bad).contains("does not use"));
    }
    save(&bundle.join("manifest.json"), &top)?;
    #[cfg(unix)]
    {
        fs::remove_file(inside.join("positions.bin"))?;
        std::os::unix::fs::symlink(gone.join("positions.bin"), inside.join("positions.bin"))?;
        assert!(refused("a link").contains("Damaged robot CAD"));
    }

    // A robot whose CAD is not here still goes along, and the user is told.
    let bare = home()?.join("bare");
    let notes = portable::write(&project, &bare)?;
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("simple solids"), "{notes:?}");
    assert!(!bare.join("robots").join(id).exists());
    assert_eq!(json!(portable::restore(&bare)?), json!(project));
    Ok(())
}

/// Every place in some JSON, as a pointer. Lists count for their first two entries.
fn places(v: &Value, at: String, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => o
            .iter()
            .for_each(|(k, v)| places(v, format!("{at}/{k}"), out)),
        Value::Array(a) => {
            for (i, v) in a.iter().take(2).enumerate() {
                places(v, format!("{at}/{i}"), out)
            }
        }
        _ => {}
    }
    out.push(at);
}
fn junk() -> [Value; 7] {
    [
        Value::Null,
        json!(-1),
        json!(1e39),
        json!(u64::MAX),
        json!("x"),
        json!([]),
        json!({}),
    ]
}

#[test]
fn malformed_requests_are_refused_and_break_nothing() -> Result<()> {
    if !child("malformed_requests_are_refused_and_break_nothing") {
        return Ok(());
    }
    let s = session();
    let op = |name: &str, data: Value| operation(&s, name, data);
    let (_, a) = robot()?;
    let id = a.id.as_str();
    let setup = op("cad_suggest", json!({ "id": id }))?;
    let presets = op("bench_presets", Value::Null)?;
    let bench = &presets["examples"][0];
    op("bench_report", json!({"bench": bench, "seeds": 1}))?;
    let status = || op("bench_report_status", Value::Null).unwrap();
    wait("the report", || status().get("report").is_some());
    let done = |stage: &str| json!({"bench": bench, "report": status()["report"], "slot": 0, "stage": stage, "skip": []});
    let piece = &presets["pieces"][0]["piece"];
    let good = [
        ("cad_open", json!({ "id": id })),
        ("cad_setup", json!({"id": id, "setup": setup})),
        (
            "cad_apply",
            json!({"id": id, "slot": 0, "skip": ["/profile/mass"]}),
        ),
        ("cad_clear", json!({"slot": 0})),
        (
            "cad_parts",
            json!({"query": "neo", "kind": "Motor", "limit": 3}),
        ),
        (
            "cad_bench",
            json!({"id": id, "parts": [16, 17, 18, 20], "piece": piece}),
        ),
        ("bench_check", bench.clone()),
        ("bench_start", json!({"bench": bench, "seed": 1})),
        ("bench_frames", json!({"max": 3})),
        ("bench_report", json!({"bench": bench, "seeds": [1]})),
        ("bench_findings", done("Shooter")),
        ("bench_apply", done("Intake")),
        ("bench_apply", done("Feed")),
        (
            "bench_save",
            json!({"name": "q", "bench": bench, "replace": true}),
        ),
        ("bench_delete", json!({"name": "q"})),
        (
            "onshape_keys",
            json!({"access": ACCESS, "secret": SECRET, "host": "cad.onshape.com"}),
        ),
        ("soft", json!({"enabled": true})),
    ];
    for (name, good) in good {
        let mut all = vec![];
        places(&good, String::new(), &mut all);
        for at in all {
            for bad in junk() {
                let mut data = good.clone();
                *data.pointer_mut(&at).unwrap() = bad.clone();
                let run = std::panic::AssertUnwindSafe(|| drop(op(name, data)));
                assert!(
                    std::panic::catch_unwind(run).is_ok() && !s.is_poisoned(),
                    "{name} {at} {bad}"
                );
                // Whatever was saved can be opened again.
                if name == "cad_setup" {
                    op("cad_open", json!({ "id": id })).with_context(|| format!("{at} {bad}"))?;
                }
            }
        }
    }
    op("bench_stop", Value::Null)?;
    op("info", Value::Null)?;
    assert_eq!(op("cad_list", Value::Null)?.as_array().unwrap().len(), 1);
    Ok(())
}

#[test]
fn a_number_no_file_can_hold_is_refused_before_it_is_saved() -> Result<()> {
    if !child("a_number_no_file_can_hold_is_refused_before_it_is_saved") {
        return Ok(());
    }
    let s = session();
    let op = |name: &str, data: Value| operation(&s, name, data);
    let (_, a) = robot()?;
    let id = a.id.as_str();
    let good = op("cad_suggest", json!({ "id": id }))?;
    // Past single precision: it would be written as null, and the robot could never be opened.
    for field in ["bumper", "weighed"] {
        let mut setup = good.clone();
        setup[field] = json!(1e39);
        let no = refusal(op("cad_setup", json!({"id": id, "setup": setup})));
        assert!(no.starts_with("E_SETUP"), "{no}");
    }
    assert_eq!(op("cad_open", json!({ "id": id }))?["setup"], good);
    let mut bench = op("bench_presets", Value::Null)?["examples"][0].clone();
    bench["width"] = json!(1e39);
    let no = refusal(op("bench_save", json!({"name": "Wide", "bench": bench})));
    assert!(no.starts_with("E_BENCH"), "{no}");
    bench["width"] = json!(0.5);
    let all = op("bench_save", json!({"name": "Wide", "bench": bench}))?;
    assert_eq!(all.as_array().unwrap().len(), 1, "the name is still free");
    Ok(())
}

#[test]
fn a_stop_while_a_run_gets_ready_leaves_no_thread() -> Result<()> {
    if !child("a_stop_while_a_run_gets_ready_leaves_no_thread") {
        return Ok(());
    }
    let ready = |seed| {
        let b = &frc_sim::bench::materials::examples()[0];
        (
            bench::ask(),
            frc_sim::bench::solve::Run::new(b, seed).unwrap(),
        )
    };
    let running =
        |s: &Shared| operation(s, "bench_frames", json!({"max": 1})).unwrap()["done"] == false;
    let s = new_session(false);
    let (asked, run) = ready(1);
    operation(&s, "bench_stop", Value::Null)?;
    bench::go(asked, run)?;
    assert!(!running(&s) && threads() == 0);
    // A newer start wins, whichever of the two is ready first.
    let (old, new) = (ready(1), ready(2));
    bench::go(new.0, new.1)?;
    bench::go(old.0, old.1)?;
    assert!(running(&s));
    // Quitting ends it: Cmd+Q and the restart after an update close no window.
    on_run(&tauri::RunEvent::Exit);
    assert!(!running(&s) && threads() == 0);
    Ok(())
}

#[test]
fn a_copy_of_a_robot_with_cad_keeps_its_size_too() -> Result<()> {
    if !child("a_copy_of_a_robot_with_cad_keeps_its_size_too") {
        return Ok(());
    }
    let s = session();
    let (_, a) = robot()?;
    let info = operation(&s, "cad_apply", json!({"id": a.id, "slot": 0, "skip": []}))?;
    let mut edited = info["project"].clone();
    let mut copy = edited["season"]["robots"][0].clone();
    copy["id"] = json!("Copy");
    copy["start"] = edited["season"]["robots"][1]["start"].clone();
    edited["season"]["robots"][1] = copy;
    operation(&s, "apply", edited.clone())?;
    edited["season"]["robots"][1]["profile"]["size"][2] = json!(0.3);
    let no = refusal(operation(&s, "apply", edited));
    assert!(no.starts_with("E_CAD The size of Copy comes from"), "{no}");
    Ok(())
}

/// The cut list as the app asks for it: a result is tied to what it ran on, a mechanism follows
/// its robot through every revision, and none drops off the list on the way (review D3, D7, D8).
#[test]
fn a_mechanism_goes_through_revisions_to_the_cut_list() -> Result<()> {
    if !child("a_mechanism_goes_through_revisions_to_the_cut_list") {
        return Ok(());
    }
    let s = session();
    let op = |name: &str, data: Value| operation(&s, name, data);
    let lib = robot_cad::library()?;
    let (dir_a, a) = robot()?;
    let parts: Vec<u32> = (a.parts.iter())
        .filter(|p| p.path.join("/").contains("/Intake/"))
        .map(|p| p.id)
        .collect();
    let piece = op("bench_presets", Value::Null)?["game"][0]["piece"].clone();
    let made = op(
        "cad_bench",
        json!({"id": a.id, "parts": parts, "piece": piece}),
    )?;
    assert!(made["origin"]["seen"].is_array());
    let test = |bench: &Value, origin: &Value| -> Value {
        op(
            "bench_report",
            json!({"bench": bench, "origin": origin, "seeds": 10}),
        )
        .unwrap();
        wait("the report", || {
            op("bench_report_status", Value::Null)
                .unwrap()
                .get("report")
                .is_some()
        });
        op("bench_report_status", Value::Null).unwrap()
    };
    let done = test(&made["bench"], &made["origin"]);
    // The engine says what the test ran on: this sketch, this revision, its setup, its surroundings.
    assert_eq!(done["stamp"]["cad"], a.id);
    assert_eq!(done["stamp"]["tries"], 10);
    assert!(done["stamp"]["drawn"].is_string() && done["stamp"]["near"].is_string());
    let save = |bench: &Value, origin: &Value, done: &Value| {
        op(
            "bench_save",
            json!({"name": "Intake", "bench": bench, "replace": true, "origin": origin,
                "report": done["report"], "stamp": done["stamp"]}),
        )
        .unwrap()
    };
    let saved = save(&made["bench"], &made["origin"], &done);
    assert_eq!(saved[0]["stamp"], done["stamp"]);
    let list = |id: &str| op("cad_checklist", json!({"id": id})).unwrap();
    let on_a = list(&a.id);
    assert!(
        done["report"]["success"].as_f64().unwrap() >= 0.9,
        "{}",
        done["report"]
    );
    assert_eq!(on_a["list"]["tested"].as_array().unwrap().len(), 1);
    // Every moving joint of this robot is in its intake and was driven: the list is ready.
    assert_eq!(on_a["list"]["ready"], true, "{}", on_a["text"]);
    // A saved mechanism of another robot does not hold this one back.
    let (_, x) = support::robot_at("Another robot", [0.5, 0., 0.4]).write(&lib);
    let theirs = op(
        "cad_bench",
        json!({"id": x.id, "parts": parts, "piece": piece}),
    )?;
    op(
        "bench_save",
        json!({"name": "Their intake", "bench": theirs["bench"], "replace": true, "origin": theirs["origin"]}),
    )?;
    let with_theirs = list(&a.id);
    assert_eq!(
        with_theirs["list"]["ready"], true,
        "{}",
        with_theirs["text"]
    );
    assert!(!with_theirs["text"]
        .as_str()
        .unwrap()
        .contains("another robot"));
    let text = on_a["text"].as_str().unwrap();
    assert!(!text.contains("out of date"), "{text}");
    assert!(text.contains("simulation result with a range, not a guarantee"));

    // D3: the gear ratio is corrected in step 2 after the test. The test is of another mechanism.
    let (_, setup) = frc_sim::cad::import::open(&dir_a)?;
    let mut changed = setup.clone();
    for j in changed
        .joints
        .iter_mut()
        .filter(|j| j.name.contains("roller"))
    {
        j.ratio = Some(j.ratio.unwrap_or(1.) * 4.);
    }
    frc_sim::cad::import::save_setup(&dir_a, &changed)?;
    let after = list(&a.id);
    let text = after["text"].as_str().unwrap();
    assert!(text.contains("The test on file is out of date"), "{text}");
    assert!(text.contains("setup of this mechanism changed"), "{text}");
    assert_eq!(after["list"]["ready"], false);
    assert_eq!(after["list"]["tested"], json!([]));
    frc_sim::cad::import::save_setup(&dir_a, &setup)?;

    // Two imports revise A. D8: the mechanism goes to the newer one, and the page is told.
    let (_, b) = support::robot_at("Test robot rev B", [0.48, 0., 0.345]).write(&lib);
    let (dir_c, c) = support::robot_at("Test robot rev C", [0.48, 0., 0.35]).write(&lib);
    op("cad_revise", json!({"id": b.id, "from": a.id}))?;
    std::thread::sleep(Duration::from_millis(1100));
    op("cad_revise", json!({"id": c.id, "from": a.id}))?;
    // D7: on C, the mechanism of A is listed, open, until it is brought over.
    let on_c = list(&c.id);
    let text = on_c["text"].as_str().unwrap();
    assert!(
        text.contains("Last worked on in an earlier revision"),
        "{text}"
    );
    assert_eq!(on_c["list"]["ready"], false);
    let f = op("bench_follow", json!({"name": "Intake"}))?;
    assert_eq!(f["robot"], "Test robot rev C");
    assert_eq!(f["origin"]["cad"], c.id);
    let notes = f["notes"].to_string();
    assert!(
        notes.contains("2 imports here are revisions of the same one"),
        "{notes}"
    );
    assert!(notes.contains("Test robot rev B"), "{notes}");

    // A third generation: D revises C. The mechanism saved on A is two back and still listed,
    // and bringing it over goes all the way.
    let (_, d) = support::robot_at("Test robot rev D", [0.48, 0., 0.355]).write(&lib);
    op("cad_revise", json!({"id": d.id, "from": c.id}))?;
    let on_d = list(&d.id);
    let text = on_d["text"].as_str().unwrap();
    assert!(
        text.contains("Last worked on in an earlier revision"),
        "{text}"
    );
    assert_eq!(on_d["list"]["revision"], 3);
    let f = op("bench_follow", json!({"name": "Intake"}))?;
    assert_eq!(f["robot"], "Test robot rev D");
    assert_eq!(f["origin"]["cad"], d.id);
    // The team goes on from the older sibling instead: E revises B. Its list has the mechanism
    // as one to bring over, and bringing it to E gets to E, not to the newest revision there is.
    let (_, e) = support::robot_at("Test robot rev E", [0.48, 0., 0.36]).write(&lib);
    op("cad_revise", json!({"id": e.id, "from": b.id}))?;
    let on_e = list(&e.id);
    assert_eq!(on_e["list"]["mechanisms"][0]["earlier"], true);
    assert_eq!(
        op("bench_follow", json!({"name": "Intake"}))?["robot"],
        "Test robot rev D"
    );
    let to_e = op("bench_follow", json!({"name": "Intake", "to": e.id}))?;
    assert_eq!(to_e["robot"], "Test robot rev E");
    assert_eq!(to_e["origin"]["cad"], e.id);
    // A robot it does not lead to is refused.
    let no = refusal(op("bench_follow", json!({"name": "Intake", "to": a.id})));
    assert!(no.starts_with("E_FOLLOW"), "{no}");
    // The checkers' case: the record of the last step is gone. Asked for E by name, the
    // mechanism must not come back as one for B.
    let record = robot_cad::folder(&e.id)?.join(frc_sim::cad::revise::RECORD);
    let kept = fs::read(&record)?;
    fs::remove_file(&record)?;
    let no = refusal(op("bench_follow", json!({"name": "Intake", "to": e.id})));
    assert!(
        no.starts_with("E_FOLLOW the record of a revision between")
            && no.contains("Make the sketch again"),
        "{no}"
    );
    fs::write(&record, kept)?;
    assert_eq!(
        op("bench_follow", json!({"name": "Intake", "to": e.id}))?["robot"],
        "Test robot rev E"
    );
    // Saved and tested on D, it counts there, and no longer on C.
    assert!(
        f["report"].is_null(),
        "the shape changed, so the old test is gone"
    );
    let done = test(&f["bench"], &f["origin"]);
    assert_eq!(done["stamp"]["cad"], d.id);
    save(&f["bench"], &f["origin"], &done);
    let on_d = list(&d.id);
    let text = on_d["text"].as_str().unwrap();
    assert!(
        !text.contains("earlier revision") && !text.contains("out of date"),
        "{text}"
    );
    let _ = dir_c;
    Ok(())
}

/// E4: a cancelled export is asked to stop and ends by itself, so it can put SolidWorks back.
/// Only one that does not answer in time is ended from outside, and that is told apart.
#[cfg(unix)]
#[test]
fn a_cancelled_exporter_is_asked_to_stop_before_it_is_ended() -> Result<()> {
    use robot_cad::{run_exporter, Exported};
    let dir = tempfile::tempdir()?;
    let stop = dir.path().join("cancel");
    let script = |text: &str| {
        let mut c = std::process::Command::new("sh");
        c.arg("-c")
            .arg(text)
            .arg("sh")
            .arg(&stop)
            .arg(dir.path().join("put-back"));
        c
    };
    let long = Duration::from_secs(20);
    let no = AtomicBool::new(false);
    assert_eq!(
        run_exporter(script("exit 0"), &stop, &no, long)?,
        Exported::Written
    );
    assert_eq!(
        run_exporter(script("exit 5"), &stop, &no, long)?,
        Exported::Failed(Some(5))
    );
    assert!(!stop.exists());
    // A stand-in that does what the exporter does: it sees the file, puts things back, exits 7.
    let polite = "while [ ! -e \"$1\" ]; do sleep 0.05; done; : > \"$2\"; exit 7";
    let yes = AtomicBool::new(true);
    assert_eq!(
        run_exporter(script(polite), &stop, &yes, long)?,
        Exported::Cancelled
    );
    assert!(stop.exists() && dir.path().join("put-back").exists());
    // One that could not put the settings back says so with 8, and that is not a plain cancel.
    assert_eq!(
        run_exporter(script(&polite.replace('7', "8")), &stop, &yes, long)?,
        Exported::NotRestored
    );
    // One that never looks is ended after the wait, and the caller is told it was.
    fs::remove_file(&stop)?;
    let started = Instant::now();
    let ended = run_exporter(script("sleep 30"), &stop, &yes, Duration::from_millis(600))?;
    assert_eq!(ended, Exported::Killed);
    assert!(started.elapsed() < Duration::from_secs(10));
    Ok(())
}

/// E3: the team's own property names are kept, checked, and handed to the exporter as they are.
#[test]
fn the_teams_part_number_properties_are_kept_and_checked() -> Result<()> {
    if !child("the_teams_part_number_properties_are_kept_and_checked") {
        return Ok(());
    }
    let s = new_session(false);
    let op = |name: &str, data: Value| operation(&s, name, data);
    assert_eq!(op("cad_exporter", Value::Null)?["numbers"], json!([]));
    let saved = op(
        "cad_exporter_numbers",
        json!({"numbers": [" FRC PN ", "", "Our No."]}),
    )?;
    assert_eq!(saved["numbers"], json!(["FRC PN", "Our No."]));
    assert_eq!(
        op("cad_exporter", Value::Null)?["numbers"],
        json!(["FRC PN", "Our No."])
    );
    // What could be read as an option of the exporter is refused.
    for bad in [json!(["--out"]), json!(["a\"b"]), json!(["x".repeat(65)])] {
        let no = refusal(op("cad_exporter_numbers", json!({"numbers": bad})));
        assert!(no.starts_with("E_EXPORTER"), "{no}");
    }
    assert_eq!(
        op("cad_exporter", Value::Null)?["numbers"],
        json!(["FRC PN", "Our No."])
    );
    Ok(())
}
