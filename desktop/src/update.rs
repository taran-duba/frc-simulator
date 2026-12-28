use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// Checks the GitHub release feed once at launch; downloads and restarts only when the user agrees.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = check(&app).await {
            eprintln!("update check: {e}");
        }
    });
}

async fn ask(title: &str, text: String) -> bool {
    AsyncMessageDialog::new()
        .set_title(title)
        .set_description(text)
        .set_buttons(MessageButtons::YesNo)
        .show()
        .await
        == MessageDialogResult::Yes
}

async fn check(app: &AppHandle) -> anyhow::Result<()> {
    let Some(update) = app.updater()?.check().await? else {
        return Ok(());
    };
    let question = format!(
        "Fieldlab FRC {} is available (you have {}). Download it now? You can keep working and will be asked before the app restarts.",
        update.version, update.current_version
    );
    if !ask("Update available", question).await {
        return Ok(());
    }
    // From here the user is waiting for an answer, so a failure is shown and not only logged.
    let result = async {
        let bytes = update.download(|_, _| {}, || {}).await?;
        // The download takes minutes on a slow connection. Restarting then without asking would
        // end a match and lose unsaved edits.
        let ready = format!(
            "Fieldlab FRC {} is ready. Install it and restart now? Unsaved changes will be lost. If you choose No, you will be asked again next time you open the app.",
            update.version
        );
        if !ask("Update ready", ready).await {
            return Ok(false);
        }
        update.install(bytes)?;
        anyhow::Ok(true)
    }
    .await;
    match result {
        Ok(true) => app.restart(),
        Ok(false) => Ok(()),
        Err(e) => {
            AsyncMessageDialog::new()
                .set_level(MessageLevel::Error)
                .set_title("Update failed")
                .set_description(format!(
                    "Fieldlab FRC was not updated and still works as before. On a Mac, check that the app is in the Applications folder and not opened from the disk image.\n\n{e}"
                ))
                .show()
                .await;
            Err(e)
        }
    }
}
