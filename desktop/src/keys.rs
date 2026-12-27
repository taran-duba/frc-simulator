//! The user's Onshape API keys. They live in the system keychain and nowhere else: when there is
//! no keychain they are not saved at all. No key is ever returned, logged or put in an error, so
//! nothing here passes on an error whose text could quote one.
use super::*;
use frc_sim::cad::onshape;

const HOST: &str = "cad.onshape.com";

/// One secret text.
pub(super) trait Vault {
    fn get(&self) -> Result<Option<String>>;
    fn set(&self, text: &str) -> Result<()>;
    fn clear(&self) -> Result<()>;
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    access: String,
    secret: String,
    /// The only host they may be sent to.
    host: String,
}

/// macOS Keychain, Windows Credential Manager or the Linux secret service.
#[cfg_attr(test, allow(dead_code))]
struct System;
#[cfg_attr(test, allow(dead_code))]
impl System {
    fn entry() -> Result<keyring::Entry> {
        keyring::Entry::new("Fieldlab FRC", "Onshape API keys").map_err(refused)
    }
}
impl Vault for System {
    fn get(&self) -> Result<Option<String>> {
        match Self::entry()?.get_password() {
            Ok(text) => Ok(Some(text)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(refused(e)),
        }
    }
    fn set(&self, text: &str) -> Result<()> {
        Self::entry()?.set_password(text).map_err(refused)
    }
    fn clear(&self) -> Result<()> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(refused(e)),
        }
    }
}
/// `BadEncoding` holds what was stored, so the error itself is dropped.
fn refused(_: keyring::Error) -> anyhow::Error {
    anyhow::anyhow!(if cfg!(target_os = "linux") {
        "E_KEYS this computer has no password store that Fieldlab can use. Keys are never saved in a plain file. Set up GNOME Keyring or KWallet and unlock it, or export a STEP file from Onshape and import that"
    } else {
        "E_KEYS the system keychain did not allow this. Unlock it, let Fieldlab use it, and try again"
    })
}
#[cfg(not(test))]
pub(super) fn vault() -> impl Vault {
    System
}
/// Tests must never touch the keychain of whoever runs them.
#[cfg(test)]
pub(super) fn vault() -> impl Vault {
    tests::Memory(&tests::SHARED)
}

fn read(v: &dyn Vault) -> Result<Option<Saved>> {
    let Some(text) = v.get()? else {
        return Ok(None);
    };
    // A parse error can quote the text.
    let saved = serde_json::from_str(&text).ok();
    Ok(Some(saved.context(
        "E_KEYS the saved Onshape keys cannot be read. Forget them and enter them again",
    )?))
}
/// What the UI may know.
fn status(v: &dyn Vault) -> Result<Value> {
    let saved = read(v)?;
    Ok(json!({"saved": saved.is_some(), "host": saved.map_or(HOST.into(), |s| s.host)}))
}
/// Checks the form of the keys, not whether Onshape accepts them: that would take a call out of
/// the account's yearly allowance, and the first import says so just as well.
fn store(v: &dyn Vault, data: &Value) -> Result<Value> {
    let field = |name: &str| data[name].as_str().unwrap_or_default().trim().to_owned();
    let (access, secret, name) = (field("access"), field("secret"), field("host"));
    let fine = |k: &str| {
        (8..=256).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_graphic() && b != b':')
    };
    ensure!(
        fine(&access) && fine(&secret) && access != secret,
        "E_KEYS copy both keys from the Onshape developer portal: the access key and the secret key"
    );
    let host = onshape::host(if name.is_empty() { HOST } else { &name })?;
    let text = serde_json::to_string(&Saved {
        access,
        secret,
        host,
    })?;
    v.set(&text)?;
    status(v)
}
/// The keys for one host. A link to any other host never gets them.
pub(super) fn load(v: &dyn Vault, host: &str) -> Result<onshape::Keys> {
    let s = read(v)?.context(
        "E_KEYS add your Onshape API keys first. Fieldlab keeps them in this computer's keychain",
    )?;
    ensure!(
        s.host == host,
        "E_KEYS your saved keys are for {}, but this link goes to {host}. Nothing was sent. Save the keys for {host} to use this link",
        s.host
    );
    Ok(onshape::Keys {
        access: s.access,
        secret: s.secret,
    })
}
/// The host the saved keys belong to, for uploads that have no link yet.
pub(super) fn host(v: &dyn Vault) -> Result<String> {
    Ok(read(v)?.map_or(HOST.into(), |s| s.host))
}
pub(super) fn operation(op: &str, data: Value) -> Result<Value> {
    let v = vault();
    match op {
        "onshape_status" => status(&v),
        "onshape_keys" => store(&v, &data),
        "onshape_forget" => {
            v.clear()?;
            status(&v)
        }
        _ => anyhow::bail!("Unknown command"),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(in crate::keys) static SHARED: Mutex<Option<String>> = Mutex::new(None);
    pub struct Memory<'a>(pub &'a Mutex<Option<String>>);
    impl Vault for Memory<'_> {
        fn get(&self) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn set(&self, text: &str) -> Result<()> {
            *self.0.lock().unwrap() = Some(text.into());
            Ok(())
        }
        fn clear(&self) -> Result<()> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }
    struct Absent;
    impl Vault for Absent {
        fn get(&self) -> Result<Option<String>> {
            Err(refused(keyring::Error::BadEncoding(b"SECRETsecret".into())))
        }
        fn set(&self, _: &str) -> Result<()> {
            self.get().map(drop)
        }
        fn clear(&self) -> Result<()> {
            self.get().map(drop)
        }
    }
    const ACCESS: &str = "ACCESSaccess0123";
    const SECRET: &str = "SECRETsecret4567";
    fn private(text: String) -> String {
        for k in [ACCESS, SECRET, "SECRETsecret"] {
            assert!(!text.contains(k), "{text}");
        }
        text
    }

    #[test]
    fn keys_are_kept_for_one_host_and_never_shown() {
        let store_ = Mutex::new(None);
        let v = Memory(&store_);
        let shown = |r: Result<Value>| match r {
            Ok(v) => private(v.to_string()),
            Err(e) => private(format!("{e:#} {e:?}")),
        };
        assert_eq!(
            shown(status(&v)),
            r#"{"host":"cad.onshape.com","saved":false}"#
        );
        assert!(private(format!("{:#}", load(&v, HOST).unwrap_err())).contains("add your Onshape"));
        for bad in [
            json!({"access": ACCESS, "secret": ""}),
            json!({"access": ACCESS, "secret": ACCESS}),
            json!({"access": ACCESS, "secret": format!("{SECRET}\n{SECRET}")}),
            json!({"access": ACCESS, "secret": SECRET, "host": "evil.example"}),
            json!({"access": ACCESS, "secret": SECRET, "host": "onshape.com.evil.example"}),
            json!({"access": [ACCESS], "secret": {"a": SECRET}}),
            json!(SECRET),
        ] {
            assert!(shown(store(&v, &bad)).starts_with("E_"), "{bad}");
        }
        assert!(store_.lock().unwrap().is_none());
        let ok =
            json!({"access": format!(" {ACCESS} "), "secret": SECRET, "host": "Team.onshape.com"});
        assert_eq!(
            shown(store(&v, &ok)),
            r#"{"host":"team.onshape.com","saved":true}"#
        );
        let keys = load(&v, "team.onshape.com").unwrap();
        assert_eq!((&*keys.access, &*keys.secret), (ACCESS, SECRET));
        private(format!("{keys:?}"));
        let no = private(format!("{:#}", load(&v, HOST).unwrap_err()));
        assert!(no.contains("Nothing was sent"), "{no}");
        // A damaged entry is not quoted back.
        *store_.lock().unwrap() = Some(format!("{{\"access\":\"{ACCESS}\",{SECRET}"));
        assert!(shown(status(&v)).contains("cannot be read"));
        v.clear().unwrap();
        assert!(shown(status(&v)).contains("false"));
    }
    #[test]
    fn without_a_keychain_nothing_is_saved_anywhere() {
        let ok = json!({"access": ACCESS, "secret": SECRET, "host": ""});
        for r in [store(&Absent, &ok), status(&Absent)] {
            let e = private(format!("{0:#} {0:?}", r.unwrap_err()));
            assert!(e.starts_with("E_KEYS"), "{e}");
        }
    }
}
