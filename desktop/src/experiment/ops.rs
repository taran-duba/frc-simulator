//! The version 2 experiment commands, dispatched from `experiment::operation` before the
//! version 1 comparison commands. Payloads and replies are listed in
//! docs/fidelity/experiment-jobs.md.
use super::jobs::{Lab, TrialFn};
use super::request;
use super::store::{Store, MAX_RECORD};
use super::*;
use anyhow::bail;
use frc_sim::experiment as xp;
use std::sync::OnceLock;

static LAB: OnceLock<Lab> = OnceLock::new();
/// Marks an `E_EXISTS` export refusal whose destination the app kept: the UI confirms and sends
/// `{"id", "replace": true}`, which writes there without a second save dialog.
pub(crate) const REPLACE_READY: &str = "E_REPLACE_READY";
/// The app's library in `~/.fieldlab-frc/experiments` and its job table.
fn lab() -> Result<&'static Lab> {
    if let Some(lab) = LAB.get() {
        return Ok(lab);
    }
    let store = Store::open(home()?.join("experiments"))?;
    let build = std::env::current_exe()
        .ok()
        .and_then(|exe| read(&exe, 512 << 20).ok())
        .map(|bytes| hash(&bytes));
    let trial: TrialFn = Arc::new(xp::simulate);
    Ok(LAB.get_or_init(|| Lab::new(store, trial, build)))
}

/// True for the commands handled here. `experiment_delete` and `experiment_export` are the
/// version 2 commands only with an object payload; the version 1 viewer sends `true` and null.
pub(crate) fn handles(op: &str, data: &Value) -> bool {
    match op {
        "experiment_start" | "experiment_plan" | "experiment_status" | "experiment_cancel"
        | "experiment_list" | "experiment_open" | "experiment_rename" | "experiment_import" => true,
        "experiment_delete" | "experiment_export" => data.is_object(),
        _ => false,
    }
}

/// The current project's season, after the checks that make a job meaningful.
fn season(shared: &Shared, epoch: Option<u64>) -> Result<(Season, Option<String>)> {
    let s = shared.lock().unwrap_or_else(|e| e.into_inner());
    ensure!(
        s.parked.is_none(),
        "E_LESSON exit the lesson first: an experiment runs your project, not the lesson field"
    );
    ensure!(
        s.timing.is_none(),
        "E_BENCHMARK experiments are not available during a performance run"
    );
    if let Some(epoch) = epoch {
        ensure!(
            epoch == s.epoch,
            "E_STALE the project changed after this experiment was set up. Review the setup and start again"
        );
    }
    Ok((s.game.season.clone(), s.pkg.clone()))
}

/// The robots the installed game ships with. A bundled season has no package and none to add.
fn stock(pkg: Option<&str>) -> Result<Vec<Robot>> {
    let Some(pkg) = pkg else { return Ok(vec![]) };
    let bytes = read(&installed(pkg)?.join("season.json"), MAX_RECORD)?;
    Ok(serde_json::from_slice::<Season>(&bytes)?.robots)
}

fn id(data: &Value) -> Result<&str> {
    data["id"]
        .as_str()
        .context("E_ID name the saved experiment with its id")
}

/// Runs one version 2 command against `lab`. `pick` chooses a file for import and export
/// (a dialog in the app).
pub(crate) fn run(
    lab: &Lab,
    shared: &Shared,
    op: &str,
    data: &Value,
    pick: &dyn Fn(bool, &str) -> Result<PathBuf>,
) -> Result<Value> {
    match op {
        "experiment_plan" | "experiment_start" => {
            let mut req = request::parse(data)?;
            let threads = request::threads(req.threads)?;
            let (mut season, pkg) = season(shared, req.epoch)?;
            let stock = if req.full() {
                stock(pkg.as_deref())?
            } else {
                vec![]
            };
            request::line_up(&mut req, &mut season, &stock)?;
            // The project lock is released here: the plan owns its seasons.
            let plan = request::plan(&req, &season)?;
            if op == "experiment_plan" {
                let mut reply = plan.describe();
                reply["threads"] = json!(threads);
                reply["threads_max"] = json!(xp::default_threads());
                return Ok(reply);
            }
            let described = plan.describe();
            let mut reply = lab.start(plan, threads)?;
            reply["plan"] = described;
            Ok(reply)
        }
        "experiment_status" => lab.status(data),
        "experiment_cancel" => lab.cancel(data),
        "experiment_list" => Ok(json!(lab.store.list()?)),
        "experiment_open" => lab.store.open_record(id(data)?),
        "experiment_rename" => {
            let name = data["name"].as_str().context("E_NAME enter the new name")?;
            Ok(json!(lab.store.rename(id(data)?, name)?))
        }
        "experiment_delete" => {
            ensure!(data["confirmed"] == true, "E_CONFIRM confirm the deletion");
            lab.store.delete(id(data)?)?;
            Ok(Value::Null)
        }
        "experiment_export" => {
            let id = id(data)?;
            if data["replace"] == true {
                // The confirmed second step of an export that found a file at the chosen
                // destination: no second dialog, and only that destination.
                let dest = lab.take_export(id).context(
                    "E_EXPORT nothing is waiting to be replaced for this experiment. Export it again",
                )?;
                lab.store.export(id, &dest, true)?;
                return Ok(json!({"id":id,"path":dest}));
            }
            let overwrite = data["overwrite"] == true;
            lab.hold_export(None);
            let dest = pick(true, &format!("experiment-{id}.json"))?;
            match lab.store.export(id, &dest, overwrite) {
                Ok(()) => Ok(json!({"id":id,"path":dest})),
                Err(e) if !overwrite && format!("{e:#}").starts_with("E_EXISTS") => {
                    lab.hold_export(Some((id.to_string(), dest)));
                    bail!("{e:#} [{REPLACE_READY}]")
                }
                Err(e) => Err(e),
            }
        }
        "experiment_import" => {
            let src = if data["comparison"] == true {
                // The version 1 viewer's saved comparison, copied into the library.
                let file = home()?.join("comparison.json");
                ensure!(
                    file.is_file(),
                    "E_MISSING there is no saved version 1 comparison to import"
                );
                file
            } else {
                pick(false, "")?
            };
            let (entry, duplicates) = lab.store.import(&src)?;
            Ok(json!({"entry":entry,"duplicate_of":duplicates}))
        }
        _ => bail!("Unknown experiment command {op}"),
    }
}

/// The app's file dialogs. In the walkthrough build files go to the private home folder.
fn dialog(save: bool, name: &str) -> Result<PathBuf> {
    project_path(if save { name } else { "experiment.json" }, || {
        let dialog = rfd::FileDialog::new().add_filter("Experiment record", &["json"]);
        if save {
            dialog
                .set_title("Export experiment")
                .set_file_name(name)
                .save_file()
                .context("Cancelled")
        } else {
            dialog
                .set_title(format!(
                    "Import experiment (up to {} MiB)",
                    MAX_RECORD >> 20
                ))
                .pick_file()
                .context("Cancelled")
        }
    })
}

pub(crate) fn operation(shared: &Shared, op: &str, data: &Value) -> Result<Value> {
    run(lab()?, shared, op, data, &dialog)
}
