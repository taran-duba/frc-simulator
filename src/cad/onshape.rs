//! Onshape: reads an assembly with its mates, masses and materials, and downloads its STEP.
//!
//! The mates come from the assembly definition, the geometry from a STEP export of the same
//! assembly. Calls are few and counted, because Onshape plans allow a fixed number a year. A
//! SolidWorks Pack and Go zip goes the long way round: uploaded to the user's own account,
//! converted there, read back like any assembly, and removed.
//!
//! Endpoint names in comments are `operationId`s in https://cad.onshape.com/api/openapi, checked
//! against revision v17 on December 27, 2026. No part of this has run against the live service;
//! tests/onshape.rs runs it against a mock built from that description.
use super::{Definition, Source, SourceKind};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

mod assembly;
mod client;
mod quantity;
use assembly::{Answer, Bom, FeatureList, Masses, MateValues, Model};
pub use client::Client;
use client::{encode, is_step, pause, status, stop};

/// Most Part Studios asked for masses, and most subassemblies asked for mate limits, in one
/// import. The smallest Onshape plans allow 2,500 calls a year; a robot full of vendor parts can
/// hold hundreds of Part Studios. Parts beyond this get a mass from their volume and material.
const MASS_CALLS: usize = 60;
const LIMIT_CALLS: usize = 30;
/// Most assemblies opened to find the top one in a converted Pack and Go.
const PACK_CALLS: usize = 20;
/// Longest wait for Onshape to convert a file, and the longest gap between looks.
const CONVERT_LIMIT: Duration = Duration::from_secs(30 * 60);
const CONVERT_GAP: Duration = Duration::from_secs(30);
/// Largest STEP file accepted, bytes.
const STEP_LIMIT: u64 = 2 << 30;
const TEMPORARY: &str = "Fieldlab import (temporary)";

/// An Onshape API key pair. Its Debug prints nothing of either.
#[derive(Clone)]
pub struct Keys {
    pub access: String,
    pub secret: String,
}
impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys(private)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Workspace,
    Version,
    Microversion,
}
impl At {
    fn letter(self) -> &'static str {
        match self {
            At::Workspace => "w",
            At::Version => "v",
            At::Microversion => "m",
        }
    }
}
/// One tab of an Onshape document.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub host: String,
    pub document: String,
    pub at: At,
    /// Workspace, version or microversion id.
    pub id: String,
    pub element: String,
    /// `parameter=value;...`, as Onshape encodes it inside the link.
    pub configuration: Option<String>,
    /// Name of the zip this document was made from, when it is to be deleted after use. Only
    /// `convert_pack` sets it, so nothing here can delete a document the user made.
    temporary: Option<String>,
}
impl Link {
    pub fn url(&self) -> String {
        let mut url = format!(
            "https://{}/documents/{}/{}/{}/e/{}",
            self.host,
            self.document,
            self.at.letter(),
            self.id,
            self.element
        );
        if let Some(c) = &self.configuration {
            url.push_str(&format!("?configuration={}", encode(c)));
        }
        url
    }
    pub fn temporary(&self) -> bool {
        self.temporary.is_some()
    }
    fn path(&self, kind: &str) -> String {
        let at = self.at.letter();
        format!(
            "/{kind}/d/{}/{at}/{}/e/{}",
            self.document, self.id, self.element
        )
    }
    fn configuration(&self) -> Vec<(&'static str, &str)> {
        self.configuration
            .iter()
            .map(|c| ("configuration", c.as_str()))
            .collect()
    }
}

/// Checks an Onshape address and returns it in lower case. Keys go to no other kind of host.
pub fn host(name: &str) -> Result<String> {
    let name = name.trim().to_ascii_lowercase();
    let team = name.strip_suffix(".onshape.com").unwrap_or_default();
    ensure!(
        !team.is_empty()
            && team.len() < 100
            && team.split('.').all(|label| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            }),
        "E_ONSHAPE_HOST that is not an Onshape address. Use cad.onshape.com, or your team's own address ending in .onshape.com"
    );
    Ok(name)
}

/// Reads a link copied from the browser. It cannot tell an assembly tab from a Part Studio tab,
/// because the link looks the same; `fetch` does.
pub fn parse_link(url: &str) -> Result<Link> {
    const FORM: &str = "Open the assembly tab in Onshape and copy the whole address, which looks like https://cad.onshape.com/documents/.../w/.../e/...";
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some((s, rest)) if ["https", "http"].contains(&&*s.to_ascii_lowercase()) => rest,
        _ => url,
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut parts = address.split('/').filter(|p| !p.is_empty());
    let host = host(parts.next().unwrap_or_default())
        .map_err(|_| anyhow!("E_ONSHAPE_LINK that is not an Onshape link. {FORM}"))?;
    ensure!(
        parts.next() == Some("documents"),
        "E_ONSHAPE_LINK that Onshape link does not open a document. {FORM}"
    );
    // Older links have a /d/ before the document id.
    let parts: Vec<&str> = parts.collect();
    let parts = parts.strip_prefix(&["d"]).unwrap_or(&parts);
    let [document, at, id, "e", element, ..] = *parts else {
        bail!("E_ONSHAPE_LINK that link opens a whole document, not one tab. {FORM}")
    };
    let at = match at {
        "w" => At::Workspace,
        "v" => At::Version,
        "m" => At::Microversion,
        _ => bail!("E_ONSHAPE_LINK that Onshape link is not complete. {FORM}"),
    };
    ensure!(
        [document, id, element].iter().all(|i| is_id(i)),
        "E_ONSHAPE_LINK part of that Onshape link is missing or cut off. {FORM}"
    );
    let configuration = query
        .split('&')
        .find_map(|p| p.strip_prefix("configuration="))
        .map(decode)
        .transpose()?
        .filter(|c| !c.is_empty() && c != "default");
    Ok(Link {
        host,
        document: document.to_ascii_lowercase(),
        at,
        id: id.to_ascii_lowercase(),
        element: element.to_ascii_lowercase(),
        configuration,
        temporary: None,
    })
}
fn is_id(s: &str) -> bool {
    s.len() == 24 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
/// Undoes one layer of percent-encoding. The configuration inside is itself encoded, so a plus
/// stays a plus.
fn decode(s: &str) -> Result<String> {
    let bad = || {
        anyhow!("E_ONSHAPE_LINK the configuration in that Onshape link cannot be read. Copy the address again")
    };
    let mut out = vec![];
    let mut rest = s.as_bytes();
    while let [b, tail @ ..] = rest {
        rest = tail;
        if *b == b'%' {
            let hex = tail.get(..2).and_then(|h| std::str::from_utf8(h).ok());
            out.push(
                hex.and_then(|h| u8::from_str_radix(h, 16).ok())
                    .ok_or_else(bad)?,
            );
            rest = &tail[2..];
        } else {
            out.push(*b);
        }
    }
    let text = String::from_utf8(out).map_err(|_| bad())?;
    ensure!(!text.chars().any(char::is_control), bad());
    Ok(text)
}

/// What an import brought back.
#[derive(Debug)]
pub struct Fetched {
    pub step: PathBuf,
    pub definition: Definition,
    /// Calls that count against the account's yearly limit.
    pub calls: u32,
    /// Plain sentences on what was left out.
    pub notes: Vec<String>,
}

/// Downloads the assembly a link opens. A document made by `convert_pack` is deleted afterwards,
/// whether or not this works. The last progress line gives the call count and any notes; use
/// `Client::fetch` to get those as data.
pub fn fetch(
    keys: &Keys,
    link: &Link,
    work: &Path,
    progress: &dyn Fn(&str),
    cancel: &AtomicBool,
) -> Result<(PathBuf, Definition)> {
    let got = Client::new(keys, &link.host)?.fetch(link, work, progress, cancel)?;
    let mut last = format!("Used {} Onshape API calls.", got.calls);
    for note in &got.notes {
        last.push(' ');
        last.push_str(note);
    }
    progress(&last);
    Ok((got.step, got.definition))
}
/// Uploads a SolidWorks Pack and Go zip to the user's Onshape account, has it converted, and
/// returns a link to the assembly. Mates are lost: SolidWorks files keep them in a form Onshape
/// does not read.
///
/// The document stays until `fetch` has read it (or `discard` is called), unless `keep`. It is
/// made private where the account allows it. A free Onshape account can only make public ones:
/// without `allow_public` this stops there, before any file leaves the computer.
pub fn convert_pack(
    keys: &Keys,
    host: &str,
    zip: &Path,
    keep: bool,
    allow_public: bool,
    progress: &dyn Fn(&str),
    cancel: &AtomicBool,
) -> Result<Link> {
    Client::new(keys, host)?.convert_pack(zip, keep, allow_public, progress, cancel)
}
/// Deletes the document behind a link from `convert_pack`. Does nothing to any other link.
pub fn discard(keys: &Keys, link: &Link) -> Result<()> {
    match link.temporary {
        Some(_) => Client::new(keys, &link.host)?.remove(&link.document),
        None => Ok(()),
    }
}

/// BTTranslationRequestInfo and BTTranslationRequestImportInfo
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Translation {
    id: String,
    request_state: String,
    name: Option<String>,
    failure_reason: Option<String>,
    result_document_id: Option<String>,
    result_external_data_ids: Option<Vec<String>>,
    result_element_ids: Option<Vec<String>>,
}
/// BTDocumentElementInfo
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tab {
    id: String,
    name: Option<String>,
    element_type: Option<String>,
}
impl Tab {
    fn is(&self, kind: &str) -> bool {
        self.element_type.as_deref() == Some(kind)
    }
}
/// BTDocumentInfo
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    id: String,
    public: Option<bool>,
    default_workspace: Option<Workspace>,
}
#[derive(Deserialize)]
struct Workspace {
    id: String,
}

impl Client {
    pub fn fetch(
        &self,
        link: &Link,
        work: &Path,
        progress: &dyn Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<Fetched> {
        let mut got = self.read(link, work, progress, cancel);
        if link.temporary.is_some() {
            progress("Removing the temporary document from Onshape");
            if let Err(e) = self.remove(&link.document) {
                match &mut got {
                    Ok(f) => f.notes.push(format!("{e}")),
                    Err(first) => got = Err(anyhow!("{first}. Also: {e}")),
                }
            }
            if let Ok(f) = &mut got {
                f.calls = self.calls();
            }
        }
        got
    }
    fn read(
        &self,
        link: &Link,
        work: &Path,
        progress: &dyn Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<Fetched> {
        ensure!(
            link.host == self.host() || self.host().starts_with("127.0.0.1:"),
            "E_ONSHAPE_HOST the link is on {}, but this connection is to {}",
            link.host,
            self.host()
        );
        // createAssemblyExportStep takes a workspace or a version only.
        ensure!(
            link.at != At::Microversion,
            "E_ONSHAPE_LINK that link opens a past state of the document (its address has /m/ in it), which Onshape cannot export. Open the current design or a named version and copy that link"
        );
        progress("Reading the assembly from Onshape");
        let answer = self.definition(link, cancel)?;
        let mut model = Model::new(&answer)?;
        let mut notes = vec![];
        self.limits(link, &answer, &mut model, cancel)?;
        progress("Reading materials from Onshape");
        let mut name = None;
        match self.bom(link, cancel) {
            Ok(bom) => {
                model.describe(&bom);
                name = Some(bom.bom_source.element.name).filter(|n| !n.is_empty());
            }
            Err(e) => notes.push(format!(
                "Materials could not be read ({}).",
                optional(e, cancel)?
            )),
        }
        // Asked for before the masses: Onshape converts while those come in, and a yearly limit
        // reached half way costs the less important half.
        progress("Asking Onshape for a STEP file");
        let export = self.export(link, cancel)?;
        notes.extend(self.masses(link, &mut model, progress, cancel)?);
        let export = self.wait(export, "export the assembly", progress, cancel)?;
        progress("Downloading the STEP file");
        let step = self.save_step(link, &export, work, cancel)?;
        let (components, mates, relations, dropped) = model.finish();
        notes.extend(dropped);
        let name = link
            .temporary
            .clone()
            .or(name)
            .or(export.name)
            .unwrap_or_else(|| "Onshape assembly".into());
        Ok(Fetched {
            step,
            definition: Definition {
                version: 1,
                source: Source {
                    kind: SourceKind::Onshape,
                    name,
                    // A temporary document is gone by the time anyone reads this.
                    document: link.temporary.is_none().then(|| link.url()),
                    exporter: Some("Onshape API v17".into()),
                },
                components,
                mates,
                relations,
                notes: vec![],
            },
            calls: self.calls(),
            notes,
        })
    }

    fn definition(&self, link: &Link, cancel: &AtomicBool) -> Result<Answer> {
        // getAssemblyDefinition. Composite parts, which many vendor motors are, count as
        // non-solids there; layout sketches come along and carry mates.
        let mut query = link.configuration();
        query.extend([
            ("includeMateFeatures", "true"),
            ("includeNonSolids", "true"),
            ("excludeSuppressed", "true"),
        ]);
        let result = self.get(&link.path("assemblies"), &query, cancel);
        let Err(e) = result else { return result };
        if !matches!(status(&e), Some(400 | 404)) {
            return Err(e);
        }
        // Most often the wrong tab. getElementsInDocument says which kind it is.
        let path = format!(
            "/documents/d/{}/{}/{}/elements",
            link.document,
            link.at.letter(),
            link.id
        );
        let tabs: Result<Vec<Tab>> = self.get(&path, &[("elementId", &link.element)], cancel);
        let tab = tabs
            .ok()
            .and_then(|t| t.into_iter().find(|t| t.id == link.element));
        match tab {
            Some(t) if t.is("PARTSTUDIO") => bail!("E_ONSHAPE_ELEMENT that link opens a Part Studio, which has no mates. Open the assembly tab and copy its link. If there is none, make one: right-click the Part Studio tab and choose Insert into new assembly"),
            Some(t) if !t.is("ASSEMBLY") => bail!("E_ONSHAPE_ELEMENT that link opens a tab that is not an assembly. Open the assembly tab and copy its link"),
            _ => Err(e),
        }
    }

    /// Limits are worth having but not worth failing for. Fails only when cancelled.
    fn limits(
        &self,
        link: &Link,
        answer: &Answer,
        model: &mut Model,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let sources = model.limit_sources();
        if sources.len() > LIMIT_CALLS {
            model.notes.push(format!("Mate limits were read from {LIMIT_CALLS} of {} subassemblies, to save API calls. Set the others by hand.", sources.len()));
        }
        let total = sources.len().min(LIMIT_CALLS);
        let (mut found, mut read, mut why) = (0, 0, String::new());
        for (index, asm) in sources.into_iter().take(LIMIT_CALLS) {
            // getFeatures, at the state the definition was read from.
            let (at, linked) = access(
                &link.document,
                &asm.document_id,
                asm.document_version.as_deref(),
                &asm.document_microversion,
            );
            let path = format!(
                "/assemblies/d/{}/{at}/e/{}/features",
                encode(&asm.document_id),
                encode(&asm.element_id)
            );
            let mut query = vec![("configuration", asm.configuration.as_str())];
            query.retain(|(_, v)| !v.is_empty());
            query.extend(linked);
            match self.get::<FeatureList>(&path, &query, cancel) {
                Ok(list) => {
                    found += model.read_limits(index, &list);
                    read += 1;
                }
                Err(e) => {
                    let end = spent(&e);
                    why = optional(e, cancel)?;
                    if end {
                        break;
                    }
                }
            }
        }
        if read < total {
            model.notes.push(format!(
                "Mate limits could not be read from {} of {total} assemblies ({why}). Set them by hand.",
                total - read
            ));
        }
        if found == 0 {
            return Ok(());
        }
        // getMateValues says where each mate stands now. It takes no configuration, so for a
        // configured robot, or without an answer, that is worked out from the mate connectors.
        let path = format!("{}/matevalues", link.path("assemblies"));
        let mut values = MateValues::default();
        if !answer.root_assembly.configuration.contains('=') {
            match self.get(&path, &[], cancel) {
                Ok(v) => values = v,
                Err(e) => drop(optional(e, cancel)?),
            }
        }
        model.zero(&values);
        Ok(())
    }

    fn bom(&self, link: &Link, cancel: &AtomicBool) -> Result<Bom> {
        // getBillOfMaterials: one call for every part's material and number.
        let mut query = link.configuration();
        query.extend([
            ("indented", "false"),
            ("generateIfAbsent", "true"),
            ("includeExcluded", "true"),
            ("ignoreSubassemblyBomBehavior", "true"),
        ]);
        self.get(&format!("{}/bom", link.path("assemblies")), &query, cancel)
    }

    /// Masses are worth having but not worth failing for. Returns notes.
    fn masses(
        &self,
        link: &Link,
        model: &mut Model,
        progress: &dyn Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<Vec<String>> {
        let studios = model.studios();
        let total = studios.len().min(MASS_CALLS);
        let mut notes = vec![];
        if studios.len() > MASS_CALLS {
            notes.push(format!("Masses were read from the {MASS_CALLS} Part Studios with the most parts, out of {}, to save API calls. The other parts get a mass from their volume and material.", studios.len()));
        }
        let mut failed = 0;
        for (n, (studio, parts)) in studios.iter().take(total).enumerate() {
            progress(&format!(
                "Reading masses from Onshape ({} of {total})",
                n + 1
            ));
            // getPartStudioMassProperties: every part of one Part Studio in one call, with the
            // weights the team typed in where there are any.
            let (at, linked) = access(
                &link.document,
                &studio.document,
                studio.version.as_deref(),
                &studio.microversion,
            );
            let path = format!(
                "/partstudios/d/{}/{at}/e/{}/massproperties",
                encode(&studio.document),
                encode(&studio.element)
            );
            let mut query = vec![
                ("massAsGroup", "false"),
                ("useMassPropertyOverrides", "true"),
            ];
            if !studio.configuration.is_empty() {
                query.push(("configuration", &studio.configuration));
            }
            query.extend(linked);
            match self.get::<Masses>(&path, &query, cancel) {
                Ok(m) => model.weigh(parts, &m),
                Err(e) => {
                    let (end, why) = (spent(&e), optional(e, cancel)?);
                    if end {
                        notes.push(format!("Masses were read from {n} of {total} Part Studios ({why}). The other parts get a mass from their volume and material."));
                        return Ok(notes);
                    }
                    failed += 1;
                }
            }
        }
        if failed > 0 {
            notes.push(format!("Onshape gave no masses for {failed} of {total} Part Studios. Their parts get a mass from their volume and material."));
        }
        Ok(notes)
    }

    fn export(&self, link: &Link, cancel: &AtomicBool) -> Result<Translation> {
        // createAssemblyExportStep. Hidden parts stay in, because the definition lists them too.
        // Not stored in the document, so nothing appears in the user's tabs.
        let mut body = json!({
            "stepVersionString": "AP242",
            "stepUnit": "METER",
            "grouping": true,
            "storeInDocument": false,
            "excludeHiddenEntities": false,
            "notifyUser": false,
            "triggerAutoDownload": false
        });
        if let Some(c) = &link.configuration {
            body["advancedParams"] = json!({ "configuration": c });
        }
        let path = format!("{}/export/step", link.path("assemblies"));
        let answer = self.post(&path, &body, cancel);
        stop(cancel)?;
        answer.map_err(|e| match status(&e) {
            Some(403) => e.context("E_ONSHAPE_ACCESS Onshape would not export the STEP file. The document may not allow exports. If it is someone else's, make your own copy in Onshape and import that"),
            _ => e,
        })
    }
    /// Polls a translation until it ends, more slowly as time passes.
    fn wait(
        &self,
        mut t: Translation,
        what: &str,
        progress: &dyn Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<Translation> {
        let start = Instant::now();
        let (mut gap, mut misses) = (self.pace, 0);
        loop {
            match t.request_state.as_str() {
                "DONE" => return Ok(t),
                "ACTIVE" => {}
                _ => bail!(
                    "E_ONSHAPE_CONVERT Onshape could not {what}{}",
                    t.failure_reason
                        .as_deref()
                        .map(|r| format!(": {}", short(&self.clean(r))))
                        .unwrap_or_default()
                ),
            }
            ensure!(
                start.elapsed() < CONVERT_LIMIT,
                "E_ONSHAPE_CONVERT Onshape was still working after {} minutes. Try again later, or import a smaller assembly",
                CONVERT_LIMIT.as_secs() / 60
            );
            progress(&format!(
                "Waiting for Onshape to {what} ({} s)",
                start.elapsed().as_secs()
            ));
            pause(gap, cancel)?;
            gap = gap.mul_f32(1.5).min(CONVERT_GAP);
            // getTranslation
            let path = format!("/translations/{}", encode(&t.id));
            match self.get(&path, &[], cancel) {
                Ok(now) => (t, misses) = (now, 0),
                // Onshape goes on converting through a hiccup, so minutes of it are not thrown away.
                Err(e) if misses < 3 && matches!(status(&e), Some(0 | 500..=599)) => misses += 1,
                Err(e) => return Err(e),
            }
        }
    }
    fn save_step(
        &self,
        link: &Link,
        export: &Translation,
        work: &Path,
        cancel: &AtomicBool,
    ) -> Result<PathBuf> {
        let ids = export.result_external_data_ids.as_deref();
        let Some([id]) = ids else {
            bail!("E_ONSHAPE_REPLY Onshape finished the export but did not give one file. Export a STEP file from Onshape and import that")
        };
        let unwritable = |e| anyhow!("E_WRITE the STEP file could not be saved: {e}");
        std::fs::create_dir_all(work).map_err(unwritable)?;
        let mut file = tempfile::NamedTempFile::new_in(work).map_err(unwritable)?;
        // downloadExternalData
        let path = format!("/documents/d/{}/externaldata/{}", link.document, encode(id));
        self.download(&path, &mut file, STEP_LIMIT, cancel)?;
        is_step(file.path())?;
        let step = work.join("robot.step");
        file.persist(&step).map_err(|e| unwritable(e.error))?;
        Ok(step)
    }

    pub fn convert_pack(
        &self,
        zip: &Path,
        keep: bool,
        allow_public: bool,
        progress: &dyn Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<Link> {
        let (file, stem) = check_pack(zip)?;
        progress("Making a document in your Onshape account. Nothing has been uploaded yet");
        let document = self.create(allow_public, cancel)?;
        let result = (|| {
            let public = document.public != Some(false);
            ensure!(
                !public || allow_public,
                "E_ONSHAPE_PUBLIC this Onshape account can only make public documents, which anyone can find and copy. Nothing was uploaded. To go ahead anyway, allow a public document; it is deleted after the import. Or export a STEP file from SolidWorks and import that"
            );
            let Some(workspace) = &document.default_workspace else {
                bail!("E_ONSHAPE_REPLY Onshape made a document without a workspace")
            };
            progress(&format!(
                "Uploading {file} to your Onshape account{}. Mates do not survive this conversion",
                if public {
                    ", in a PUBLIC document that anyone can open until it is deleted"
                } else {
                    ", in a private document"
                }
            ));
            self.convert(
                &document.id,
                &workspace.id,
                zip,
                &file,
                &stem,
                progress,
                cancel,
            )
        })();
        match result {
            Ok(mut link) => {
                link.temporary = (!keep).then(|| stem.clone());
                Ok(link)
            }
            Err(e) => match self.remove(&document.id) {
                Ok(()) => Err(e),
                Err(also) => Err(anyhow!("{e}. Also: {also}")),
            },
        }
    }
    fn create(&self, allow_public: bool, cancel: &AtomicBool) -> Result<Document> {
        // createDocument, private first. `public` in the answer says what was really made.
        let make = |public: bool| {
            self.post(
                "/documents",
                &json!({ "name": TEMPORARY, "isPublic": public }),
                cancel,
            )
            .map_err(|e| match status(&e) {
                // The document may exist although no answer that names it came back.
                Some(0 | 200..=299 | 500..=599) => {
                    let text = format!("{e}. If your Onshape account now has a document called \"{TEMPORARY}\", delete it");
                    e.context(text)
                }
                _ => e,
            })
        };
        match make(false) {
            // How Onshape refuses a private document on a free plan is not documented, so any
            // refusal that could be that one leads here.
            Err(e) if matches!(status(&e), Some(400 | 403 | 409)) => {
                if allow_public {
                    make(true)
                } else {
                    Err(e.context("E_ONSHAPE_PUBLIC Onshape did not make a private document. Either the keys lack write permission, or this is a free account, which can only make public documents. Nothing was uploaded. To go ahead with a public document, which anyone can find until it is deleted after the import, allow it. Or export a STEP file from SolidWorks and import that"))
                }
            }
            other => other,
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn convert(
        &self,
        document: &str,
        workspace: &str,
        zip: &Path,
        file: &str,
        stem: &str,
        progress: &dyn Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<Link> {
        ensure!(
            is_id(document) && is_id(workspace),
            "E_ONSHAPE_REPLY Onshape made a document with an id this version cannot read"
        );
        // createTranslation. The source format is told from the file name.
        let started: Translation = self.upload(
            &format!("/translations/d/{document}/w/{workspace}"),
            &[
                ("formatName", ""),
                ("translate", "true"),
                ("storeInDocument", "true"),
                ("flattenAssemblies", "false"),
                ("splitAssembliesIntoMultipleDocuments", "false"),
                ("allowFaultyParts", "true"),
                ("notifyUser", "false"),
            ],
            file,
            zip,
            cancel,
        )?;
        let done = self.wait(started, "convert the SolidWorks files", progress, cancel)?;
        ensure!(
            done.result_document_id.as_deref().is_none_or(|d| d == document),
            "E_ONSHAPE_REPLY Onshape put the converted files in another document. Look for {stem} in your Onshape account and import it by its link"
        );
        // getElementsInDocument
        let tabs: Vec<Tab> = self.get(
            &format!("/documents/d/{document}/w/{workspace}/elements"),
            &[],
            cancel,
        )?;
        let made: BTreeSet<String> = done.result_element_ids.into_iter().flatten().collect();
        let mut tabs: Vec<Tab> = tabs
            .into_iter()
            .filter(|t| t.is("ASSEMBLY") && is_id(&t.id))
            .collect();
        // A new document starts with an empty assembly tab of its own.
        if tabs.iter().any(|t| made.contains(&t.id)) {
            tabs.retain(|t| made.contains(&t.id));
        }
        let link = |element: &str| Link {
            host: self.host().to_owned(),
            document: document.to_owned(),
            at: At::Workspace,
            id: workspace.to_owned(),
            element: element.to_owned(),
            configuration: None,
            temporary: None,
        };
        let same = |t: &&Tab| {
            let name = t.name.as_deref().unwrap_or_default().to_lowercase();
            let name = name.strip_suffix(".sldasm").unwrap_or(&name);
            name == stem.to_lowercase()
        };
        if let Some(t) = tabs.iter().find(same) {
            return Ok(link(&t.id));
        }
        // Unless it is the empty one.
        if let [only] = &tabs[..] {
            if made.contains(&only.id) {
                return Ok(link(&only.id));
            }
        }
        // The top assembly holds every part of the ones inside it, so it has the most.
        progress("Finding the main assembly");
        let mut best: Option<(usize, Link)> = None;
        for t in tabs.iter().take(PACK_CALLS) {
            let to = link(&t.id);
            // getAssemblyDefinition
            let answer: Answer = self.get(&to.path("assemblies"), &[], cancel)?;
            let size = answer.root_assembly.occurrences.len();
            if size > best.as_ref().map_or(0, |b| b.0) {
                best = Some((size, to));
            }
        }
        best.map(|b| b.1).ok_or_else(|| anyhow!("E_ONSHAPE_PACK Onshape converted the zip but found no assembly with parts in it. Run Pack and Go again on the top assembly, with every part included"))
    }

    /// Deletes a document this module made. Runs even after a cancel.
    fn remove(&self, document: &str) -> Result<()> {
        let never = AtomicBool::new(false);
        let path = format!("/documents/{}", encode(document));
        // deleteDocument. `forever` skips the trash, where a public document could linger.
        let result = match self.delete(&path, &[("forever", "true")], &never) {
            Err(e) if matches!(status(&e), Some(400 | 403 | 409)) => {
                self.delete(&path, &[], &never)
            }
            other => other,
        };
        match result {
            // Already gone.
            Err(e) if status(&e) != Some(404) => Err(anyhow!(
                "E_ONSHAPE_CLEANUP the temporary document could not be deleted ({e}). Delete it yourself: \"{TEMPORARY}\" at https://{}/documents/{document}",
                self.host()
            )),
            _ => Ok(()),
        }
    }
}

/// Whether asking again cannot help: the account, or the connection, is used up.
fn spent(e: &anyhow::Error) -> bool {
    matches!(status(e), Some(0 | 401 | 402 | 429 | 503))
}
/// Lets an import go on without an optional answer, unless the user cancelled. Returns the
/// reason as text for a note.
fn optional(e: anyhow::Error, cancel: &AtomicBool) -> Result<String> {
    stop(cancel)?;
    let text = e.to_string();
    // The code is for programs; a note is for people.
    let text = text
        .split_once(' ')
        .filter(|(code, _)| code.starts_with("E_"))
        .map_or(text.as_str(), |(_, rest)| rest);
    Ok(text.to_owned())
}
/// How to reach something an assembly refers to: `v/id` for a version, which a linked document
/// always has, or `m/id` in the same document. The linking document grants the access.
fn access<'a>(
    root: &'a str,
    document: &str,
    version: Option<&str>,
    microversion: &str,
) -> (String, Option<(&'static str, &'a str)>) {
    let at = match version.filter(|v| !v.is_empty()) {
        Some(v) => format!("v/{}", encode(v)),
        None => format!("m/{}", encode(microversion)),
    };
    (at, (document != root).then_some(("linkDocumentId", root)))
}
fn short(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(200).collect()
}

/// Checks a Pack and Go zip before anything is sent: Onshape only opens it when it holds an
/// assembly with the zip's own name. Returns the file name and that name.
fn check_pack(zip: &Path) -> Result<(String, String)> {
    let name = |s: Option<&std::ffi::OsStr>| s.and_then(|s| s.to_str()).map(str::to_owned);
    let (Some(file), Some(stem)) = (name(zip.file_name()), name(zip.file_stem())) else {
        bail!("E_ONSHAPE_PACK choose the Pack and Go zip file")
    };
    ensure!(
        !file.chars().any(|c| c.is_control() || "\"\\".contains(c)),
        "E_ONSHAPE_PACK the zip file's name has characters Onshape cannot take. Use letters, numbers, spaces, dots and dashes"
    );
    let names = zip_names(zip).with_context(|| {
        format!("E_ONSHAPE_PACK {file} is not a zip file this app can read. In SolidWorks use File, Pack and Go, Save to Zip file")
    })?;
    let assemblies: Vec<&str> = names
        .iter()
        .filter_map(|n| {
            let n = n.rsplit(['/', '\\']).next()?;
            let (stem, kind) = n.rsplit_once('.')?;
            kind.eq_ignore_ascii_case("sldasm").then_some(stem)
        })
        .collect();
    ensure!(
        !assemblies.is_empty(),
        "E_ONSHAPE_PACK {file} has no SolidWorks assembly (.SLDASM) in it. Run Pack and Go on the top assembly"
    );
    ensure!(
        assemblies.iter().any(|a| a.to_lowercase() == stem.to_lowercase()),
        "E_ONSHAPE_PACK Onshape needs the zip to have the same name as the top assembly inside it. Rename {file}, for example to {}.zip",
        assemblies[0]
    );
    Ok((file, stem))
}
/// File names in a zip's directory, which sits at its end. Nothing is unpacked.
fn zip_names(path: &Path) -> Result<Vec<String>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let u16_at = |b: &[u8], i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |b: &[u8], i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    // The end record is 22 bytes and a comment of up to 65535.
    let tail_at = size.saturating_sub(22 + 0xffff);
    let mut tail = vec![];
    f.seek(SeekFrom::Start(tail_at))?;
    f.read_to_end(&mut tail)?;
    let end = tail
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .context("no zip directory")?;
    let length = u32_at(&tail, end + 12).context("cut off")?;
    let start = u32_at(&tail, end + 16).context("cut off")?;
    // A zip over 4 GB keeps these numbers elsewhere.
    ensure!(
        u64::from(start) + u64::from(length) <= size && length < 64 << 20,
        "unreadable zip directory"
    );
    let mut directory = vec![0; length as usize];
    f.seek(SeekFrom::Start(start.into()))?;
    f.read_exact(&mut directory)?;
    let (mut names, mut at) = (vec![], 0);
    while directory.get(at..at + 4) == Some(b"PK\x01\x02") {
        let field = |i| {
            u16_at(&directory, at + i)
                .map(usize::from)
                .context("cut off")
        };
        let (name, extra, comment) = (field(28)?, field(30)?, field(32)?);
        let bytes = directory.get(at + 46..at + 46 + name).context("cut off")?;
        names.push(String::from_utf8_lossy(bytes).into_owned());
        at += 46 + name + extra + comment;
    }
    Ok(names)
}
