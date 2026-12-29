//! Tests of experiment jobs and saved experiments. Every season here is SYNTHETIC: built in
//! code from seasons/range.json (itself a synthetic range), not official field data. Each test
//! has its own library folder and job table, so tests run in parallel without sharing state.
use super::jobs::{Lab, TrialFn};
use super::store::{valid_record_id, Store};
use super::*;
use frc_sim::experiment::{self as xp, legacy::read_record, Stop};
use std::path::Path;

/// SYNTHETIC four-robot, two-alliance arena with bot policies, a 6 s match and 18 pieces.
fn arena() -> Season {
    let mut s = serde_json::to_value(range().season).unwrap();
    s["id"] = json!("desk-arena");
    s["manual"] = json!("Synthetic desktop test arena (not an official field)");
    s["phases"] =
        json!([{"id":"drive","ticks":600,"control":"Drive","active":"Both","count_entries":false}]);
    s["blocks"] = json!([]);
    s["targets"] = json!([
        {"id":"blue-basket","side":0,"center":[7,2.5,1],"radius":0.52,"points":3,"return_to":null,"delay":0},
        {"id":"red-basket","side":1,"center":[3,2.5,1],"radius":0.52,"points":3,"return_to":null,"delay":0}
    ]);
    let mut blue = s["robots"][0].clone();
    blue["bot"] =
        json!({"role":"Scorer","speed_scale":0.9,"reaction_ticks":8,"steering_noise":0.05});
    blue["equipment"] = json!({"intake":true,"shooter":true,"place":false,"climb":false,
        "intake_edge":"Front","intake_width":null,"transfer_ticks":10,"elevation_spread":0.04});
    blue["start"] = json!([1, 1.2, 0]);
    let robot = |id: &str, side: usize, start: [f64; 3], role: &str| {
        let mut r = blue.clone();
        r["id"] = json!(id);
        r["side"] = json!(side);
        r["start"] = json!(start);
        r["bot"]["role"] = json!(role);
        r
    };
    s["robots"] = json!([
        blue.clone(),
        robot("R1", 1, [9., 3.8, 3.1], "Scorer"),
        robot("B2", 0, [1., 3.8, 0.], "Hybrid"),
        robot("R2", 1, [9., 1.2, 3.1], "Defender"),
    ]);
    let spawns: Vec<[f64; 3]> = (0..6)
        .flat_map(|i| (0..3).map(move |j| [3.5 + 0.6 * i as f64, 0.6 + 1.9 * j as f64, 0.091]))
        .collect();
    s["piece"]["spawns"] = json!(spawns);
    let season: Season = serde_json::from_value(s).unwrap();
    season.validate().unwrap();
    season
}
fn session() -> Shared {
    let shared = new_session(false);
    shared
        .lock()
        .unwrap()
        .reset(
            Project {
                sandbox: false,
                practice_phase: None,
                season: arena(),
                human: None,
                seed: 42,
                package: None,
            },
            None,
        )
        .unwrap();
    shared
}
fn lab_with(dir: &Path, trial: TrialFn) -> Lab {
    Lab::new(Store::open(dir.join("experiments")).unwrap(), trial, None)
}
fn lab(dir: &Path) -> Lab {
    lab_with(dir, Arc::new(xp::simulate))
}
/// Trials of seeds above `open` wait until the job is cancelled.
fn gated(open: u32) -> TrialFn {
    Arc::new(
        move |season: &Season, seed, slot, cancel: &AtomicBool, keep| {
            if seed > open {
                while !cancel.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(2));
                }
                return Err(Stop::Cancelled);
            }
            xp::simulate(season, seed, slot, cancel, keep)
        },
    )
}
fn no_dialog(_: bool, _: &str) -> Result<PathBuf> {
    anyhow::bail!("no dialog in tests")
}
fn call(lab: &Lab, shared: &Shared, op: &str, data: Value) -> Result<Value> {
    ops::run(lab, shared, op, &data, &no_dialog)
}
fn call_with(lab: &Lab, shared: &Shared, op: &str, data: Value, path: &Path) -> Result<Value> {
    let path = path.to_path_buf();
    ops::run(lab, shared, op, &data, &move |_, _| Ok(path.clone()))
}
fn err(result: Result<Value>) -> String {
    match result {
        Ok(v) => panic!("expected an error, got {v}"),
        Err(e) => format!("{e:#}"),
    }
}
/// Polls until the job leaves queued/running; returns every status seen.
fn wait(lab: &Lab, job: &str) -> Vec<Value> {
    let start = Instant::now();
    let mut seen = vec![];
    loop {
        let s = lab.status(&json!({ "job": job })).unwrap();
        let state = s["state"].as_str().unwrap().to_string();
        seen.push(s);
        if state != "queued" && state != "running" {
            return seen;
        }
        assert!(start.elapsed() < Duration::from_secs(120), "job {job} hung");
        thread::sleep(Duration::from_millis(10));
    }
}
fn wait_until(lab: &Lab, job: &str, completed: u64) {
    let start = Instant::now();
    while lab.status(&json!({ "job": job })).unwrap()["completed"].as_u64() < Some(completed) {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "job {job} stalled"
        );
        thread::sleep(Duration::from_millis(5));
    }
}
fn speed_request(seeds: Value) -> Value {
    json!({"kind":"SingleVariable","slot":0,"parameter":"speed","value":2.0,"seeds":seeds})
}
fn record_file(lab: &Lab, id: &str) -> PathBuf {
    lab.store.dir().join(format!("{id}.json"))
}
fn finished_id(lab: &Lab, shared: &Shared, request: Value) -> String {
    let job = call(lab, shared, "experiment_start", request).unwrap()["job"]
        .as_str()
        .unwrap()
        .to_string();
    let done = wait(lab, &job).pop().unwrap();
    done["record"]["id"]
        .as_str()
        .expect("saved record")
        .to_string()
}

#[test]
fn job_runs_in_background_saves_and_lists_its_record() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let started = call(
        &lab,
        &shared,
        "experiment_start",
        speed_request(json!([1, 2, 3])),
    )?;
    let job = started["job"].as_str().unwrap().to_string();
    assert!(["queued", "running"].contains(&started["state"].as_str().unwrap()));
    assert_eq!(started["total"], 6);
    assert_eq!(
        started["plan"]["changes"][0]["path"],
        "/robots/0/profile/speed"
    );
    let seen = wait(&lab, &job);
    let done = seen.last().unwrap();
    assert_eq!(done["state"], "complete", "{done}");
    assert_eq!(
        (done["completed"].as_u64(), done["total"].as_u64()),
        (Some(6), Some(6))
    );
    assert_eq!(done["record_status"], "Complete");
    assert!(done["failures"].as_array().unwrap().is_empty());
    // Progress never goes backwards.
    let counts: Vec<u64> = seen
        .iter()
        .map(|s| s["completed"].as_u64().unwrap())
        .collect();
    assert!(counts.windows(2).all(|w| w[0] <= w[1]), "{counts:?}");
    let entry = &done["record"];
    let id = entry["id"].as_str().unwrap();
    assert!(valid_record_id(id), "{id}");
    assert_eq!(entry["kind"], "SingleVariable");
    assert_eq!(
        (entry["seeds"].as_u64(), entry["covered"].as_u64()),
        (Some(3), Some(3))
    );
    assert_eq!(entry["primary"], "focus.direct_points");
    assert_eq!(entry["inputs"], "Nominal");
    assert_eq!(entry["legacy"], false);
    // Listed, with the size of the file.
    let list = call(&lab, &shared, "experiment_list", Value::Null)?;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], id);
    assert_eq!(
        list[0]["bytes"].as_u64(),
        Some(fs::metadata(record_file(&lab, id))?.len())
    );
    // Opens verified, and the stored record is exactly what the core engine gives.
    let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
    assert_eq!(
        (open["verified"].as_bool(), open["legacy"].as_bool()),
        (Some(true), Some(false))
    );
    let record = &open["record"];
    assert_eq!(record["status"], "Complete");
    assert_eq!(record["trials"].as_array().unwrap().len(), 6);
    let spec: xp::ExperimentSpec = serde_json::from_value(record["spec"].clone())?;
    let cancel = AtomicBool::new(false);
    let mut options = xp::Options::new(&cancel);
    options.threads = Some(1);
    let direct = xp::run(&spec, &options)?;
    assert_eq!(json!(direct.trials), record["trials"]);
    assert_eq!(json!(direct.summary), record["summary"]);
    // The live project was not changed by the job.
    assert_eq!(
        shared.lock().unwrap().game.season.robots[0].profile.speed,
        3.5
    );
    // A second record lists first (newest saved first).
    let second = finished_id(&lab, &shared, speed_request(json!([4])));
    let list = call(&lab, &shared, "experiment_list", Value::Null)?;
    assert_eq!(list[0]["id"], second.as_str());
    assert_eq!(list[1]["id"], id);
    Ok(())
}

#[test]
fn a_record_keeps_the_run_that_saved_it_and_an_import_has_none() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let shared = session();
    // The same request in two launches: job ids start over, runs do not.
    let launch = || -> Result<(String, String, String)> {
        let lab = lab(dir.path());
        let started = call(&lab, &shared, "experiment_start", speed_request(json!([1])))?;
        let text = |v: &Value| v.as_str().unwrap().to_string();
        let (job, run) = (text(&started["job"]), text(&started["run"]));
        let done = wait(&lab, &job).pop().unwrap();
        assert_eq!(done["record"]["run"], run.as_str());
        Ok((job, run, text(&done["record"]["id"])))
    };
    let (first, second) = (launch()?, launch()?);
    assert_eq!(first.0, second.0);
    assert_ne!(first.1, second.1);
    let lab = lab(dir.path());
    let row = |id: &str| -> Result<Value> {
        let list = call(&lab, &shared, "experiment_list", Value::Null)?;
        Ok(list
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .unwrap()
            .clone())
    };
    assert_eq!(row(&first.2)?["run"], first.1.as_str());
    assert_eq!(row(&second.2)?["run"], second.1.as_str());
    call(
        &lab,
        &shared,
        "experiment_rename",
        json!({"id":first.2,"name":"Renamed"}),
    )?;
    assert_eq!(row(&first.2)?["run"], first.1.as_str());
    let (copy, _) = lab.store.import(&record_file(&lab, &first.2))?;
    assert_eq!(copy.run, None);
    assert!(row(&copy.id)?.get("run").is_none());
    Ok(())
}

#[test]
fn cancel_keeps_only_finished_pairs_and_saves_a_cancelled_record() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab_with(dir.path(), gated(2)), session());
    let mut request = speed_request(json!([1, 2, 3, 4, 5, 6]));
    request["threads"] = json!(1);
    let job = call(&lab, &shared, "experiment_start", request)?["job"]
        .as_str()
        .unwrap()
        .to_string();
    wait_until(&lab, &job, 4);
    // A partial summary over the finished pairs is available while the job runs.
    let running = lab.status(&json!({ "job": job }))?;
    assert_eq!(running["state"], "running");
    assert_eq!(running["partial"]["pairs"], 2);
    assert_eq!(running["partial"]["requested"], 6);
    let asked = Instant::now();
    let reply = call(&lab, &shared, "experiment_cancel", json!({ "job": job }))?;
    assert_eq!(reply["cancel_requested"], true);
    let done = wait(&lab, &job).pop().unwrap();
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "cancel was not prompt"
    );
    assert_eq!(done["state"], "cancelled", "{done}");
    assert_eq!(done["record_status"], "Cancelled");
    assert!(done["message"]
        .as_str()
        .unwrap()
        .contains("2 finished seed"));
    let id = done["record"]["id"].as_str().unwrap();
    let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
    let seeds: Vec<u64> = open["record"]["trials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["seed"].as_u64().unwrap())
        .collect();
    assert_eq!(seeds, [1, 1, 2, 2]);
    assert_eq!(open["record"]["summary"]["pairs"], 2);
    assert_eq!(open["record"]["status"], "Cancelled");
    // Cancelling a finished job changes nothing.
    let again = call(&lab, &shared, "experiment_cancel", json!({ "job": job }))?;
    assert_eq!(again["state"], "cancelled");
    Ok(())
}

#[test]
fn cancel_of_a_real_engine_run_is_prompt() -> Result<()> {
    // The real engine, a longer synthetic match and one worker: cancel lands mid-trial.
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let mut request = speed_request(json!(30));
    request["threads"] = json!(1);
    let job = call(&lab, &shared, "experiment_start", request)?["job"]
        .as_str()
        .unwrap()
        .to_string();
    wait_until(&lab, &job, 3);
    let asked = Instant::now();
    call(&lab, &shared, "experiment_cancel", json!({ "job": job }))?;
    let done = wait(&lab, &job).pop().unwrap();
    let took = asked.elapsed();
    assert!(took < Duration::from_secs(2), "cancel took {took:?}");
    assert_eq!(done["state"], "cancelled", "{done}");
    let covered = done["record"]["covered"].as_u64().unwrap();
    assert!((1..30).contains(&covered), "{done}");
    Ok(())
}

#[test]
fn cancel_before_any_seed_finishes_saves_nothing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab_with(dir.path(), gated(0)), session());
    let job = call(&lab, &shared, "experiment_start", speed_request(json!(5)))?["job"]
        .as_str()
        .unwrap()
        .to_string();
    call(&lab, &shared, "experiment_cancel", json!({ "job": job }))?;
    let done = wait(&lab, &job).pop().unwrap();
    assert_eq!(done["state"], "cancelled");
    assert!(done["record"].is_null());
    assert!(done["message"]
        .as_str()
        .unwrap()
        .contains("Nothing was saved"));
    assert!(call(&lab, &shared, "experiment_list", Value::Null)?
        .as_array()
        .unwrap()
        .is_empty());
    Ok(())
}

#[test]
fn a_second_job_is_refused_while_one_runs_and_the_project_stays_live() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab_with(dir.path(), gated(0)), session());
    let first = call(&lab, &shared, "experiment_start", speed_request(json!(5)))?;
    let job = first["job"].as_str().unwrap().to_string();
    while lab.status(&json!({ "job": job }))?["state"] != "running" {
        thread::sleep(Duration::from_millis(2));
    }
    let refused = err(call(
        &lab,
        &shared,
        "experiment_start",
        speed_request(json!(5)),
    ));
    assert!(
        refused.contains("E_BUSY") && refused.contains(&job),
        "{refused}"
    );
    // The job does not hold the project lock: the live simulation steps and runs meanwhile.
    for _ in 0..20 {
        drop(
            shared
                .try_lock()
                .expect("project lock is free during a job"),
        );
        crate::operation(&shared, "step", Value::Null)?;
    }
    assert_eq!(shared.lock().unwrap().game.tick, 20);
    crate::operation(&shared, "run", Value::Null)?;
    crate::operation(&shared, "pause", Value::Null)?;
    assert_eq!(lab.status(&json!({ "job": job }))?["state"], "running");
    // Once it is cancelled, a new job may start. Status with no job names the newest one.
    call(&lab, &shared, "experiment_cancel", json!({ "job": job }))?;
    wait(&lab, &job);
    let second = call(&lab, &shared, "experiment_start", speed_request(json!(5)))?;
    assert_ne!(second["job"], first["job"]);
    assert_eq!(lab.status(&Value::Null)?["job"], second["job"]);
    let unknown = err(call(
        &lab,
        &shared,
        "experiment_status",
        json!({"job":"job-99"}),
    ));
    assert!(unknown.contains("E_JOB"), "{unknown}");
    call(&lab, &shared, "experiment_cancel", Value::Null)?;
    wait(&lab, second["job"].as_str().unwrap());
    Ok(())
}

#[test]
fn a_panicking_trial_is_reported_with_its_seed_and_the_app_survives() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let trial: TrialFn = Arc::new(|season: &Season, seed, slot, cancel: &AtomicBool, keep| {
        if seed == 2 {
            panic!("synthetic fault injected by the test");
        }
        xp::simulate(season, seed, slot, cancel, keep)
    });
    let (lab, shared) = (lab_with(dir.path(), trial), session());
    let job = call(
        &lab,
        &shared,
        "experiment_start",
        speed_request(json!([1, 2, 3])),
    )?["job"]
        .as_str()
        .unwrap()
        .to_string();
    let done = wait(&lab, &job).pop().unwrap();
    assert_eq!(done["state"], "complete", "{done}");
    assert_eq!(done["record_status"], "Partial");
    let failures = done["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 2, "{failures:?}");
    for f in failures {
        assert_eq!(f["seed"], 2);
        assert!(f["error"]
            .as_str()
            .unwrap()
            .contains("Engine panic: synthetic fault"));
    }
    assert!(done["message"].as_str().unwrap().contains("2 failed trial"));
    let id = done["record"]["id"].as_str().unwrap();
    let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
    assert_eq!(open["record"]["failures"].as_array().unwrap().len(), 2);
    assert_eq!(open["record"]["summary"]["pairs"], 2);
    // The session still works.
    crate::operation(&shared, "step", Value::Null)?;
    Ok(())
}

#[test]
fn a_job_that_cannot_save_fails_with_a_message() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    // The library folder is replaced by a file, so the record cannot be saved.
    let library = lab.store.dir().to_path_buf();
    fs::remove_dir(&library)?;
    fs::write(&library, b"not a folder")?;
    let job = call(&lab, &shared, "experiment_start", speed_request(json!([1])))?["job"]
        .as_str()
        .unwrap()
        .to_string();
    let done = wait(&lab, &job).pop().unwrap();
    assert_eq!(done["state"], "failed", "{done}");
    assert!(
        done["message"].as_str().unwrap().contains("E_WRITE"),
        "{done}"
    );
    Ok(())
}

#[test]
fn open_verifies_and_rejects_a_tampered_record() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let id = finished_id(&lab, &shared, speed_request(json!([1])));
    call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
    let file = record_file(&lab, &id);
    let mut record: Value = serde_json::from_slice(&fs::read(&file)?)?;
    let score = record["trials"][0]["metrics"]["score"][0].as_i64().unwrap();
    record["trials"][0]["metrics"]["score"][0] = json!(score + 3);
    fs::write(&file, serde_json::to_vec_pretty(&record)?)?;
    let rejected = err(call(&lab, &shared, "experiment_open", json!({ "id": id })));
    assert!(
        rejected.contains("E_VERIFY") && rejected.contains("E_CHECKSUM"),
        "{rejected}"
    );
    // Export refuses it too; the list still shows it so it can be deleted.
    let out = dir.path().join("out.json");
    assert!(call_with(
        &lab,
        &shared,
        "experiment_export",
        json!({ "id": id }),
        &out
    )
    .is_err());
    assert!(!out.exists());
    let list = call(&lab, &shared, "experiment_list", Value::Null)?;
    assert_eq!(list[0]["id"], id.as_str());
    // Without its sidecar the row is described from the file, and a damaged file is flagged.
    fs::remove_file(lab.store.dir().join(format!("{id}.meta.json")))?;
    let list = call(&lab, &shared, "experiment_list", Value::Null)?;
    assert_eq!(list[0]["damaged"], true, "{list}");
    assert!(list[0]["error"].as_str().unwrap().contains("E_CHECKSUM"));
    call(
        &lab,
        &shared,
        "experiment_delete",
        json!({"id":id,"confirmed":true}),
    )?;
    assert_eq!(fs::read_dir(lab.store.dir())?.count(), 0);
    Ok(())
}

#[test]
fn rename_changes_the_display_name_and_keeps_verify_passing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let id = finished_id(&lab, &shared, speed_request(json!([1])));
    let original = call(&lab, &shared, "experiment_list", Value::Null)?[0]["name"]
        .as_str()
        .unwrap()
        .to_string();
    let before = fs::read(record_file(&lab, &id))?;
    let renamed = call(
        &lab,
        &shared,
        "experiment_rename",
        json!({"id":id,"name":"  Slower B1, first look  "}),
    )?;
    assert_eq!(renamed["name"], "Slower B1, first look");
    assert_eq!(
        fs::read(record_file(&lab, &id))?,
        before,
        "record bytes unchanged"
    );
    let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
    assert_eq!(open["name"], "Slower B1, first look");
    assert_eq!(open["record"]["spec"]["name"], original.as_str());
    assert!(read_record(&before).is_ok());
    assert_eq!(
        call(&lab, &shared, "experiment_list", Value::Null)?[0]["name"],
        "Slower B1, first look"
    );
    let long = "x".repeat(121);
    for bad in ["", "   ", "two\nlines", long.as_str()] {
        let e = err(call(
            &lab,
            &shared,
            "experiment_rename",
            json!({"id":id,"name":bad}),
        ));
        assert!(e.contains("E_NAME"), "{e}");
    }
    let e = err(call(
        &lab,
        &shared,
        "experiment_rename",
        json!({"id":"20260101-000000-000-00000000","name":"x"}),
    ));
    assert!(e.contains("E_MISSING"), "{e}");
    Ok(())
}

#[test]
fn delete_accepts_only_library_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    // A file outside the library that a traversal would reach.
    let victim = dir.path().join("victim.json");
    fs::write(&victim, b"{}")?;
    let delete = |id: &str| {
        call(
            &lab,
            &shared,
            "experiment_delete",
            json!({"id":id,"confirmed":true}),
        )
    };
    for id in [
        "../victim",
        "../victim.json",
        "/etc/passwd",
        "..",
        "",
        "20261216-153012-345-ab12cd3g",
        "20261216-153012-345-ab12cd3",
        "20261216-153012-345-ab12cd34/../../victim",
        "20261216-153012-345-AB12CD34",
    ] {
        let e = err(delete(id));
        assert!(e.contains("E_ID"), "{id}: {e}");
    }
    assert!(victim.exists());
    let e = err(delete("20261216-153012-345-ab12cd34"));
    assert!(e.contains("E_MISSING"), "{e}");
    // A link with a valid id name is neither followed nor removed.
    #[cfg(unix)]
    {
        let link = lab.store.dir().join("20261216-153012-345-ab12cd34.json");
        std::os::unix::fs::symlink(&victim, &link)?;
        let e = err(delete("20261216-153012-345-ab12cd34"));
        assert!(e.contains("not a regular file"), "{e}");
        assert!(victim.exists() && link.symlink_metadata().is_ok());
        assert!(call(&lab, &shared, "experiment_list", Value::Null)?
            .as_array()
            .unwrap()
            .is_empty());
        fs::remove_file(link)?;
    }
    // A real record is deleted with its sidecar, only when confirmed.
    let id = finished_id(&lab, &shared, speed_request(json!([1])));
    let e = err(call(
        &lab,
        &shared,
        "experiment_delete",
        json!({ "id": id }),
    ));
    assert!(e.contains("E_CONFIRM"), "{e}");
    delete(&id)?;
    assert_eq!(fs::read_dir(lab.store.dir())?.count(), 0);
    assert!(victim.exists());
    Ok(())
}

#[test]
fn export_never_clobbers_without_the_overwrite_flag() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let id = finished_id(&lab, &shared, speed_request(json!([1])));
    let stored = fs::read(record_file(&lab, &id))?;
    let out = dir.path().join("exported.json");
    let export =
        |data: Value, path: &Path| call_with(&lab, &shared, "experiment_export", data, path);
    let reply = export(json!({ "id": id }), &out)?;
    assert_eq!(reply["path"], json!(out));
    assert_eq!(fs::read(&out)?, stored, "export copies the stored bytes");
    // An existing file is kept unless the UI passes overwrite.
    fs::write(&out, b"keep me")?;
    let e = err(export(json!({ "id": id }), &out));
    assert!(e.contains("E_EXISTS"), "{e}");
    assert_eq!(fs::read(&out)?, b"keep me");
    export(json!({"id":id,"overwrite":true}), &out)?;
    assert_eq!(fs::read(&out)?, stored);
    // Not into the library itself, and not over a folder.
    let inside = lab.store.dir().join("copy.json");
    let e = err(export(json!({"id":id,"overwrite":true}), &inside));
    assert!(e.contains("outside"), "{e}");
    let e = err(export(json!({"id":id,"overwrite":true}), dir.path()));
    assert!(e.contains("not a regular file"), "{e}");
    // The version 1 viewer's export (null payload) and delete (true) stay on the old path.
    assert!(!ops::handles("experiment_export", &Value::Null));
    assert!(!ops::handles("experiment_delete", &json!(true)));
    assert!(!ops::handles("experiment_run", &json!({})));
    assert!(!ops::handles("experiment_load", &Value::Null));
    assert!(ops::handles("experiment_delete", &json!({ "id": id })));
    Ok(())
}

#[test]
fn replacing_an_existing_export_asks_for_the_destination_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let id = finished_id(&lab, &shared, speed_request(json!([1])));
    let stored = fs::read(record_file(&lab, &id))?;
    let out = dir.path().join("taken.json");
    fs::write(&out, b"keep me")?;
    let dialogs = std::sync::atomic::AtomicUsize::new(0);
    let pick = |_: bool, _: &str| -> Result<PathBuf> {
        dialogs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(out.clone())
    };
    let export = |data: Value| ops::run(&lab, &shared, "experiment_export", &data, &pick);
    // The first step is still a no-clobber refusal, and it says the destination is kept.
    let e = err(export(json!({ "id": id })));
    assert!(
        e.contains("E_EXISTS") && e.contains(ops::REPLACE_READY),
        "{e}"
    );
    assert_eq!(fs::read(&out)?, b"keep me");
    // A replace for another record, or with nothing pending, writes nothing.
    let e = err(export(
        json!({"id":"20261216-000000-000-00000000","replace":true}),
    ));
    assert!(e.contains("E_EXPORT"), "{e}");
    assert_eq!(fs::read(&out)?, b"keep me");
    // The confirmed replace writes to the kept destination without a second dialog.
    let e = err(export(json!({ "id": id })));
    assert!(e.contains(ops::REPLACE_READY), "{e}");
    let reply = export(json!({"id":id,"replace":true}))?;
    assert_eq!(reply["path"], json!(out));
    assert_eq!(fs::read(&out)?, stored);
    assert_eq!(dialogs.load(std::sync::atomic::Ordering::SeqCst), 2);
    // It is used once.
    let e = err(export(json!({"id":id,"replace":true})));
    assert!(e.contains("E_EXPORT"), "{e}");
    // A cancelled dialog forgets an earlier refusal.
    fs::write(&out, b"again")?;
    err(export(json!({ "id": id })));
    let cancelled = |_: bool, _: &str| -> Result<PathBuf> { anyhow::bail!("Cancelled") };
    err(ops::run(
        &lab,
        &shared,
        "experiment_export",
        &json!({ "id": id }),
        &cancelled,
    ));
    let e = err(export(json!({"id":id,"replace":true})));
    assert!(e.contains("E_EXPORT"), "{e}");
    assert_eq!(fs::read(&out)?, b"again");
    Ok(())
}

#[test]
fn a_library_folder_deleted_while_the_app_runs_comes_back() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (shared, lab) = (session(), lab(dir.path()));
    let stored = fs::read(record_file(
        &lab,
        &finished_id(&lab, &shared, speed_request(json!([1]))),
    ))?;
    fs::remove_dir_all(lab.store.dir())?;
    assert!(lab.store.list()?.is_empty());
    fs::remove_dir_all(lab.store.dir())?;
    lab.store.save(&stored, None, None)?;
    assert_eq!(lab.store.list()?.len(), 1);
    Ok(())
}
#[test]
fn import_stores_a_new_copy_and_rejects_invalid_records() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let id = finished_id(&lab, &shared, speed_request(json!([1, 2])));
    let out = dir.path().join("shared.json");
    call_with(
        &lab,
        &shared,
        "experiment_export",
        json!({ "id": id }),
        &out,
    )?;
    let stored = fs::read(record_file(&lab, &id))?;
    let imported = call_with(&lab, &shared, "experiment_import", json!({}), &out)?;
    let new_id = imported["entry"]["id"].as_str().unwrap();
    assert_ne!(new_id, id);
    assert_eq!(imported["duplicate_of"], json!([id]));
    assert_eq!(
        fs::read(record_file(&lab, &id))?,
        stored,
        "original untouched"
    );
    assert_eq!(fs::read(record_file(&lab, new_id))?, stored);
    call(&lab, &shared, "experiment_open", json!({ "id": new_id }))?;
    // Invalid inputs are refused and add nothing.
    let count = || fs::read_dir(lab.store.dir()).unwrap().count();
    let before = count();
    let bad = dir.path().join("bad.json");
    let mut tampered: Value = serde_json::from_slice(&stored)?;
    tampered["summary"]["pairs"] = json!(1);
    for body in [
        b"{not json".to_vec(),
        b"{}".to_vec(),
        br#"{"version":3,"format":"fieldlab-experiment"}"#.to_vec(),
        serde_json::to_vec(&tampered)?,
    ] {
        fs::write(&bad, &body)?;
        let e = err(call_with(
            &lab,
            &shared,
            "experiment_import",
            json!({}),
            &bad,
        ));
        assert!(e.contains("E_IMPORT"), "{e}");
    }
    for path in [dir.path().join("missing.json"), dir.path().to_path_buf()] {
        let e = err(call_with(
            &lab,
            &shared,
            "experiment_import",
            json!({}),
            &path,
        ));
        assert!(e.contains("E_IMPORT"), "{e}");
    }
    assert_eq!(count(), before);
    // Many imports of one file never collide or overwrite.
    let mut ids = std::collections::BTreeSet::new();
    for _ in 0..20 {
        let reply = call_with(&lab, &shared, "experiment_import", json!({}), &out)?;
        assert!(ids.insert(reply["entry"]["id"].as_str().unwrap().to_string()));
    }
    assert_eq!(
        call(&lab, &shared, "experiment_list", Value::Null)?
            .as_array()
            .unwrap()
            .len(),
        22
    );
    Ok(())
}

#[test]
fn version_one_records_open_through_the_legacy_path() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
    for (file, lane_note) in [
        ("comparison_v1_single_lane.json", false),
        ("comparison_v1_three_lane.json", true),
    ] {
        let imported = call_with(
            &lab,
            &shared,
            "experiment_import",
            json!({}),
            &fixtures.join(file),
        )?;
        let entry = &imported["entry"];
        assert_eq!(entry["legacy"], true, "{entry}");
        assert_eq!(entry["format"], "comparison-v1");
        assert_eq!(
            (entry["seeds"].as_u64(), entry["covered"].as_u64()),
            (Some(1), Some(1))
        );
        assert_eq!(entry["verdict"], "Inconclusive");
        assert!(entry["inputs"].is_null());
        let open = call(&lab, &shared, "experiment_open", json!({"id":entry["id"]}))?;
        assert_eq!(
            (open["legacy"].as_bool(), open["verified"].as_bool()),
            (Some(true), Some(true))
        );
        assert_eq!(open["record"]["legacy"], true);
        assert_eq!(open["original"]["version"], 1);
        let notes = open["record"]["notes"].to_string();
        assert_eq!(notes.contains("lane"), lane_note, "{notes}");
    }
    Ok(())
}

fn head_to_head(
    project: &Season,
    a: &Value,
    b: &Value,
    field: &str,
    stock: &[Robot],
) -> Result<Value> {
    let mut req = request::parse(&json!({"kind":"Archetype","slot":0,"seeds":5,
        "question":"A or B?","baseline":a,"field":field,"robots":[{"slot":0,"robot":b}]}))?;
    let mut season = project.clone();
    request::line_up(&mut req, &mut season, stock)?;
    let request::Plan::Experiment { spec, .. } = request::plan(&req, &season)? else {
        panic!("not an experiment")
    };
    Ok(json!(spec))
}

/// A named build against a named build, alone or with the installed game's other robots: both
/// arms share the field and only the focus robot differs.
#[test]
fn a_head_to_head_request_sets_both_builds_and_the_field() -> Result<()> {
    let stock = arena().robots;
    let mut project = arena();
    project.robots = vec![stock[1].clone()];
    let (mut a, mut b) = (json!(stock[1]), json!(stock[1]));
    a["profile"]["speed"] = json!(2.);
    b["profile"]["speed"] = json!(3.);
    for (field, robots) in [("Solo", 1), ("Full", stock.len())] {
        let spec = head_to_head(&project, &a, &b, field, &stock)?;
        let arm = |k: &str| spec[k]["season"]["robots"].as_array().unwrap().clone();
        let (base, variant) = (arm("baseline"), arm("variant"));
        assert_eq!((base.len(), variant.len()), (robots, robots), "{field}");
        assert_eq!(base[0]["profile"]["speed"], 2.);
        assert_eq!(variant[0]["profile"]["speed"], 3.);
        assert_eq!(base[1..], variant[1..]);
        // Every bot paces the match unless its robot says otherwise.
        assert!(base
            .iter()
            .chain(&variant)
            .all(|r| r["driver"]["pacing"] == true));
        let mut ids: Vec<_> = base.iter().map(|r| r["id"].to_string()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), robots);
    }
    // Moved onto a teammate's place, the teammate takes the one it left: still a full match.
    let mate = stock
        .iter()
        .find(|r| r.side == stock[1].side && r.id != stock[1].id)
        .unwrap();
    for r in [&mut a, &mut b] {
        r["start"] = json!(mate.start);
    }
    // A build with pacing switched off keeps it off.
    b["driver"] = json!({"pacing": false});
    let off = head_to_head(&project, &a, &b, "Solo", &stock)?;
    assert_eq!(
        off["baseline"]["season"]["robots"][0]["driver"]["pacing"],
        true
    );
    assert_eq!(
        off["variant"]["season"]["robots"][0]["driver"]["pacing"],
        false
    );
    b["driver"] = Value::Null;
    let moved = head_to_head(&project, &a, &b, "Full", &stock)?;
    let robots = moved["baseline"]["season"]["robots"].as_array().unwrap();
    assert_eq!(robots.len(), stock.len());
    assert_eq!(robots[0]["start"], json!(mate.start));
    assert!(robots[1..]
        .iter()
        .any(|r| r["start"] == json!(stock[1].start)));
    // On an opponent's place that opponent has nowhere to go, and the request says so.
    let foe = stock.iter().find(|r| r.side != stock[1].side).unwrap();
    for r in [&mut a, &mut b] {
        r["start"] = json!(foe.start);
    }
    let full = head_to_head(&project, &a, &b, "Full", &stock).unwrap_err();
    assert!(full.to_string().contains("E_OVERLAP"), "{full}");
    let alone = head_to_head(&project, &a, &b, "Full", &[])
        .unwrap_err()
        .to_string();
    assert!(alone.starts_with("E_OPPONENTS"), "{alone}");
    Ok(())
}

#[test]
fn archetype_and_alliance_requests_are_validated_and_diffed() -> Result<()> {
    let season = arena();
    let plan = |data: Value| request::plan(&request::parse(&data)?, &season);
    let fail = |data: Value| match plan(data.clone()) {
        Ok(_) => panic!("accepted {data}"),
        Err(e) => format!("{e:#}"),
    };
    let mut robot = serde_json::to_value(&season.robots[0])?;
    robot["profile"]["speed"] = json!(2.5);
    robot["profile"]["capacity"] = json!(3);
    let q = "Does a slower, smaller-hopper B1 change the margin?";
    let archetype = plan(json!({"kind":"Archetype","slot":0,"seeds":5,"question":q,
        "robots":[{"slot":0,"robot":robot}]}))?;
    let d = archetype.describe();
    let paths: Vec<&str> = d["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        ["/robots/0/profile/capacity", "/robots/0/profile/speed"]
    );
    assert_eq!(d["changes"][1]["baseline"], 3.5);
    assert_eq!(d["changes"][1]["variant"], 2.5);
    assert_eq!(d["primary"], "match.margin");
    assert_eq!(d["seeds"], json!([1, 2, 3, 4, 5]));
    assert_eq!(d["trials"], 10);
    assert!(d["held_constant"].as_array().unwrap().len() > 1);
    // The same change as single edits.
    let edits = plan(
        json!({"kind":"Archetype","slot":0,"seeds":[7],"question":q,"edits":[
        {"slot":0,"path":"/profile/speed","value":2.5},{"slot":0,"path":"/profile/capacity","value":3}]}),
    )?;
    assert_eq!(edits.describe()["changes"], d["changes"]);
    // Refusals, each with its reason.
    let base = |extra: Value| {
        let mut r = json!({"kind":"Archetype","slot":0,"seeds":5,"question":q});
        for (k, v) in extra.as_object().unwrap() {
            r[k] = v.clone();
        }
        r
    };
    let one = json!([{"slot":0,"robot":robot}]);
    let cases = [
        (
            json!({"kind":"Archetype","slot":0,"seeds":5,"robots":one}),
            "E_QUESTION",
        ),
        (base(json!({})), "E_REQUEST"),
        (
            base(json!({"edits":[{"slot":1,"path":"/profile/speed","value":2.0}]})),
            "E_ARCHETYPE",
        ),
        (
            base(json!({"edits":[{"slot":0,"path":"/profile/speed","value":3.5}]})),
            "E_IDENTICAL",
        ),
        (
            base(json!({"robots":[{"slot":0,"robot":{"id":"X"}}]})),
            "E_ROBOT",
        ),
        (
            base(json!({"edits":[{"slot":0,"path":"/nothing/here","value":1}]})),
            "E_EDIT",
        ),
        (
            base(json!({"edits":[{"slot":0,"path":"","value":1}]})),
            "E_EDIT",
        ),
        (
            base(json!({"edits":[{"slot":0,"path":"/profile/speed","value":"fast"}]})),
            "E_EDIT",
        ),
        (
            base(json!({"edits":[{"slot":0,"path":"/profile/speed","value":-1}]})),
            "E_SEASON",
        ),
        (
            base(json!({"edits":[{"slot":9,"path":"/profile/speed","value":2}]})),
            "E_SLOT",
        ),
        (
            base(json!({"robots":[{"slot":0,"robot":robot},{"slot":0,"robot":robot}]})),
            "E_REQUEST",
        ),
        (base(json!({"parameter":"speed","robots":one})), "E_REQUEST"),
        (base(json!({"seeds":7,"robots":one})), "E_SEEDS"),
        (base(json!({"seeds":[1,1],"robots":one})), "E_SEEDS"),
        (
            base(json!({"seeds":(1..=101).collect::<Vec<u32>>(),"robots":one})),
            "E_SEEDS",
        ),
        (base(json!({"seeds":"ten","robots":one})), "E_SEEDS"),
        (base(json!({"robots":one,"extra":1})), "E_REQUEST"),
        (base(json!({"slot":8,"robots":one})), "E_SLOT"),
        (json!({"kind":"Nonsense","slot":0,"seeds":5}), "E_REQUEST"),
        (
            json!({"kind":"SingleVariable","slot":0,"seeds":5,"parameter":"speed","value":2.0,
                "edits":[{"slot":0,"path":"/profile/speed","value":2}]}),
            "E_REQUEST",
        ),
        (
            json!({"kind":"SingleVariable","slot":0,"seeds":5,"parameter":"speed"}),
            "E_VALUE",
        ),
        (
            json!({"kind":"SingleVariable","slot":0,"seeds":5,"parameter":"speed","value":3.5}),
            "E_NOCHANGE",
        ),
        (
            json!({"kind":"SingleVariable","slot":0,"seeds":5,"parameter":"warp","value":3.5}),
            "E_PARAMETER",
        ),
    ];
    for (data, code) in cases {
        let e = fail(data.clone());
        assert!(e.contains(code), "{data}: expected {code}, got {e}");
    }
    // Alliance: several robots may change; the focus robot keeps its alliance.
    let alliance = plan(
        json!({"kind":"Alliance","slot":0,"seeds":[1,2],"question":"Does a faster partner help?",
        "edits":[{"slot":2,"path":"/profile/speed","value":3.0},{"slot":3,"path":"/bot/role","value":"Scorer"}]}),
    )?;
    let d = alliance.describe();
    let paths: Vec<&str> = d["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["/robots/2/profile/speed", "/robots/3/bot/role"]);
    assert_eq!(d["name"], "Alliance variant: B2, R2");
    let e = fail(
        json!({"kind":"Alliance","slot":0,"seeds":[1],"question":"q",
        "edits":[{"slot":0,"path":"/side","value":1},{"slot":0,"path":"/start","value":[9.0,2.5,3.1]}]}),
    );
    assert!(e.contains("E_ALLIANCE"), "{e}");
    Ok(())
}

#[test]
fn alliance_job_runs_with_the_margin_headline() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let epoch = shared.lock().unwrap().epoch;
    let request = |epoch: u64| {
        json!({"kind":"Alliance","slot":0,"seeds":[1,2],"epoch":epoch,
            "question":"Does a faster partner help?",
            "edits":[{"slot":2,"path":"/profile/speed","value":3.0}]})
    };
    let stale = err(call(&lab, &shared, "experiment_start", request(epoch + 1)));
    assert!(stale.contains("E_STALE"), "{stale}");
    let started = call(&lab, &shared, "experiment_start", request(epoch))?;
    let done = wait(&lab, started["job"].as_str().unwrap()).pop().unwrap();
    assert_eq!(done["state"], "complete", "{done}");
    assert_eq!(done["record"]["kind"], "Alliance");
    assert_eq!(done["record"]["primary"], "match.margin");
    let open = call(
        &lab,
        &shared,
        "experiment_open",
        json!({"id":done["record"]["id"]}),
    )?;
    assert_eq!(
        open["record"]["changes"][0]["path"],
        "/robots/2/profile/speed"
    );
    Ok(())
}

#[test]
fn sensitivity_job_saves_a_verified_sweep() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let request = json!({"kind":"Sensitivity","slot":0,"seeds":[1,2],"parameter":"speed",
        "values":[3.5,2.0,1.0]});
    let plan = call(&lab, &shared, "experiment_plan", request.clone())?;
    assert_eq!(plan["trials"], 6);
    assert_eq!(plan["effective"], json!([3.5, 2.0, 1.0]));
    assert_eq!(plan["primary"], "focus.direct_points");
    let started = call(&lab, &shared, "experiment_start", request)?;
    assert!(started["partial"].is_null());
    let done = wait(&lab, started["job"].as_str().unwrap()).pop().unwrap();
    assert_eq!(done["state"], "complete", "{done}");
    let entry = &done["record"];
    assert_eq!(entry["format"], "fieldlab-sweep");
    assert_eq!(entry["kind"], "Sensitivity");
    assert!(entry["verdict"].is_null());
    assert_eq!(entry["covered"], 2);
    assert!(entry["best"].is_number());
    let open = call(&lab, &shared, "experiment_open", json!({"id":entry["id"]}))?;
    assert_eq!(open["record"]["points"].as_array().unwrap().len(), 3);
    // Sweep limits are the core's: 2 to 9 distinct values, at most 30 seeds.
    let thirty_one: Vec<u32> = (1..=31).collect();
    for (data, code) in [
        (
            json!({"kind":"Sensitivity","slot":0,"seeds":[1],"parameter":"speed","values":[3.5]}),
            "E_VALUES",
        ),
        (
            json!({"kind":"Sensitivity","slot":0,"seeds":thirty_one,"parameter":"speed","values":[3.5,2.0]}),
            "E_SEEDS",
        ),
        (
            json!({"kind":"Sensitivity","slot":0,"seeds":[1],"parameter":"speed","values":[3.5,2.0],"metric":"nope"}),
            "E_METRIC",
        ),
        (
            json!({"kind":"Sensitivity","slot":0,"seeds":[1],"parameter":"speed"}),
            "E_VALUES",
        ),
    ] {
        let e = err(call(&lab, &shared, "experiment_plan", data.clone()));
        assert!(e.contains(code), "{data}: expected {code}, got {e}");
    }
    Ok(())
}

#[test]
fn worker_threads_never_exceed_the_core_default() -> Result<()> {
    let cap = xp::default_threads();
    assert_eq!(request::threads(None)?, cap);
    assert_eq!(request::threads(Some(1))?, 1);
    assert_eq!(request::threads(Some(10_000))?, cap);
    assert!(request::threads(Some(0))
        .unwrap_err()
        .to_string()
        .contains("E_THREADS"));
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab_with(dir.path(), gated(0)), session());
    let mut request = speed_request(json!(5));
    request["threads"] = json!(64);
    let started = call(&lab, &shared, "experiment_start", request)?;
    assert_eq!(started["threads"].as_u64(), Some(cap as u64));
    let plan = call(&lab, &shared, "experiment_plan", speed_request(json!(5)))?;
    assert_eq!(plan["threads_max"].as_u64(), Some(cap as u64));
    call(&lab, &shared, "experiment_cancel", Value::Null)?;
    wait(&lab, started["job"].as_str().unwrap());
    Ok(())
}

#[test]
fn lessons_are_refused() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    crate::operation(&shared, "lesson", json!(false))?;
    let e = err(call(
        &lab,
        &shared,
        "experiment_start",
        speed_request(json!(5)),
    ));
    assert!(e.contains("E_LESSON"), "{e}");
    crate::operation(&shared, "end_lesson", Value::Null)?;
    call(&lab, &shared, "experiment_plan", speed_request(json!(5)))?;
    Ok(())
}

#[test]
fn record_ids_are_strict() {
    for ok in [
        "20261216-153012-345-ab12cd34",
        "00000000-000000-000-00000000",
    ] {
        assert!(valid_record_id(ok), "{ok}");
    }
    for bad in [
        "20261216-153012-345-ab12cd3",
        "20261216-153012-345-ab12cd345",
        "20261216_153012-345-ab12cd34",
        "2026121a-153012-345-ab12cd34",
        "20261216-153012-345-ab12cd3G",
        "../../../../../../../../../x",
    ] {
        assert!(!valid_record_id(bad), "{bad}");
    }
}

/// A trial function that counts how many trials run at once and keeps the highest count.
fn counting(peak: Arc<std::sync::atomic::AtomicUsize>) -> TrialFn {
    let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    Arc::new(
        move |season: &Season, seed, slot, cancel: &AtomicBool, keep| {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            // Long enough that every worker the pool started overlaps with the others.
            thread::sleep(Duration::from_millis(15));
            let run = xp::simulate(season, seed, slot, cancel, keep);
            active.fetch_sub(1, Ordering::SeqCst);
            run
        },
    )
}

#[test]
fn trials_running_at_once_never_exceed_the_thread_cap() -> Result<()> {
    let cap = xp::default_threads();
    for (asked, allowed) in [(json!(64), cap), (json!(1), 1)] {
        let dir = tempfile::tempdir()?;
        let peak = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (lab, shared) = (lab_with(dir.path(), counting(peak.clone())), session());
        let mut request = speed_request(json!([1, 2, 3, 4, 5, 6]));
        request["threads"] = asked;
        let job = call(&lab, &shared, "experiment_start", request)?["job"]
            .as_str()
            .unwrap()
            .to_string();
        let done = wait(&lab, &job).pop().unwrap();
        assert_eq!(done["state"], "complete", "{done}");
        assert_eq!(done["threads"].as_u64(), Some(allowed as u64));
        let seen = peak.load(Ordering::SeqCst);
        assert!(
            (1..=allowed).contains(&seen),
            "{seen} trials ran at once with a cap of {allowed}"
        );
    }
    Ok(())
}

#[test]
fn cancelled_sweep_keeps_whole_seeds_and_verifies() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab_with(dir.path(), gated(1)), session());
    let request = json!({"kind":"Sensitivity","slot":0,"seeds":[1,2,3],"parameter":"speed",
        "values":[3.5,2.0],"threads":1});
    let job = call(&lab, &shared, "experiment_start", request)?["job"]
        .as_str()
        .unwrap()
        .to_string();
    // Seed-major order: both values of seed 1 finish, then seed 2 waits for the cancel.
    wait_until(&lab, &job, 2);
    call(&lab, &shared, "experiment_cancel", json!({ "job": job }))?;
    let done = wait(&lab, &job).pop().unwrap();
    assert_eq!(done["state"], "cancelled", "{done}");
    assert_eq!(done["record_status"], "Cancelled");
    assert_eq!(done["record"]["format"], "fieldlab-sweep");
    assert_eq!(
        (
            done["record"]["seeds"].as_u64(),
            done["record"]["covered"].as_u64()
        ),
        (Some(3), Some(1))
    );
    let open = call(
        &lab,
        &shared,
        "experiment_open",
        json!({"id":done["record"]["id"]}),
    )?;
    assert_eq!(open["record"]["status"], "Cancelled");
    for point in open["record"]["points"].as_array().unwrap() {
        let seeds: Vec<u64> = point["trials"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["seed"].as_u64().unwrap())
            .collect();
        assert_eq!(seeds, [1]);
    }
    Ok(())
}

#[test]
fn list_rebuilds_a_stale_row_and_keeps_the_display_name() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let id = finished_id(&lab, &shared, speed_request(json!([1, 2])));
    call(
        &lab,
        &shared,
        "experiment_rename",
        json!({"id":id,"name":"Kept name"}),
    )?;
    let file = record_file(&lab, &id);
    let stored = fs::read(&file)?;
    // Rewritten compactly: the same record, verified, but a different file size.
    let compact = serde_json::to_vec(&serde_json::from_slice::<Value>(&stored)?)?;
    assert_ne!(compact.len(), stored.len());
    fs::write(&file, &compact)?;
    let row = &call(&lab, &shared, "experiment_list", Value::Null)?[0];
    assert_eq!(row["name"], "Kept name", "{row}");
    assert_eq!(row["bytes"].as_u64(), Some(compact.len() as u64));
    assert_eq!(row["sha256"], hash(&compact).as_str());
    // An edited record of another size no longer lists with its cached verdict.
    let mut edited: Value = serde_json::from_slice(&stored)?;
    edited["summary"]["pairs"] = json!(1);
    let mut edited = serde_json::to_vec_pretty(&edited)?;
    edited.push(b'\n');
    assert!(edited.len() != stored.len() && edited.len() != compact.len());
    fs::write(&file, &edited)?;
    let row = &call(&lab, &shared, "experiment_list", Value::Null)?[0];
    assert_eq!(row["damaged"], true, "{row}");
    assert!(
        row["error"].as_str().unwrap().contains("E_CHECKSUM"),
        "{row}"
    );
    Ok(())
}

#[test]
fn fidelity_parameters_plan_and_unusable_ones_are_refused_with_the_reason() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    // Robot 0 of the synthetic arena intakes and never misses: intake success can be swept, a
    // retry delay could change nothing, so neither a sweep nor one setting is planned or started.
    let ok = json!({"kind":"Sensitivity","slot":0,"seeds":[1,2],"parameter":"intake_success",
        "values":[1.0,0.8]});
    let plan = call(&lab, &shared, "experiment_plan", ok)?;
    assert_eq!(plan["effective"], json!([1.0, 0.8]));
    for data in [
        json!({"kind":"Sensitivity","slot":0,"seeds":[1,2],"parameter":"intake_retry",
            "values":[0.0,0.5]}),
        json!({"kind":"SingleVariable","slot":0,"seeds":[1,2],"parameter":"intake_retry",
            "value":0.5}),
    ] {
        for op in ["experiment_plan", "experiment_start"] {
            let e = err(call(&lab, &shared, op, data.clone()));
            assert!(
                e.contains("E_UNAVAILABLE intake_retry") && e.contains("never miss"),
                "{op} {data}: {e}"
            );
        }
    }
    // Nothing was started.
    assert!(lab.status(&Value::Null)?.is_null());
    Ok(())
}

/// Robot 0 of the arena, with a different top speed.
fn slower() -> Value {
    let mut robot = json!(arena().robots[0]);
    robot["profile"]["speed"] = json!(1.5);
    robot
}
fn range_request(seeds: u32, variant: Option<Value>) -> Value {
    let robots: Vec<Value> = variant
        .into_iter()
        .map(|r| json!({"slot":0,"robot":r}))
        .collect();
    let seeds: Vec<u32> = (1..=seeds).collect();
    json!({"kind":"Range","slot":0,"name":"Our range","seeds":seeds,"robots":robots})
}
const LEVELS: usize = 4;

#[test]
fn a_range_of_two_designs_runs_saves_lists_and_reopens() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (lab, shared) = (lab(dir.path()), session());
    let mut request = range_request(5, Some(slower()));
    request["labels"] = json!(["Fast", "Slow"]);
    request["question"] = json!("Which drivetrain?");
    let plan = call(&lab, &shared, "experiment_plan", request.clone())?;
    assert_eq!(plan["trials"], 5 * 2 * LEVELS);
    assert_eq!(plan["levels"].as_array().unwrap().len(), LEVELS);
    let started = call(&lab, &shared, "experiment_start", request)?;
    assert_eq!(started["total"], 5 * 2 * LEVELS);
    let done = wait(&lab, started["job"].as_str().unwrap()).pop().unwrap();
    assert_eq!(done["state"], "complete", "{done}");
    assert_eq!(done["completed"], 5 * 2 * LEVELS);
    let id = done["record"]["id"].as_str().unwrap();
    let list = call(&lab, &shared, "experiment_list", Value::Null)?;
    let row = &list[0];
    assert_eq!(
        (&row["kind"], &row["name"], &row["question"]),
        (
            &json!("Range"),
            &json!("Our range"),
            &json!("Which drivetrain?")
        )
    );
    assert_eq!(row["run"], done["record"]["run"]);
    assert!(row["verdict"].is_null(), "a range has no verdict of A or B");
    let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
    let record = &open["record"];
    assert_eq!(open["verified"], true);
    assert_eq!(record["robot"], json!(["Fast", "Slow"]));
    assert_eq!(row["order"], record["order"]);
    // The app adds nothing to what the engine finds for the same designs and seeds.
    let mut spec: xp::range::RangeSpec = serde_json::from_value(record["spec"].clone())?;
    assert_eq!(spec.seeds, [1, 2, 3, 4, 5]);
    spec.name = "Rerun".into();
    let idle = AtomicBool::new(false);
    let again = xp::range::run_range(&spec, &xp::Options::new(&idle))?;
    assert_eq!(record["levels"], json!(again.levels));
    assert_eq!(record["order"], json!(again.order));
    assert_eq!(record["statements"], json!(again.statements));
    // Renaming and exporting treat it like any other experiment.
    call(
        &lab,
        &shared,
        "experiment_rename",
        json!({"id":id,"name":"Renamed"}),
    )?;
    let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
    assert_eq!(open["name"], "Renamed");
    let out = dir.path().join("range.json");
    call_with(
        &lab,
        &shared,
        "experiment_export",
        json!({ "id": id }),
        &out,
    )?;
    assert!(matches!(
        read_record(&fs::read(&out)?)?,
        xp::legacy::Record::Range(_)
    ));
    Ok(())
}

#[test]
fn a_cancelled_range_keeps_whole_seeds_or_nothing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let shared = session();
    let lab_a = lab_with(dir.path(), gated(2));
    let job = call(&lab_a, &shared, "experiment_start", range_request(6, None))?["job"]
        .as_str()
        .unwrap()
        .to_string();
    wait_until(&lab_a, &job, 2 * LEVELS as u64);
    call(&lab_a, &shared, "experiment_cancel", json!({ "job": job }))?;
    let done = wait(&lab_a, &job).pop().unwrap();
    assert_eq!(done["state"], "cancelled", "{done}");
    let row = &done["record"];
    assert_eq!(row["status"], "Cancelled");
    assert_eq!((&row["seeds"], &row["covered"]), (&json!(6), &json!(2)));
    let other = tempfile::tempdir()?;
    let lab_b = lab_with(other.path(), gated(0));
    let job = call(&lab_b, &shared, "experiment_start", range_request(2, None))?["job"]
        .as_str()
        .unwrap()
        .to_string();
    call(&lab_b, &shared, "experiment_cancel", json!({ "job": job }))?;
    let done = wait(&lab_b, &job).pop().unwrap();
    assert_eq!(done["state"], "cancelled", "{done}");
    assert!(done["record"].is_null());
    assert!(lab_b.store.list()?.is_empty());
    Ok(())
}

#[test]
fn a_range_request_takes_one_or_two_whole_robots() -> Result<()> {
    let season = arena();
    let plan = |data: Value| request::plan(&request::parse(&data)?, &season);
    let refused = |data: Value| match plan(data) {
        Ok(_) => panic!("accepted"),
        Err(e) => format!("{e:#}"),
    };
    let with = |key: &str, value: Value| {
        let mut r = range_request(3, None);
        r[key] = value;
        r
    };
    assert_eq!(plan(range_request(3, None))?.total(), 3 * LEVELS);
    assert_eq!(plan(range_request(3, Some(slower())))?.total(), 6 * LEVELS);
    assert!(refused(with("parameter", json!("speed"))).contains("E_REQUEST"));
    assert!(refused(with("labels", json!(["one", "two"]))).contains("E_RANGE"));
    let two = json!([{"slot":0,"robot":slower()},{"slot":1,"robot":slower()}]);
    assert!(refused(with("robots", two)).contains("two designs"));
    let same = json!(season.robots[0]);
    assert!(refused(range_request(3, Some(same))).contains("E_IDENTICAL"));
    assert!(refused(range_request(31, None)).contains("E_SEEDS"));
    // The first design may be a saved robot too, alone on the field.
    let mut alone = range_request(3, Some(slower()));
    let mut first = slower();
    first["profile"]["speed"] = json!(3.);
    alone["baseline"] = first;
    alone["field"] = json!("Solo");
    let (mut req, mut solo) = (request::parse(&alone)?, season.clone());
    request::line_up(&mut req, &mut solo, &season.robots)?;
    let request::Plan::Range { spec, .. } = request::plan(&req, &solo)? else {
        panic!("not a range")
    };
    assert_eq!(spec.baseline.robots.len(), 1);
    assert_eq!(spec.baseline.robots[0].profile.speed, 3.);
    let variant = spec.variant.unwrap();
    assert_eq!(variant.robots[0].profile.speed, 1.5);
    assert_eq!(
        variant.robots[0].driver.as_ref().and_then(|d| d.pacing),
        Some(true)
    );
    Ok(())
}

/// Advice on the game comes from the matches the run played anyway: no extra match, and the
/// saved record holds nothing it would not hold otherwise.
#[test]
fn a_run_reports_what_its_own_matches_showed_about_the_game() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let played = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = played.clone();
    let lab = lab_with(
        dir.path(),
        Arc::new(
            move |season: &Season, seed, slot, cancel: &AtomicBool, keep| {
                count.fetch_add(1, Ordering::Relaxed);
                xp::simulate(season, seed, slot, cancel, keep)
            },
        ),
    );
    // A goal nobody can score in is what the matches should show.
    let shared = session();
    {
        let mut s = shared.lock().unwrap();
        let mut project = s.project();
        let mut attic = project.season.targets[0].clone();
        attic.id = "attic".into();
        attic.center = [5., 4.5, 3.];
        attic.radius = 0.2;
        project.season.targets.push(attic);
        s.reset(project, None)?;
    }
    for (request, matches) in [
        (speed_request(json!([1, 2])), 4),
        (range_request(2, None), 2 * LEVELS),
    ] {
        played.store(0, Ordering::Relaxed);
        let id = finished_id(&lab, &shared, request);
        assert_eq!(played.load(Ordering::Relaxed), matches);
        let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
        assert_eq!(open["advice"]["matches"], 2, "{}", open["advice"]);
        // The same two matches, played again here, give the same advice.
        let record = &open["record"];
        let season: Season = serde_json::from_value(
            record
                .pointer("/spec/baseline/season")
                .unwrap_or(&record["spec"]["baseline"])
                .clone(),
        )?;
        let games: Vec<Game> = [1, 2]
            .map(|seed| {
                let mut g = Game::new(season.clone(), seed, None).unwrap();
                while !g.done() {
                    g.step(Input::default());
                }
                g
            })
            .into();
        let seen: Vec<_> = games
            .iter()
            .map(|g| frc_sim::advice::Played { ledger: &g.ledger })
            .collect();
        let expected = json!(frc_sim::advice::matches(&season, &seen));
        assert_eq!(open["advice"]["found"], expected);
        assert!(expected.to_string().contains("attic"), "{expected}");
        // Renaming keeps it.
        call(
            &lab,
            &shared,
            "experiment_rename",
            json!({"id":id,"name":"Kept"}),
        )?;
        let open = call(&lab, &shared, "experiment_open", json!({ "id": id }))?;
        assert_eq!(open["advice"]["matches"], 2);
        assert!(!fs::read_to_string(record_file(&lab, &id))?.contains("\"advice\""));
    }
    // An imported copy was not run here, so nothing is claimed about its matches.
    let id = lab.store.list()?[0]["id"].as_str().unwrap().to_string();
    let copy = dir.path().join("copy.json");
    fs::copy(record_file(&lab, &id), &copy)?;
    let (entry, _) = lab.store.import(&copy)?;
    let open = call(&lab, &shared, "experiment_open", json!({ "id": entry.id }))?;
    assert!(open.get("advice").is_none());
    Ok(())
}
