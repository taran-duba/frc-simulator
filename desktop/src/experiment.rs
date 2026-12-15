use super::*;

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

fn compare(mut p: Project, data: &Value) -> Result<Value> {
    let slot: usize = serde_json::from_value(data["slot"].clone())?;
    let key = data["key"].as_str().context("Choose a setting")?;
    ensure!(
        matches!(
            key,
            "capacity" | "speed" | "accel" | "fire_ticks" | "pickup_ticks"
        ),
        "Unknown setting"
    );
    p.human = None;
    p.sandbox = false;
    p.practice_phase = None;
    let mut b = p.clone();
    let robot = b.season.robots.get_mut(slot).context("Choose a robot")?;
    let mut profile = serde_json::to_value(&robot.profile)?;
    profile[key] = data["value"].clone();
    robot.profile = serde_json::from_value(profile)?;
    b.season.validate()?;
    ensure!(
        serde_json::to_value(&p.season.robots[slot].profile)?
            != serde_json::to_value(&b.season.robots[slot].profile)?,
        "Choose a different value"
    );
    let build = hash(&read(&std::env::current_exe()?, 512 << 20)?);
    let baseline = trial(&p)?;
    let variant = trial(&b)?;
    Ok(
        json!({"version":1,"mode":"timed bots","slot":slot,"key":key,"build":build,
        "baseline":baseline,"variant":variant}),
    )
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
