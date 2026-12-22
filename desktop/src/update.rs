use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// Checks the GitHub release feed once at launch; installs only after the user agrees.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = check(&app).await {
            eprintln!("update check: {e}");
        }
    });
}

async fn check(app: &AppHandle) -> anyhow::Result<()> {
    let Some(update) = app.updater()?.check().await? else {
        return Ok(());
    };
    let answer = rfd::AsyncMessageDialog::new()
        .set_title("Update available")
        .set_description(format!(
            "Fieldlab FRC {} is available (you have {}). Install it and restart now?",
            update.version, update.current_version
        ))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        .await;
    if answer != rfd::MessageDialogResult::Yes {
        return Ok(());
    }
    update.download_and_install(|_, _| {}, || {}).await?;
    app.restart()
}
