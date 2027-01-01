use super::*;
mod jobs;
mod ops;
mod request;
mod store;
pub(crate) use store::stamp;
#[cfg(test)]
mod tests;

static LOCK: Mutex<()> = Mutex::new(());
const MAX_BYTES: u64 = 32 << 20;

fn trial(p: &Project) -> Result<Value> {
    let mut game = Game::new(p.season.clone(), p.seed, None)?;
    let ticks = p.season.duration();
    for _ in 0..ticks {
        game.step(Input::default());
        ensure!(
            game.conserved(),
            "Piece conservation failed at {}",
            game.tick
        );
        if game.done() {
            break;
        }
    }
    let snap = game.snapshot();
    ensure!(
        snap.done && snap.fault.is_none() && snap.tick == ticks,
        "Run incomplete at {} ticks: {:?}",
        snap.tick,
        snap.fault
    );
    Ok(
        json!({"project":p,"config":hash(&serde_json::to_vec(&p.season)?),
        "snapshot":snap,"events":game.ledger,"ledger":hash(&serde_json::to_vec(&game.ledger)?)}),
    )
}

/// Keys of the original single-key request. Records keep one of them as `key` when they can.
const LEGACY_KEYS: [&str; 5] = ["capacity", "speed", "accel", "fire_ticks", "pickup_ticks"];

/// The project with one robot's settings changed: the slot, the changed project, the key older
/// readers look up and every field that was applied.
///
/// The original request names one profile key and its value. The current one lists every field
/// a parameter owns under `changes`, so one parameter can move two fields together (intake batch
/// and interval, shooter lanes and cycle). Fields are profile fields, except `transfer_ticks`
/// (equipment) and `arm_ticks` (arm.ticks).
fn altered(
    p: &Project,
    data: &Value,
) -> Result<(usize, Project, String, serde_json::Map<String, Value>)> {
    let slot: usize = serde_json::from_value(data["slot"].clone())?;
    let changes = match data["changes"].as_object() {
        Some(map) => map.clone(),
        None => {
            let key = data["key"].as_str().context("Choose a setting")?;
            [(key.to_string(), data["value"].clone())]
                .into_iter()
                .collect()
        }
    };
    ensure!(!changes.is_empty(), "Choose a setting");
    let mut b = p.clone();
    let robot = b.season.robots.get_mut(slot).context("Choose a robot")?;
    let mut profile = serde_json::to_value(&robot.profile)?;
    for (key, value) in &changes {
        // A setting of a mechanism the robot lacks would run two identical matches.
        let needs = match key.as_str() {
            "capacity" | "speed" | "accel" | "yaw_rate" | "grip" | "mass" | "arm_ticks" => None,
            "fire_ticks" | "lanes" => Some((Action::Fire, "shooter")),
            "pickup_ticks" | "pickup_batch" | "transfer_ticks" => Some((Action::Intake, "intake")),
            _ => anyhow::bail!("Unknown setting {key}"),
        };
        if let Some((action, part)) = needs {
            ensure!(
                robot.can(action),
                "{} has no {part}, so changing {key} would not change its run",
                robot.id
            );
        }
        match key.as_str() {
            "accel" if frc_sim::power::Power::of(robot).is_some() => anyhow::bail!(
                "{} drives on its battery and motors, which ignore profile acceleration",
                robot.id
            ),
            "accel" if robot.drivetrain.is_some() => anyhow::bail!(
                "{} uses the force-limited drivetrain, which ignores profile acceleration",
                robot.id
            ),
            "transfer_ticks" => {
                let id = robot.id.clone();
                let equipment = robot.equipment.as_mut().with_context(|| {
                    format!("{id} has no equipment block to hold a handoff time")
                })?;
                equipment.transfer_ticks = serde_json::from_value(value.clone())?;
            }
            "arm_ticks" => {
                let id = robot.id.clone();
                // The arm only moves to place or to climb.
                let used = robot.can(Action::Place) || robot.can(Action::Climb);
                let arm = robot
                    .arm
                    .as_mut()
                    .with_context(|| format!("{id} has no arm"))?;
                ensure!(
                    used,
                    "{id}'s arm is switched off for both placing and climbing, so changing \
                     {key} would not change its run"
                );
                arm.ticks = serde_json::from_value(value.clone())?;
            }
            _ => profile[key.as_str()] = value.clone(),
        }
    }
    robot.profile = serde_json::from_value(profile)?;
    b.season.validate()?;
    // An absent lane or batch count runs as one, so a one written over an absent count is no change.
    let stored = |r: &Robot| {
        let mut r = r.clone();
        r.profile.lanes = r.profile.lanes.or(Some(1));
        r.profile.pickup_batch = r.profile.pickup_batch.or(Some(1));
        serde_json::to_value(&r)
    };
    ensure!(
        stored(&p.season.robots[slot])? != stored(&b.season.robots[slot])?,
        "Choose a different value"
    );
    let key = LEGACY_KEYS
        .into_iter()
        .find(|k| changes.contains_key(*k))
        .or(changes.keys().next().map(String::as_str))
        .unwrap_or_default()
        .to_string();
    Ok((slot, b, key, changes))
}

fn compare(mut p: Project, data: &Value) -> Result<Value> {
    p.human = None;
    p.sandbox = false;
    p.practice_phase = None;
    let (slot, b, key, changes) = altered(&p, data)?;
    // The form's parameter id is kept as a label; a record without one predates shared parameters.
    let parameter = data["parameter"].as_str();
    ensure!(
        parameter.is_none_or(|id| !id.is_empty()
            && id.len() <= 32
            && id.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')),
        "Unknown parameter"
    );
    let build = hash(&read(&std::env::current_exe()?, 512 << 20)?);
    let baseline = trial(&p)?;
    let variant = trial(&b)?;
    let mut record = json!({"version":1,"mode":"timed bots","slot":slot,"key":key,"changes":changes,
        "build":build,"baseline":baseline,"variant":variant});
    if let Some(id) = parameter {
        record["parameter"] = json!(id);
    }
    Ok(record)
}

/// Reads a comparison record and proves its version and checksum before anyone uses it.
fn verified(file: &std::path::Path) -> Result<Value> {
    let mut record: Value = serde_json::from_slice(&read(file, MAX_BYTES)?)?;
    ensure!(record["version"] == 1, "Unknown comparison version");
    let checksum = record
        .as_object_mut()
        .context("Invalid comparison")?
        .remove("checksum")
        .context("Missing comparison checksum")?;
    ensure!(
        checksum == hash(&serde_json::to_vec(&record)?),
        "Comparison changed or damaged. Delete the damaged record before retrying."
    );
    record["checksum"] = checksum;
    Ok(record)
}

pub(super) fn operation(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    // Version 2 jobs and saved experiments. They never take the comparison lock below.
    if ops::handles(op, &data) {
        return ops::operation(shared, op, &data);
    }
    let _guard = LOCK
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Comparison in progress"))?;
    let file = home()?.join("comparison.json");
    if op == "experiment_run" {
        ensure!(
            !file.exists() || data["replace"] == true,
            "Load or delete the existing comparison first"
        );
        let p = {
            let s = shared.lock().unwrap();
            ensure!(
                !s.running && Some(s.epoch) == data["epoch"].as_u64(),
                "Pause and reopen Test a robot"
            );
            s.project()
        };
        let mut record = compare(p, &data)?;
        record["checksum"] = json!(hash(&serde_json::to_vec(&record)?));
        ensure!(
            serde_json::to_vec_pretty(&record)?.len() <= MAX_BYTES as usize,
            "Record exceeds 32 MiB"
        );
        save(&file, &record)?;
        return Ok(record);
    }
    if op == "experiment_delete" {
        ensure!(data == true, "Confirm deletion");
        fs::remove_file(file)?;
        return Ok(Value::Null);
    }
    if !file.exists() && op == "experiment_load" {
        return Ok(Value::Null);
    }
    let record = verified(&file)?;
    match op {
        "experiment_load" => Ok(record),
        "experiment_export" => {
            let dest = project_path("comparison.json", || {
                rfd::FileDialog::new()
                    .set_file_name("comparison.json")
                    .save_file()
                    .context("Cancelled")
            })?;
            save(&dest, &record)?;
            Ok(Value::Null)
        }
        _ => anyhow::bail!("Unknown comparison command"),
    }
}

#[test]
fn comparison_export_roundtrip_and_rejection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut record = compare(range(), &json!({"slot":0,"key":"speed","value":2}))?;
    record["checksum"] = json!(hash(&serde_json::to_vec(&record)?));
    // The export dialog writes the verified record with save(); it must load back equal.
    let file = dir.path().join("comparison.json");
    save(&file, &record)?;
    assert_eq!(verified(&file)?, record);
    let mut edited = record.clone();
    edited["variant"]["snapshot"]["score"] = json!(12345);
    save(&file, &edited)?;
    assert!(verified(&file).unwrap_err().to_string().contains("damaged"));
    let mut old = record;
    old["version"] = json!(2);
    save(&file, &old)?;
    assert!(verified(&file).unwrap_err().to_string().contains("version"));
    fs::write(&file, b"{not json")?;
    assert!(verified(&file).is_err());
    Ok(())
}

#[test]
fn controlled_replay() -> Result<()> {
    let p = range();
    let data = json!({"slot":0,"key":"speed","value":2});
    let out = compare(p.clone(), &data)?;
    assert_eq!(
        out["baseline"]["ledger"],
        trial(&Project {
            human: None,
            ..p.clone()
        })?["ledger"]
    );
    assert_ne!(out["baseline"]["config"], out["variant"]["config"]);
    assert_eq!(out["variant"]["snapshot"]["tick"], 1000);
    assert!(compare(p.clone(), &json!({"slot":0,"key":"speed","value":3.5})).is_err());
    assert!(compare(p, &json!({"slot":0,"key":"capacity","value":-1})).is_err());
    Ok(())
}

/// The synthetic range robot with a three-lane shooter: 12 ticks per cycle, 25 pieces/s in total.
#[cfg(test)]
fn wide() -> Project {
    let mut p = range();
    p.season.robots[0].profile.lanes = Some(3);
    p.season.robots[0].profile.fire_ticks = 12;
    p
}

/// The synthetic range robot with an equipment block that switches one mechanism off.
#[cfg(test)]
fn equipped(intake: bool, shooter: bool) -> Project {
    let mut p = range();
    p.season.robots[0].equipment = Some(
        serde_json::from_value(json!({"intake":intake,"shooter":shooter,"place":false,
            "climb":false,"intake_edge":"Front","intake_width":null,"transfer_ticks":0,
            "elevation_spread":0.0}))
        .unwrap(),
    );
    p.season.validate().unwrap();
    p
}

/// The message a comparison request is refused with.
#[cfg(test)]
fn refusal(p: &Project, data: Value) -> String {
    match altered(p, &data) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("accepted {data}"),
    }
}

#[test]
fn multi_lane_shot_rate_change_applies_the_intended_ticks() -> Result<()> {
    // 75 pieces/s across three lanes is 100 × 3 ÷ 75 = 4 ticks per cycle. The per-lane form
    // this replaces would have sent 100 ÷ 75 = 1 tick for the same entry.
    let data = json!({"slot":0,"parameter":"shot_rate","changes":{"fire_ticks":4}});
    let record = compare(wide(), &data)?;
    assert_eq!(record["version"], 1);
    assert_eq!(record["key"], "fire_ticks");
    assert_eq!(record["parameter"], "shot_rate");
    assert_eq!(record["changes"], json!({"fire_ticks":4}));
    let profile = |arm: &str| record[arm]["project"]["season"]["robots"][0]["profile"].clone();
    assert_eq!(profile("baseline")["fire_ticks"], 12);
    assert_eq!(profile("baseline")["lanes"], 3);
    assert_eq!(profile("variant")["fire_ticks"], 4);
    assert_eq!(profile("variant")["lanes"], 3);
    assert_ne!(record["baseline"]["config"], record["variant"]["config"]);
    // Lanes and the cycle can move together so the total rate is kept.
    let (_, b, key, _) = altered(
        &wide(),
        &json!({"slot":0,"changes":{"lanes":6,"fire_ticks":24}}),
    )?;
    let q = &b.season.robots[0].profile;
    assert_eq!(
        (q.lanes, q.fire_ticks, key.as_str()),
        (Some(6), 24, "fire_ticks")
    );
    Ok(())
}

#[test]
fn batch_intake_change_applies_both_fields() -> Result<()> {
    // 30 pieces/s is three at a time every 10 ticks.
    let data =
        json!({"slot":0,"parameter":"intake_rate","changes":{"pickup_batch":3,"pickup_ticks":10}});
    let (slot, b, key, changes) = altered(&range(), &data)?;
    let q = &b.season.robots[0].profile;
    assert_eq!((slot, q.pickup_batch, q.pickup_ticks), (0, Some(3), 10));
    assert_eq!(key, "pickup_ticks");
    assert_eq!(json!(changes), json!({"pickup_batch":3,"pickup_ticks":10}));
    // Nothing else on the robot moved.
    let mut expected = range();
    expected.season.robots[0].profile.pickup_batch = Some(3);
    expected.season.robots[0].profile.pickup_ticks = 10;
    assert_eq!(json!(b), json!(expected));
    // The batch alone is a change too; the same batch and interval is not.
    assert!(altered(&range(), &json!({"slot":0,"changes":{"pickup_batch":2}})).is_ok());
    let same = refusal(&b, data);
    assert!(same.contains("different value"), "{same}");
    // Out-of-range values are still rejected by season validation.
    assert!(altered(&range(), &json!({"slot":0,"changes":{"pickup_batch":9}})).is_err());
    // The synthetic range robot stores neither count, and the engine runs an absent count as
    // one: writing a one is not a change, alone or beside an unchanged interval.
    let q = &range().season.robots[0].profile;
    assert_eq!((q.lanes, q.pickup_batch), (None, None));
    for data in [
        json!({"slot":0,"changes":{"pickup_batch":1}}),
        json!({"slot":0,"changes":{"lanes":1}}),
        json!({"slot":0,"changes":{"lanes":1,"fire_ticks":q.fire_ticks}}),
        json!({"slot":0,"key":"lanes","value":1}),
    ] {
        let same = refusal(&range(), data);
        assert!(same.contains("different value"), "{same}");
    }
    // Going back to one from a stored higher count is a change.
    assert!(altered(&wide(), &json!({"slot":0,"changes":{"lanes":1}})).is_ok());
    Ok(())
}

#[test]
fn changes_to_a_missing_mechanism_are_rejected() {
    let reject = refusal;
    let no_shooter = equipped(true, false);
    for data in [
        json!({"slot":0,"changes":{"fire_ticks":5}}),
        json!({"slot":0,"changes":{"lanes":2,"fire_ticks":50}}),
        json!({"slot":0,"key":"fire_ticks","value":5}),
    ] {
        let message = reject(&no_shooter, data);
        assert!(message.contains("B1 has no shooter"), "{message}");
    }
    assert!(altered(
        &no_shooter,
        &json!({"slot":0,"changes":{"pickup_ticks":20}})
    )
    .is_ok());
    let no_intake = equipped(false, true);
    for data in [
        json!({"slot":0,"changes":{"pickup_batch":2,"pickup_ticks":20}}),
        json!({"slot":0,"changes":{"transfer_ticks":30}}),
        json!({"slot":0,"key":"pickup_ticks","value":20}),
    ] {
        let message = reject(&no_intake, data);
        assert!(message.contains("B1 has no intake"), "{message}");
    }
    assert!(altered(&no_intake, &json!({"slot":0,"changes":{"fire_ticks":5}})).is_ok());
    // Handoff time lives in the equipment block; arm time needs an arm.
    let (_, b, _, _) = altered(
        &equipped(true, true),
        &json!({"slot":0,"changes":{"transfer_ticks":30}}),
    )
    .unwrap();
    assert_eq!(
        b.season.robots[0]
            .equipment
            .as_ref()
            .unwrap()
            .transfer_ticks,
        30
    );
    let message = reject(&range(), json!({"slot":0,"changes":{"transfer_ticks":30}}));
    assert!(message.contains("no equipment block"), "{message}");
    let message = reject(&range(), json!({"slot":0,"changes":{"arm_ticks":100}}));
    assert!(message.contains("B1 has no arm"), "{message}");
    // An arm is only used to place or to climb; with both off its travel time changes nothing.
    let mut idle = equipped(true, true);
    idle.season.robots[0].arm = Some(
        serde_json::from_value(json!({"reach":0.6,"height":1.0,"lift":0.4,"ticks":150})).unwrap(),
    );
    idle.season.validate().unwrap();
    let message = reject(&idle, json!({"slot":0,"changes":{"arm_ticks":100}}));
    assert!(message.contains("switched off for both"), "{message}");
    idle.season.robots[0].equipment.as_mut().unwrap().climb = true;
    idle.season.validate().unwrap();
    let (_, b, _, _) = altered(&idle, &json!({"slot":0,"changes":{"arm_ticks":100}})).unwrap();
    assert_eq!(b.season.robots[0].arm.as_ref().unwrap().ticks, 100);
    // Only listed fields can change.
    let message = reject(&range(), json!({"slot":0,"changes":{"launch":9}}));
    assert!(message.contains("Unknown setting launch"), "{message}");
    let message = reject(&range(), json!({"slot":0,"changes":{}}));
    assert!(message.contains("Choose a setting"), "{message}");
    assert!(compare(
        range(),
        &json!({"slot":0,"parameter":"Not An Id","changes":{"speed":2}})
    )
    .is_err());
}

#[test]
fn original_request_still_works_and_older_records_still_verify() -> Result<()> {
    let record = compare(range(), &json!({"slot":0,"key":"speed","value":2}))?;
    assert_eq!(record["version"], 1);
    assert_eq!(record["key"], "speed");
    assert_eq!(record["changes"], json!({"speed":2}));
    assert!(record.get("parameter").is_none());
    let speed = &record["variant"]["project"]["season"]["robots"][0]["profile"]["speed"];
    assert_eq!(speed.as_f64(), Some(2.));
    // A record as the previous build wrote it: the same fields without `changes`.
    let mut old = record.clone();
    old.as_object_mut().unwrap().remove("changes");
    let mut fields: Vec<_> = old.as_object().unwrap().keys().cloned().collect();
    fields.sort();
    assert_eq!(
        fields,
        ["baseline", "build", "key", "mode", "slot", "variant", "version"]
    );
    old["checksum"] = json!(hash(&serde_json::to_vec(&old)?));
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("comparison.json");
    save(&file, &old)?;
    assert_eq!(verified(&file)?, old);
    // And one written now, with `changes` and `parameter`.
    let mut new = compare(
        range(),
        &json!({"slot":0,"parameter":"capacity","changes":{"capacity":9}}),
    )?;
    new["checksum"] = json!(hash(&serde_json::to_vec(&new)?));
    save(&file, &new)?;
    assert_eq!(verified(&file)?, new);
    Ok(())
}

/// Findings legacy-1, legacy-2, experiment-1 and files-1: a comparison of every setting the
/// lesson's version 1 form offers, written by this build, imports through the core reader and
/// is described by the setting that changed.
#[test]
fn every_offered_setting_writes_a_comparison_the_library_reads() -> Result<()> {
    use frc_sim::experiment::legacy::{read_record, Record};
    // SYNTHETIC: the range robot with an intake, a three-lane shooter and a climbing arm.
    let mut p = equipped(true, true);
    let robot = &mut p.season.robots[0];
    robot.profile.lanes = Some(3);
    robot.profile.fire_ticks = 12;
    robot.equipment.as_mut().unwrap().climb = true;
    robot.arm = Some(serde_json::from_value(
        json!({"reach":0.6,"height":1.0,"lift":0.4,"ticks":150}),
    )?);
    p.season.validate()?;
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("comparison.json");
    for (parameter, changes, id, label) in [
        ("capacity", json!({"capacity":6}), "capacity", "Capacity"),
        ("speed", json!({"speed":2.5}), "speed", "Top speed"),
        ("accel", json!({"accel":3}), "accel", "Acceleration"),
        ("yaw_rate", json!({"yaw_rate":3}), "yaw_rate", "Turn rate"),
        ("grip", json!({"grip":0.8}), "grip", "Traction"),
        ("mass", json!({"mass":40}), "mass", "Mass"),
        (
            "shot_rate",
            json!({"fire_ticks":4}),
            "shot_rate",
            "Shot rate",
        ),
        (
            "lanes",
            json!({"lanes":6,"fire_ticks":24}),
            "lanes",
            "Shooter lanes",
        ),
        (
            "intake_rate",
            json!({"pickup_batch":3,"pickup_ticks":10}),
            "intake_rate",
            "Intake rate",
        ),
        (
            "pickup_batch",
            json!({"pickup_batch":2}),
            "pickup_batch",
            "Intake batch",
        ),
        (
            "handoff",
            json!({"transfer_ticks":30}),
            "transfer_time",
            "Handoff time",
        ),
        (
            "arm_time",
            json!({"arm_ticks":100}),
            "arm_time",
            "Arm travel time",
        ),
    ] {
        let mut record = compare(
            p.clone(),
            &json!({"slot":0,"parameter":parameter,"changes":changes}),
        )?;
        record["checksum"] = json!(hash(&serde_json::to_vec(&record)?));
        save(&file, &record)?;
        assert_eq!(verified(&file)?, record);
        let read = match read_record(&fs::read(&file)?) {
            Ok(Record::Legacy(r)) => r,
            Ok(_) => panic!("{parameter}: not a legacy record"),
            Err(e) => panic!("{parameter}: {e:#}"),
        };
        assert_eq!(
            (read.parameter.id.as_str(), read.parameter.label.as_str()),
            (id, label),
            "{parameter}"
        );
        assert!(
            !read
                .notes
                .iter()
                .any(|n| n.contains("per lane") || n.contains("seconds")),
            "{parameter}: {:?}",
            read.notes
        );
    }
    Ok(())
}

#[cfg(all(test, feature = "reference"))]
#[test]
fn imported_pair_changes_only_speed() -> Result<()> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../work/draft13");
    let (season, _) = open(&path)?;
    let mut p = Project {
        season,
        package: Some("rebuilt-fuel-study@draft13".into()),
        human: None,
        seed: 42,
        sandbox: false,
        practice_phase: None,
    };
    let record = compare(p.clone(), &json!({"slot":0,"key":"speed","value":3}))?;
    for (key, speed) in [("baseline", 4.), ("variant", 3.)] {
        p.season.robots[0].profile.speed = speed;
        let t = &record[key];
        assert_eq!(t["project"], json!(p));
        let events = t["events"].as_array().unwrap();
        let points: i64 = events
            .iter()
            .filter(|e| {
                e["robot"] == 0
                    && e["side"] == p.season.robots[0].side
                    && matches!(
                        e["kind"].as_str().unwrap().split_whitespace().next(),
                        Some("Entry" | "Place" | "Climb")
                    )
            })
            .map(|e| e["delta"].as_i64().unwrap().max(0))
            .sum();
        println!(
            "{key} {} speed {speed} points {points} score {} ticks {} events {} ledger {}",
            p.season.robots[0].id,
            t["snapshot"]["score"],
            t["snapshot"]["tick"],
            events.len(),
            t["ledger"]
        );
        assert_eq!(t["snapshot"]["tick"], 16600);
        assert!(events
            .iter()
            .any(|e| e["robot"] == 0 && e["kind"] == "Release"));
    }
    Ok(())
}
