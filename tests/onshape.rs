//! The Onshape client against a mock server. The mock answers with the shapes in Onshape's
//! published API description (https://cad.onshape.com/api/openapi, v17); the fields inside a
//! mate's `featureData` are not described there and follow what open-source clients of the same
//! endpoint read. None of this has run against the live service.
use frc_sim::cad::{
    onshape::{convert_pack, discard, host, parse_link, At, Client, Fetched, Keys, Link},
    Definition, MateKind, RelationKind,
};
use serde_json::{json, Value};
use std::{
    f64::consts::{FRAC_PI_2, TAU},
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const ACCESS: &str = "AccessKeyForTests123";
const SECRET: &str = "SecretKeyForTests456789";
/// base64 of "ACCESS:SECRET"
const PAIR: &str = "QWNjZXNzS2V5Rm9yVGVzdHMxMjM6U2VjcmV0S2V5Rm9yVGVzdHM0NTY3ODk=";
const DOC: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const WORK: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const ELEMENT: &str = "cccccccccccccccccccccccc";
const LIBRARY: &str = "dddddddddddddddddddddddd";
const VERSION: &str = "eeeeeeeeeeeeeeeeeeeeeeee";
const MICRO: &str = "ffffffffffffffffffffffff";
const STUDIO: &str = "111111111111111111111111";
const VENDOR: &str = "222222222222222222222222";
const INTAKE: &str = "333333333333333333333333";
const GEARBOX: &str = "444444444444444444444444";
const MADE: &str = "555555555555555555555555";
const STEP: &str = "ISO-10303-21;\nHEADER;\nENDSEC;\nEND-ISO-10303-21;\n";

fn keys() -> Keys {
    Keys {
        access: ACCESS.into(),
        secret: SECRET.into(),
    }
}

// ---- Mock server ----
#[derive(Clone, Debug)]
struct Request {
    method: String,
    /// Path without the API prefix, and the query as it came.
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}
impl Request {
    fn header(&self, name: &str) -> &str {
        let found = self.headers.iter().find(|(k, _)| k == name);
        found.map_or("", |(_, v)| v)
    }
    fn has(&self, pair: &str) -> bool {
        self.query.split('&').any(|p| p == pair)
    }
    fn is(&self, method: &str, end: &str) -> bool {
        self.method == method && self.path.ends_with(end)
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}
struct Answer {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}
fn ok(v: Value) -> Answer {
    Answer {
        status: 200,
        headers: vec![("content-type", "application/json;charset=UTF-8".into())],
        body: v.to_string().into(),
    }
}
fn raw(body: &str) -> Answer {
    Answer {
        status: 200,
        headers: vec![("content-type", "application/octet-stream".into())],
        body: body.into(),
    }
}
/// Onshape's error answers carry a message.
fn error(status: u16, message: &str) -> Answer {
    Answer {
        status,
        ..ok(json!({"message": message, "code": 0, "status": status, "moreInfoUrl": ""}))
    }
}
struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<Request>>>,
}
impl Server {
    fn new(handler: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(vec![]));
        let (log, handler) = (seen.clone(), Arc::new(handler));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, handler) = (log.clone(), handler.clone());
                std::thread::spawn(move || {
                    let _ = serve(stream, &log, &*handler);
                });
            }
        });
        Self { port, seen }
    }
    fn client(&self) -> Client {
        Client::loopback(&keys(), self.port).unwrap()
    }
    fn seen(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }
    fn count(&self, method: &str, end: &str) -> usize {
        self.seen().iter().filter(|r| r.is(method, end)).count()
    }
    fn find(&self, method: &str, end: &str) -> Request {
        let found = self.seen().into_iter().find(|r| r.is(method, end));
        found.unwrap_or_else(|| panic!("no {method} {end}"))
    }
    fn fetch(&self, link: &Link, work: &Path) -> anyhow::Result<Fetched> {
        self.client()
            .fetch(link, work, &|_| {}, &AtomicBool::new(false))
    }
}
fn serve(
    mut stream: TcpStream,
    log: &Mutex<Vec<Request>>,
    handler: &dyn Fn(&Request) -> Answer,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Ok(());
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut request = Request {
        method: method.into(),
        path: path
            .strip_prefix("/api/v17")
            .expect("every call goes to the pinned API version")
            .into(),
        query: query.into(),
        headers: vec![],
        body: vec![],
    };
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((k, v)) = line.trim_end().split_once(": ") else {
            break;
        };
        request.headers.push((k.to_lowercase(), v.into()));
    }
    let length = request.header("content-length").parse().unwrap_or(0);
    request.body = vec![0; length];
    reader.read_exact(&mut request.body)?;
    log.lock().unwrap().push(request.clone());
    let answer = handler(&request);
    if answer.status == 0 {
        return Ok(()); // hangs up
    }
    write!(stream, "HTTP/1.1 {} X\r\n", answer.status)?;
    for (k, v) in &answer.headers {
        write!(stream, "{k}: {v}\r\n")?;
    }
    write!(
        stream,
        "content-length: {}\r\nconnection: close\r\n\r\n",
        answer.body.len()
    )?;
    stream.write_all(&answer.body)
}

// ---- A small robot ----
type Matrix = [f64; 16];
/// Turned about Z by `yaw`, then moved.
fn pose(yaw: f64, t: [f64; 3]) -> Matrix {
    let (s, c) = yaw.sin_cos();
    [
        c, -s, 0., t[0], s, c, 0., t[1], 0., 0., 1., t[2], 0., 0., 0., 1.,
    ]
}
fn part(id: &str, name: &str, studio: &str, part: &str) -> Value {
    json!({"id": id, "name": name, "type": "Part", "suppressed": false, "partId": part,
        "documentId": DOC, "elementId": studio, "documentMicroversion": MICRO,
        "configuration": "default", "fullConfiguration": "default", "isStandardContent": false})
}
fn sub(id: &str, name: &str, element: &str) -> Value {
    json!({"id": id, "name": name, "type": "Assembly", "suppressed": false,
        "documentId": DOC, "elementId": element, "documentMicroversion": MICRO,
        "configuration": "default", "fullConfiguration": "default"})
}
fn occurrence(path: &[&str], m: Matrix) -> Value {
    json!({"path": path, "transform": m, "fixed": false, "hidden": false})
}
/// A coordinate system with its Z along +Y: X stays, Y points down.
fn facing_y(origin: [f64; 3]) -> Value {
    json!({"xAxis": [1., 0., 0.], "yAxis": [0., 0., -1.], "zAxis": [0., 1., 0.], "origin": origin})
}
fn mate(id: &str, name: &str, kind: &str, a: (&[&str], Value), b: (&[&str], Value)) -> Value {
    json!({"id": id, "featureType": "mate", "suppressed": false, "status": "OK", "featureData": {
        "name": name, "mateType": kind, "matedEntities": [
            {"matedOccurrence": a.0, "matedCS": a.1}, {"matedOccurrence": b.0, "matedCS": b.1}]}})
}
fn assembly(element: &str, instances: Value, features: Value) -> Value {
    json!({"documentId": DOC, "elementId": element, "documentMicroversion": MICRO,
        "configuration": "default", "fullConfiguration": "default", "isRigid": false,
        "instances": instances, "features": features, "patterns": [], "parametricInstances": []})
}
/// A frame, two copies of an intake subassembly, and a wheel patterned to a second axle.
/// The intake holds a plate, a roller on a limited pivot, a slide, and a rigid gearbox.
fn robot() -> Value {
    let mut wheel = part("W1", "Wheel <1>", VENDOR, "JWD");
    wheel["documentId"] = json!(LIBRARY);
    wheel["documentVersion"] = json!(VERSION);
    let mut wheel2 = wheel.clone();
    wheel2["id"] = json!("W2");
    wheel2["name"] = json!("Wheel <2>");
    let mut bolt = part("B1", "Bolt <1>", STUDIO, "JBD");
    bolt["isStandardContent"] = json!(true);
    let mut gone = part("X1", "Old bracket <1>", STUDIO, "JXD");
    gone["suppressed"] = json!(true);
    let sketch = json!({"id": "S1", "name": "Layout <1>", "type": "Feature", "suppressed": false});
    let mut root = assembly(
        ELEMENT,
        json!([
            part("F1", "Frame <1>", STUDIO, "JFD"),
            sub("I1", "Intake <1>", INTAKE),
            sub("I2", "Intake <2>", INTAKE),
            wheel,
            wheel2,
            bolt,
            gone,
            sketch
        ]),
        json!([
            mate("mI1", "Fastened 1", "FASTENED", (&["I1", "P"], facing_y([0.; 3])), (&["F1"], facing_y([0.5, 0., 0.]))),
            mate("mI2", "Fastened 2", "FASTENED", (&["I2"], facing_y([0.; 3])), (&["F1"], facing_y([-0.5, 0., 0.]))),
            mate("mW", "Axle", "REVOLUTE", (&["W1"], facing_y([0.; 3])), (&["F1"], facing_y([0.2, 0.3, 0.05]))),
            // Bolted to a fixed layout sketch: held to the ground, listed with the sketch first.
            mate("mB", "Bolted", "SLIDER", (&["S1"], facing_y([0.; 3])), (&["B1"], facing_y([0.; 3]))),
            mate("mOff", "Unused", "REVOLUTE", (&["W1"], facing_y([0.; 3])), (&["I1", "P"], facing_y([0.; 3]))),
            {"id": "g", "featureType": "mateGroup", "suppressed": false, "status": "OK", "featureData":
                {"name": "Group 1", "occurrences": [{"occurrence": ["F1"]}, {"occurrence": ["B1"]}]}},
            {"id": "t", "featureType": "geometryMate", "suppressed": false, "status": "OK", "featureData": {"name": "Tangent 1"}},
            {"id": "r", "featureType": "mateRelation", "suppressed": false, "status": "OK", "featureData":
                {"name": "Gear 1", "relationType": "GEAR", "relationRatio": 2.5, "reverseDirection": false,
                "mates": [{"featureId": "mW", "occurrence": []}, {"featureId": "mR", "occurrence": ["I2"]}]}},
            {"id": "c", "featureType": "mateConnector", "suppressed": false, "status": "OK", "featureData": {"name": "Mate connector 1"}}
        ]),
    );
    root["features"][4]["suppressed"] = json!(true);
    root["patterns"] = json!([{"id": "p", "name": "Pattern 1", "suppressed": false, "type": "LINEAR",
        "seedToPatternInstances": {"W1": ["W2"]}}]);
    let a = pose(0., [0.5, 0., 0.]);
    let b = pose(FRAC_PI_2, [-0.5, 0., 0.]);
    // Position in an intake turned by 0 at +0.5 or by 90 degrees at -0.5.
    let inside = |second: bool, x: f64| {
        if second {
            pose(FRAC_PI_2, [-0.5, x, 0.])
        } else {
            pose(0., [0.5 + x, 0., 0.])
        }
    };
    let mut occurrences = vec![
        json!({"path": ["F1"], "transform": pose(0., [0.; 3]), "fixed": true, "hidden": false}),
        occurrence(&["I1"], a),
        occurrence(&["I2"], b),
        occurrence(&["W1"], pose(0., [0.2, 0.3, 0.05])),
        occurrence(&["W2"], pose(0., [-0.2, 0.3, 0.05])),
        occurrence(&["B1"], pose(0., [0.1, 0.1, 0.1])),
        json!({"path": ["S1"], "transform": pose(0., [0.; 3]), "fixed": true, "hidden": false}),
    ];
    for (second, i) in [(false, "I1"), (true, "I2")] {
        for (path, x) in [
            (vec![i, "P"], 0.),
            (vec![i, "R"], 0.1),
            (vec![i, "G"], 0.2),
            (vec![i, "G", "C"], 0.2),
            (vec![i, "G", "H"], 0.25),
        ] {
            occurrences.push(occurrence(&path, inside(second, x)));
        }
    }
    root["occurrences"] = json!(occurrences);
    let intake = assembly(
        INTAKE,
        json!([
            part("P", "Plate <1>", STUDIO, "JPD"),
            part("R", "Roller <1>", STUDIO, "JRD"),
            sub("G", "Gearbox <1>", GEARBOX)
        ]),
        json!([
            // To the subassembly's own origin: the plate stands for the intake.
            mate("mO", "Fastened 1", "FASTENED", (&["P"], facing_y([0.; 3])), (&[], facing_y([0.; 3]))),
            mate("mR", "Roller spin", "REVOLUTE", (&["R"], facing_y([0.; 3])), (&["P"], facing_y([0.1, 0., 0.]))),
            mate("mG", "Slide", "SLIDER", (&["G"], facing_y([0.; 3])), (&["P"], facing_y([0.2, 0., 0.]))),
            {"id": "k", "featureType": "mateRelation", "suppressed": false, "status": "OK", "featureData":
                {"name": "Rack 1", "relationType": "RACK_AND_PINION", "relationLength": 0.1, "reverseDirection": true,
                "mates": [{"featureId": "mG", "occurrence": []}, {"featureId": "mR", "occurrence": []}]}}
        ]),
    );
    let mut gearbox = assembly(
        GEARBOX,
        json!([
            part("C", "Case <1>", STUDIO, "JCD"),
            part("H", "Hub <1>", STUDIO, "JHD")
        ]),
        json!([]),
    );
    gearbox["isRigid"] = json!(true);
    json!({"rootAssembly": root, "subAssemblies": [intake, gearbox], "parts": [], "partStudioFeatures": []})
}
/// BTAssemblyFeatureListResponse-1174 for the intake: limits on the roller and the slide.
fn intake_features() -> Value {
    let limits = |id: &str, name: &str, kind: &str, lo: (&str, &str), hi: (&str, &str)| {
        json!({"btType": "BTMMate-64", "featureId": id, "name": name, "mateType": kind, "suppressed": false,
            "parameters": [
                {"btType": "BTMParameterBoolean-144", "parameterId": "limitsEnabled", "value": true},
                {"btType": "BTMParameterNullableQuantity-807", "parameterId": lo.0, "expression": lo.1, "isNull": false, "value": 0.0, "units": ""},
                {"btType": "BTMParameterNullableQuantity-807", "parameterId": hi.0, "expression": hi.1, "isNull": false, "value": 0.0, "units": ""}]})
    };
    json!({"btType": "BTAssemblyFeatureListResponse-1174", "isComplete": true, "features": [
        limits("mR", "Roller spin", "REVOLUTE", ("limitAxialZMin", "-30 deg"), ("limitAxialZMax", "90 deg")),
        limits("mG", "Slide", "SLIDER", ("limitZMin", "0 in"), ("limitZMax", "2 in"))]})
}
fn masses() -> Value {
    // The plate's mass sits off its origin, with different inertia on each axis.
    let body = |mass: f64, c: [f64; 3], i: [f64; 9]| {
        json!({"hasMass": true, "massMissingCount": 0, "mass": [mass, mass * 0.99, mass * 1.01],
            "centroid": [c[0], c[1], c[2], c[0], c[1], c[2], c[0], c[1], c[2]],
            "inertia": [i[0], i[1], i[2], i[3], i[4], i[5], i[6], i[7], i[8]], "volume": [0.001]})
    };
    json!({"microversionId": MICRO, "bodies": {
        "JFD": body(10., [0.; 3], [1., 0., 0., 0., 2., 0., 0., 0., 3.]),
        "JPD": body(2., [0.1, 0., 0.02], [0.01, -0.001, 0.002, -0.001, 0.04, 0.003, 0.002, 0.003, 0.05]),
        "JRD": {"hasMass": false, "mass": [0.], "centroid": [], "inertia": []}}})
}
fn bom() -> Value {
    let row = |doc: &str, element: &str, part: &str, material: Value, number: &str| {
        json!({"itemSource": {"documentId": doc, "elementId": element, "partId": part, "configuration": "default"},
            "headerIdToValue": {"h1": material, "h2": number, "h3": 1.0}})
    };
    json!({"name": "", "type": "flattened", "bomSource": {"element": {"name": "Robot 2027"}},
        "headers": [{"id": "h1", "name": "Material", "propertyName": "material"},
            {"id": "h2", "name": "Part number", "propertyName": "partNumber"},
            {"id": "h3", "name": "Quantity", "propertyName": "quantity"}],
        "rows": [
            row(DOC, STUDIO, "JPD", json!({"displayName": "Aluminum - 6061", "id": "6061"}), "27-101"),
            row(LIBRARY, VENDOR, "JWD", json!("Rubber"), "am-4042"),
            row(DOC, STUDIO, "JFD", json!(null), "")]})
}
fn translation(state: &str) -> Value {
    json!({"id": "tr1", "requestState": state, "name": "Robot 2027", "documentId": DOC, "workspaceId": WORK,
        "requestElementId": ELEMENT, "resultDocumentId": DOC, "resultWorkspaceId": WORK,
        "resultExternalDataIds": if state == "DONE" { json!(["ext1"]) } else { json!(null) },
        "resultElementIds": null, "failureReason": if state == "FAILED" { json!("Bad surface in Plate") } else { json!(null) }})
}
/// Answers a whole import. Mate values: the roller of the first intake is drawn at 30 degrees.
fn working(r: &Request) -> Answer {
    let main = format!("/assemblies/d/{DOC}/w/{WORK}/e/{ELEMENT}");
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", p) if p == main => ok(robot()),
        ("GET", p) if p.ends_with("/features") && p.contains(INTAKE) => ok(intake_features()),
        ("GET", p) if p.ends_with("/features") => ok(json!({"features": []})),
        ("GET", p) if p == format!("{main}/matevalues") => ok(json!({"mateValues": [
            {"jsonType": "Revolute", "featureId": "mR", "mateName": "Roller spin", "ownerOccurrencePath": ["I1"], "rotationZ": FRAC_PI_2 / 3.},
            {"jsonType": "Slider", "featureId": "mG", "mateName": "Slide", "ownerOccurrencePath": ["I1"], "translationZ": 0.0254}]})),
        ("GET", p) if p == format!("{main}/bom") => ok(bom()),
        ("GET", p) if p.ends_with("/massproperties") && p.contains(STUDIO) => ok(masses()),
        ("GET", p) if p.ends_with("/massproperties") => ok(json!({"bodies": {"JWD":
            {"hasMass": true, "mass": [0.2], "centroid": [0., 0., 0.], "inertia": [1e-4, 0., 0., 0., 2e-4, 0., 0., 0., 1e-4]}}})),
        ("POST", p) if p == format!("{main}/export/step") => ok(translation("ACTIVE")),
        ("GET", "/translations/tr1") => ok(translation("DONE")),
        ("GET", p) if p == format!("/documents/d/{DOC}/externaldata/ext1") => raw(STEP),
        _ => error(404, "Not found."),
    }
}
fn link() -> Link {
    parse_link(&format!(
        "https://cad.onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}"
    ))
    .unwrap()
}
fn near(a: [f32; 3], b: [f32; 3], what: &str) {
    assert!(
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5),
        "{what}: {a:?} is not {b:?}"
    );
}
fn named<'a>(d: &'a Definition, name: &str) -> &'a frc_sim::cad::Mate {
    let found = d.mates.iter().find(|m| m.name == name);
    found.unwrap_or_else(|| panic!("no mate {name} in {:?}", d.mates))
}
fn component(d: &Definition, path: &[&str]) -> usize {
    let found = d.components.iter().position(|c| c.path == path);
    found.unwrap_or_else(|| panic!("no component {path:?}"))
}
fn code(e: &anyhow::Error) -> String {
    e.to_string().split(' ').next().unwrap().into()
}

// ---- Links and keys ----
#[test]
fn reads_links() {
    let l = parse_link(&format!(" https://cad.onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}?renderMode=0&configuration=List_a%3D_500%2Bmm%3BSize%3D2&uiState=x#top ")).unwrap();
    assert_eq!((l.at, l.element.as_str()), (At::Workspace, ELEMENT));
    assert_eq!(l.configuration.as_deref(), Some("List_a=_500+mm;Size=2"));
    assert_eq!(
        parse_link(&l.url()).unwrap(),
        l,
        "its own address reads back"
    );
    let l = parse_link(&format!(
        "my-team.onshape.com/documents/{DOC}/v/{WORK}/e/{ELEMENT}?configuration=default"
    ))
    .unwrap();
    assert_eq!(
        (l.host.as_str(), l.at),
        ("my-team.onshape.com", At::Version)
    );
    assert_eq!(l.configuration, None);
    let shouted = format!("HTTPS://CAD.Onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}");
    assert_eq!(parse_link(&shouted).unwrap(), link());
    let l = parse_link(&format!(
        "https://cad.onshape.com/documents/d/{DOC}/m/{WORK}/e/{ELEMENT}"
    ));
    assert_eq!(l.unwrap().at, At::Microversion);
}
#[test]
fn says_what_is_wrong_with_a_link() {
    for (url, says) in [
        ("", "not an Onshape link"),
        ("https://grabcad.com/library/robot", "not an Onshape link"),
        (
            "https://cad.onshape.com.example.org/documents/x",
            "not an Onshape link",
        ),
        (
            "https://user@evil.example/cad.onshape.com",
            "not an Onshape link",
        ),
        (
            &format!("https://cad.onshape.com@evil.example/documents/{DOC}/w/{WORK}/e/{ELEMENT}"),
            "not an Onshape link",
        ),
        (
            &format!("https://evil.example#cad.onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}"),
            "not an Onshape link",
        ),
        (
            &format!("https://evil.example\\.onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}"),
            "not an Onshape link",
        ),
        (
            &format!("https://user:pass@cad.onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}"),
            "not an Onshape link",
        ),
        (
            &format!("ftp://cad.onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}"),
            "not an Onshape link",
        ),
        (
            &format!("https://cad.onshape.com/documents/{DOC}/w/..%2F..%2Fx/e/{ELEMENT}"),
            "cut off",
        ),
        ("https://cad.onshape.com/signin", "does not open a document"),
        (
            &format!("https://cad.onshape.com/documents/{DOC}"),
            "a whole document",
        ),
        (
            &format!("https://cad.onshape.com/documents/{DOC}/w/{WORK}"),
            "a whole document",
        ),
        (
            &format!("https://cad.onshape.com/documents/{DOC}/w/{WORK}/e/cccc"),
            "cut off",
        ),
        (
            &format!("https://cad.onshape.com/documents/{DOC}/x/{WORK}/e/{ELEMENT}"),
            "not complete",
        ),
        (
            &format!(
                "https://cad.onshape.com/documents/{DOC}/w/{WORK}/e/{ELEMENT}?configuration=a%3"
            ),
            "configuration",
        ),
    ] {
        let e = parse_link(url).unwrap_err();
        assert_eq!(code(&e), "E_ONSHAPE_LINK", "{url}");
        assert!(e.to_string().contains(says), "{url}: {e}");
    }
}
#[test]
fn keys_only_go_to_onshape() {
    for good in ["cad.onshape.com", " CAD.onshape.com", "team.onshape.com"] {
        assert!(Client::new(&keys(), good).is_ok(), "{good}");
    }
    for bad in [
        "onshape.com",
        ".onshape.com",
        "cad.onshape.com.example.org",
        "cadonshape.com",
        "cad.onshape.com:8443",
        "x@cad.onshape.com",
        "example.org/.onshape.com",
        "127.0.0.1",
        "-a.onshape.com",
        "",
    ] {
        assert_eq!(code(&host(bad).unwrap_err()), "E_ONSHAPE_HOST", "{bad}");
    }
}
#[test]
fn keys_stay_out_of_debug_and_errors() {
    let secretive = |text: &str| {
        for private in [ACCESS, SECRET, PAIR] {
            assert!(!text.contains(private), "{text}");
        }
    };
    secretive(&format!("{:?}", keys()));
    // A server that echoes what it was sent, in every kind of answer.
    for status in [400, 401, 402, 403, 404, 429, 500, 302] {
        let server = Server::new(move |r| {
            let echo = format!(
                "{} {ACCESS} {SECRET} was refused",
                r.header("authorization")
            );
            let mut a = error(status, &echo);
            a.headers.push(("retry-after", "3600".into()));
            a.headers
                .push(("location", format!("https://example.org/{echo}")));
            a
        });
        let client = server.client();
        secretive(&format!("{client:?}"));
        let dir = tempfile::tempdir().unwrap();
        let e = server.fetch(&link(), dir.path()).unwrap_err();
        secretive(&format!("{e} {e:?} {e:#}"));
    }
    for (access, secret) in [
        ("", SECRET),
        (ACCESS, " "),
        ("a:b", SECRET),
        ("a\nb", SECRET),
    ] {
        let bad = Keys {
            access: access.into(),
            secret: secret.into(),
        };
        let e = Client::new(&bad, "cad.onshape.com").unwrap_err();
        assert_eq!(code(&e), "E_ONSHAPE_KEYS");
        secretive(&format!("{e:?}"));
    }
}

// ---- Import ----
#[test]
fn imports_an_assembly() {
    let server = Server::new(working);
    let dir = tempfile::tempdir().unwrap();
    let got = server.fetch(&link(), &dir.path().join("work")).unwrap();
    let d = &got.definition;
    assert_eq!(std::fs::read_to_string(&got.step).unwrap(), STEP);
    assert_eq!(d.source.name, "Robot 2027");
    assert_eq!(d.source.document.as_deref(), Some(link().url().as_str()));

    // Every part of every occurrence, and neither the suppressed bracket nor the sketch.
    let paths: Vec<String> = d.components.iter().map(|c| c.path.join("/")).collect();
    assert_eq!(
        paths,
        [
            "Frame <1>",
            "Intake <1>/Plate <1>",
            "Intake <1>/Roller <1>",
            "Intake <1>/Gearbox <1>/Case <1>",
            "Intake <1>/Gearbox <1>/Hub <1>",
            "Intake <2>/Plate <1>",
            "Intake <2>/Roller <1>",
            "Intake <2>/Gearbox <1>/Case <1>",
            "Intake <2>/Gearbox <1>/Hub <1>",
            "Wheel <1>",
            "Wheel <2>",
            "Bolt <1>"
        ]
    );
    let plate = &d.components[component(d, &["Intake <2>", "Plate <1>"])];
    assert_eq!(plate.name, "Plate");
    near(plate.placement.position, [-0.5, 0., 0.], "plate");
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let q = plate.placement.rotation;
    assert!(
        (q[2] - half).abs() < 1e-6 && (q[3] - half).abs() < 1e-6,
        "{q:?}"
    );
    let fixed: Vec<bool> = d.components.iter().map(|c| c.fixed).collect();
    assert_eq!(fixed.iter().filter(|f| **f).count(), 1);
    assert!(fixed[0], "the frame is fixed in Onshape");

    // Mass properties turned with the part: 90 degrees takes x to y and y to -x.
    assert_eq!(plate.mass, Some(2.));
    near(plate.com.unwrap(), [-0.5, 0.1, 0.02], "centre of mass");
    let inertia = plate.inertia.unwrap();
    for (got, want) in inertia.iter().zip([0.04, 0.01, 0.05, 0.001, -0.003, 0.002]) {
        assert!((got - want).abs() < 1e-6, "{inertia:?}");
    }
    assert_eq!(plate.material.as_deref(), Some("Aluminum - 6061"));
    assert_eq!(plate.part_number.as_deref(), Some("27-101"));
    let roller = &d.components[component(d, &["Intake <1>", "Roller <1>"])];
    assert_eq!(
        (roller.mass, roller.com),
        (None, None),
        "no material, no mass"
    );
    let wheel = &d.components[component(d, &["Wheel <2>"])];
    assert_eq!(
        (wheel.mass, wheel.material.as_deref()),
        (Some(0.2), Some("Rubber"))
    );

    assert_eq!(server.count("GET", "/translations/tr1"), 1);
    assert_eq!(got.calls as usize, server.seen().len());
    assert_eq!(got.calls, 10);
}
#[test]
fn writes_out_subassembly_mates_for_each_occurrence() {
    let server = Server::new(working);
    let dir = tempfile::tempdir().unwrap();
    let got = server.fetch(&link(), dir.path()).unwrap();
    let d = &got.definition;
    let at = |path: &[&str]| component(d, path);
    let (first, second) = (
        named(d, "Intake <1> / Roller spin"),
        named(d, "Intake <2> / Roller spin"),
    );
    assert_eq!(first.kind, MateKind::Revolute);
    assert_eq!(first.a, at(&["Intake <1>", "Roller <1>"]));
    assert_eq!(first.b, Some(at(&["Intake <1>", "Plate <1>"])));
    near(first.origin, [0.6, 0., 0.], "first roller");
    near(first.axis, [0., 1., 0.], "first axis");
    assert_eq!(second.a, at(&["Intake <2>", "Roller <1>"]));
    near(second.origin, [-0.5, 0.1, 0.], "second roller");
    near(
        second.axis,
        [-1., 0., 0.],
        "second axis turns with its intake",
    );

    // A mate to a subassembly lands on the part fastened to its origin.
    assert_eq!(named(d, "Fastened 2").a, at(&["Intake <2>", "Plate <1>"]));
    let slide = named(d, "Intake <1> / Slide");
    assert_eq!(slide.a, at(&["Intake <1>", "Gearbox <1>", "Case <1>"]));
    // Nothing inside the rigid gearbox is mated, so its parts are held together here.
    let tied = named(d, "Intake <1> / Gearbox <1> / rigid subassembly");
    assert_eq!(tied.kind, MateKind::Fastened);
    assert_eq!(tied.a, at(&["Intake <1>", "Gearbox <1>", "Hub <1>"]));
    assert_eq!(tied.b, Some(slide.a));

    // The patterned wheel gets its own axle where it stands.
    let copy = named(d, "Axle (copy 1)");
    assert_eq!((copy.a, copy.b), (at(&["Wheel <2>"]), Some(0)));
    near(copy.origin, [-0.2, 0.3, 0.05], "copied axle");
    near(copy.axis, [0., 1., 0.], "copied axis");
    // Held to the ground with the ground listed first: the axis turns round.
    let bolted = named(d, "Bolted");
    assert_eq!((bolted.a, bolted.b), (at(&["Bolt <1>"]), None));
    near(bolted.axis, [0., -1., 0.], "swapped axis");
    let group = named(d, "Group 1");
    assert_eq!(
        (group.kind, group.a),
        (MateKind::Fastened, at(&["Bolt <1>"]))
    );
    assert!(d.mates.iter().all(|m| m.name != "Unused"), "suppressed");
    assert!(d
        .mates
        .iter()
        .all(|m| m.a < d.components.len() && m.b.is_none_or(|b| b < d.components.len())));
    assert_eq!(d.mates.len(), 12, "{:?}", d.mates);
    assert_eq!(got.notes.len(), 1, "{:?}", got.notes);
    assert!(got.notes[0].contains("tangent"), "{:?}", got.notes);
}
#[test]
fn measures_limits_from_the_drawn_pose() {
    let server = Server::new(working);
    let dir = tempfile::tempdir().unwrap();
    let d = server.fetch(&link(), dir.path()).unwrap().definition;
    let close = |name: &str, want: [f64; 2]| {
        let got = named(&d, name).limits.unwrap();
        for (g, w) in got.iter().zip(want) {
            assert!((f64::from(*g) - w).abs() < 1e-5, "{name}: {got:?} {want:?}");
        }
    };
    let deg = FRAC_PI_2 / 90.;
    // Onshape says the first one is drawn at 30 degrees and 1 in.
    close("Intake <1> / Roller spin", [-60. * deg, 60. * deg]);
    close("Intake <1> / Slide", [-0.0254, 0.0254]);
    // It says nothing of the second, whose connectors coincide: drawn at zero.
    close("Intake <2> / Roller spin", [-30. * deg, 90. * deg]);
    close("Intake <2> / Slide", [0., 0.0508]);
    assert_eq!(named(&d, "Axle").limits, None);
}
#[test]
fn works_out_the_drawn_pose_without_mate_values() {
    // Onshape does not answer, and the first roller is drawn turned round its own axis.
    let server = Server::new(|r| {
        if r.path.ends_with("/matevalues") {
            return error(500, "");
        }
        if !r.is("GET", ELEMENT) {
            return working(r);
        }
        let mut a = robot();
        let list = a["rootAssembly"]["occurrences"].as_array_mut().unwrap();
        let roller = list
            .iter_mut()
            .find(|o| o["path"] == json!(["I1", "R"]))
            .unwrap();
        // Turned by +30 degrees about Y, which is the mate's axis.
        let (s, c) = (FRAC_PI_2 / 3.).sin_cos();
        roller["transform"] = json!([c, 0., s, 0.6, 0., 1., 0., 0., -s, 0., c, 0., 0., 0., 0., 1.]);
        ok(a)
    });
    let dir = tempfile::tempdir().unwrap();
    let d = server.fetch(&link(), dir.path()).unwrap().definition;
    let got = named(&d, "Intake <1> / Roller spin").limits.unwrap();
    let deg = FRAC_PI_2 as f32 / 90.;
    assert!(
        (got[0] + 60. * deg).abs() < 1e-5 && (got[1] - 60. * deg).abs() < 1e-5,
        "{got:?}"
    );
}
#[test]
fn ties_related_mates() {
    let server = Server::new(working);
    let dir = tempfile::tempdir().unwrap();
    let d = server.fetch(&link(), dir.path()).unwrap().definition;
    let index = |name: &str| d.mates.iter().position(|m| m.name == name).unwrap();
    assert_eq!(d.relations.len(), 3, "{:?}", d.relations);
    let gear = d.relations.iter().find(|r| r.name == "Gear 1").unwrap();
    assert_eq!(gear.kind, RelationKind::Gear);
    assert_eq!(
        (gear.a, gear.b),
        (index("Axle"), index("Intake <2> / Roller spin"))
    );
    assert_eq!(gear.ratio, -2.5, "meshed gears turn opposite ways");
    // The pinion leads although Onshape lists the rack first.
    let rack = d
        .relations
        .iter()
        .find(|r| r.name == "Intake <1> / Rack 1")
        .unwrap();
    assert_eq!(rack.kind, RelationKind::RackPinion);
    assert_eq!(
        (rack.a, rack.b),
        (
            index("Intake <1> / Roller spin"),
            index("Intake <1> / Slide")
        )
    );
    assert!((f64::from(rack.ratio) - 0.1 / TAU).abs() < 1e-7);
}
#[test]
fn asks_the_documented_questions() {
    let server = Server::new(working);
    let dir = tempfile::tempdir().unwrap();
    let mut link = link();
    link.configuration = Some("List_a=_500+mm;B=1".into());
    server.fetch(&link, dir.path()).unwrap();
    let seen = server.seen();
    for r in &seen {
        assert_eq!(r.header("authorization"), format!("Basic {PAIR}"));
        assert_eq!(r.header("user-agent"), "FieldlabFRC");
    }
    let configured = "configuration=List_a%3D_500%2Bmm%3BB%3D1";
    let definition = server.find("GET", ELEMENT);
    for q in [
        "includeMateFeatures=true",
        "includeNonSolids=true",
        "excludeSuppressed=true",
        configured,
    ] {
        assert!(definition.has(q), "{q} in {}", definition.query);
    }
    let bom = server.find("GET", "/bom");
    assert!(bom.has("indented=false") && bom.has("generateIfAbsent=true") && bom.has(configured));
    let export = server.find("POST", "/export/step").json();
    assert_eq!(export["storeInDocument"], false);
    assert_eq!(export["grouping"], true);
    assert_eq!(
        export["advancedParams"]["configuration"],
        "List_a=_500+mm;B=1"
    );
    // One question for each Part Studio, the linked one through the document that links it.
    let masses: Vec<_> = seen
        .iter()
        .filter(|r| r.path.ends_with("/massproperties"))
        .collect();
    assert_eq!(masses.len(), 2);
    for r in &masses {
        assert!(r.has("massAsGroup=false") && r.has("useMassPropertyOverrides=true"));
    }
    let own = format!("/partstudios/d/{DOC}/m/{MICRO}/e/{STUDIO}/massproperties");
    let linked = format!("/partstudios/d/{LIBRARY}/v/{VERSION}/e/{VENDOR}/massproperties");
    assert!(masses
        .iter()
        .any(|r| r.path == own && !r.query.contains("linkDocumentId")));
    assert!(masses
        .iter()
        .any(|r| r.path == linked && r.has(&format!("linkDocumentId={DOC}"))));
}
#[test]
fn goes_on_without_masses_materials_and_limits() {
    let server = Server::new(|r| match r.path.rsplit('/').next().unwrap() {
        "massproperties" if r.path.contains(VENDOR) => error(500, "boom"),
        "bom" | "features" => error(403, "Not allowed"),
        _ => working(r),
    });
    let dir = tempfile::tempdir().unwrap();
    let got = server.fetch(&link(), dir.path()).unwrap();
    assert!(got.definition.mates.iter().all(|m| m.limits.is_none()));
    assert!(got.definition.components.iter().any(|c| c.mass.is_some()));
    assert_eq!(got.definition.source.name, "Robot 2027", "from the export");
    let notes = got.notes.join("\n");
    for says in [
        "Mate limits could not",
        "Materials could not",
        "no masses for 1 of 2",
    ] {
        assert!(notes.contains(says), "{says}: {notes}");
    }
    assert!(!notes.contains("E_ONSHAPE"), "{notes}");

    // The yearly limit hit half way: no more questions that would fail the same way.
    let server = Server::new(|r| match r.path.rsplit('/').next().unwrap() {
        "massproperties" => error(402, "API limit"),
        _ => working(r),
    });
    let got = server.fetch(&link(), dir.path()).unwrap();
    assert_eq!(server.count("GET", "/massproperties"), 1);
    assert!(
        got.notes.iter().any(|n| n.contains("0 of 2")),
        "{:?}",
        got.notes
    );
    assert_eq!(
        got.calls as usize,
        server.seen().len() - 1,
        "refusals are free"
    );
}

// ---- Things that go wrong ----
#[test]
fn explains_refusals() {
    for (status, want, says) in [
        (401, "E_ONSHAPE_KEYS", "Check both keys"),
        (402, "E_ONSHAPE_QUOTA", "export a STEP file"),
        (403, "E_ONSHAPE_ACCESS", "permission"),
        (404, "E_ONSHAPE_MISSING", "Check the link"),
        (500, "E_ONSHAPE_SERVER", "Try again"),
        (418, "E_ONSHAPE_REPLY", "418"),
    ] {
        let server = Server::new(move |_| error(status, "Sent by\nthe server"));
        let dir = tempfile::tempdir().unwrap();
        let e = server.fetch(&link(), dir.path()).unwrap_err();
        assert_eq!(code(&e), want);
        let text = e.to_string();
        assert!(text.contains(says), "{text}");
        assert!(text.ends_with("Onshape said: Sent by the server"), "{text}");
    }
}
#[test]
fn tells_a_part_studio_from_an_assembly() {
    let server = Server::new(|r| match r.path.rsplit('/').next().unwrap() {
        "elements" => ok(
            json!([{"id": ELEMENT, "name": "Part Studio 1", "elementType": "PARTSTUDIO", "type": "Part Studio"}]),
        ),
        _ => error(400, "Wrong element type"),
    });
    let dir = tempfile::tempdir().unwrap();
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_ELEMENT");
    assert!(
        e.to_string().contains("Part Studio, which has no mates"),
        "{e}"
    );
    let mut old = link();
    old.at = At::Microversion;
    let before = server.seen().len();
    let e = server.fetch(&old, dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_LINK");
    assert_eq!(server.seen().len(), before, "refused before any call");
}
#[test]
fn waits_out_a_short_rate_limit_only() {
    let first = AtomicBool::new(true);
    let server = Server::new(move |r| {
        if first.swap(false, Ordering::Relaxed) {
            let mut a = error(429, "Slow down");
            a.headers.push(("retry-after", "1".into()));
            return a;
        }
        working(r)
    });
    let dir = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let got = server.fetch(&link(), dir.path()).unwrap();
    assert!(start.elapsed() >= Duration::from_secs(1));
    assert_eq!(got.calls, 10);
    let server = Server::new(|_| {
        let mut a = error(429, "Slow down");
        a.headers.push(("retry-after", "450".into()));
        a
    });
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_BUSY");
    assert!(e.to_string().contains("in 8 minutes"), "{e}");
    assert_eq!(server.seen().len(), 1);
}
/// Answers a download with a redirect, and everything else like Onshape.
fn moved(status: u16, to: String) -> Server {
    Server::new(move |r| {
        if r.path.contains("externaldata") {
            let mut a = error(status, "");
            a.headers.push(("location", to.clone()));
            return a;
        }
        working(r)
    })
}
#[test]
fn does_not_follow_a_redirect_away_from_onshape() {
    let other = Server::new(|_| raw(STEP));
    let dir = tempfile::tempdir().unwrap();
    // The mock stands for Onshape at its number, so by name it is a stranger's server.
    for to in [
        format!("http://localhost:{}/api/v17/file", other.port),
        format!("http://127.0.0.1:{}@localhost:{0}/api/v17/file", other.port),
        format!("//127.0.0.1:{}/api/v17/file", other.port),
        "https://bucket.s3.amazonaws.com/robot.step?X-Amz-Signature=1".into(),
    ] {
        let server = moved(307, to.clone());
        let e = server.fetch(&link(), dir.path()).unwrap_err();
        assert_eq!(code(&e), "E_ONSHAPE_REDIRECT", "{to}");
        assert!(!e.to_string().contains("file"), "{e}");
    }
    assert!(other.seen().is_empty(), "nothing reached the other host");
    // On the same host it is followed, keys and all.
    let server = Server::new(|r| {
        if r.path.contains("externaldata") {
            let mut a = error(307, "");
            a.headers.push(("location", "/api/v17/moved?x=1".into()));
            return a;
        }
        if r.path == "/moved" {
            assert_eq!(r.header("authorization"), format!("Basic {PAIR}"));
            return raw(STEP);
        }
        working(r)
    });
    assert_eq!(server.fetch(&link(), dir.path()).unwrap().calls, 11);
}
#[test]
fn signs_for_another_onshape_server_and_keeps_the_secret() {
    // The way Onshape's API key guide describes a 307: another of its servers, and a query that
    // the new signature covers. That server passes it on once more by path.
    let other = Server::new(|r| {
        if r.path == "/file" {
            let mut a = error(307, "");
            a.headers.push(("location", "/api/v17/last?B=%2F".into()));
            return a;
        }
        raw(STEP)
    });
    let to = format!("http://127.0.0.1:{}/api/v17/file?Token=a%2Bb", other.port);
    let server = moved(307, to);
    let dir = tempfile::tempdir().unwrap();
    let got = server.fetch(&link(), dir.path()).unwrap();
    assert_eq!(std::fs::read_to_string(got.step).unwrap(), STEP);
    let seen = other.seen();
    assert_eq!(seen.len(), 2);
    assert_eq!((&*seen[0].query, &*seen[1].query), ("Token=a%2Bb", "B=%2F"));
    assert_eq!(seen[1].path, "/last", "a bare path stays on that server");
    let signed = format!("On {ACCESS}:HmacSHA256:");
    for r in &seen {
        assert!(r.header("authorization").starts_with(&signed), "{r:?}");
        assert_eq!(r.header("content-type"), "application/json");
        assert!(r.header("date").ends_with(" GMT"));
        let nonce = r.header("on-nonce");
        assert!(nonce.len() >= 16 && nonce.bytes().all(|b| b.is_ascii_alphanumeric()));
        let all = format!("{r:?}");
        assert!(!all.contains(SECRET) && !all.contains(PAIR), "{all}");
    }
    assert_ne!(seen[0].header("on-nonce"), seen[1].header("on-nonce"));
    assert_ne!(
        seen[0].header("authorization"),
        seen[1].header("authorization")
    );
}
#[test]
fn gives_up_on_a_redirect_that_never_ends_and_never_moves_a_write() {
    let dir = tempfile::tempdir().unwrap();
    let server = moved(307, format!("/api/v17/documents/d/{DOC}/externaldata/x"));
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_REDIRECT");
    assert_eq!(
        server
            .seen()
            .iter()
            .filter(|r| r.path.contains("externaldata"))
            .count(),
        6
    );
    let other = Server::new(|_| ok(json!({})));
    let to = format!("http://127.0.0.1:{}/api/v17/file", other.port);
    let server = Server::new(move |r| {
        if r.method == "POST" {
            let mut a = error(307, "");
            a.headers.push(("location", to.clone()));
            return a;
        }
        working(r)
    });
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_REDIRECT");
    assert!(other.seen().is_empty());
}
#[test]
fn stops_when_asked() {
    // While the server thinks about a big assembly.
    let server = Server::new(|r| {
        std::thread::sleep(Duration::from_secs(5));
        working(r)
    });
    let dir = tempfile::tempdir().unwrap();
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(200));
            cancel.store(true, Ordering::Relaxed);
        });
        let e = server
            .client()
            .fetch(&link(), dir.path(), &|_| {}, &cancel)
            .unwrap_err();
        assert_eq!(code(&e), "E_STOP");
    });
    assert!(start.elapsed() < Duration::from_secs(2));
    // And during an optional step, which must not swallow it.
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let server = Server::new(move |r| {
        if r.path.ends_with("/bom") {
            flag.store(true, Ordering::Relaxed);
        }
        working(r)
    });
    let e = server
        .client()
        .fetch(&link(), dir.path(), &|_| {}, &cancel)
        .unwrap_err();
    assert_eq!(code(&e), "E_STOP");
    assert_eq!(server.count("POST", "/export/step"), 0);
}
#[test]
fn stops_a_download_that_hangs() {
    // Promises more than it sends, then goes quiet.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.read(&mut [0; 4096]);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 99\r\n\r\n{");
        std::thread::sleep(Duration::from_secs(20));
    });
    let client = Client::loopback(&keys(), port).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::Relaxed);
    });
    let start = Instant::now();
    let e = client
        .fetch(&link(), dir.path(), &|_| {}, &cancel)
        .unwrap_err();
    assert_eq!(code(&e), "E_STOP");
    assert!(start.elapsed() < Duration::from_secs(3));
}
#[test]
fn reports_a_failed_or_strange_export() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::new(|r| match r.path.as_str() {
        "/translations/tr1" => ok(translation("FAILED")),
        _ => working(r),
    });
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_CONVERT");
    assert!(e.to_string().ends_with("Bad surface in Plate"), "{e}");
    let server = Server::new(|r| match r.path.contains("externaldata") {
        true => raw("PK\x03\x04 a zip"),
        false => working(r),
    });
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_REPLY");
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        0,
        "nothing left behind"
    );
    let server = Server::new(|_| raw("<html>"));
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_REPLY");
}
#[test]
fn leaves_out_mates_it_cannot_place() {
    let server = Server::new(|r| {
        if !r.is("GET", ELEMENT) {
            return working(r);
        }
        let mut a = robot();
        let f = a["rootAssembly"]["features"].as_array_mut().unwrap();
        f[0]["status"] = json!("ERROR");
        f[1]["featureData"]["matedEntities"][0]["matedOccurrence"] = json!(["nowhere"]);
        // An axis that is not one.
        f[2]["featureData"]["matedEntities"][0]["matedCS"]["zAxis"] = json!([0., 0., 0.]);
        f[2]["featureData"]["matedEntities"][1]["matedCS"]["zAxis"] = json!([0., 0., 0.]);
        ok(a)
    });
    let dir = tempfile::tempdir().unwrap();
    let got = server.fetch(&link(), dir.path()).unwrap();
    let notes = got.notes.join("\n");
    assert!(
        notes.contains("1 mate was left out because Onshape shows them with an error"),
        "{notes}"
    );
    assert!(
        notes.contains("2 mates were left out because one side"),
        "{notes}"
    );
    assert!(notes.contains("1 relation was left out"), "{notes}");
    for m in &got.definition.mates {
        let n: f32 = m.axis.iter().map(|v| v * v).sum();
        assert!((n - 1.).abs() < 1e-5, "{m:?}");
    }
    let server = Server::new(|r| {
        if !r.is("GET", ELEMENT) {
            return working(r);
        }
        let mut a = robot();
        a["rootAssembly"]["occurrences"][0]["transform"][0] = json!(2.);
        ok(a)
    });
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_REPLY");
}

// ---- Pack and Go ----
/// A zip with empty stored files.
fn zip(path: &Path, names: &[&str]) {
    let (mut out, mut directory) = (vec![], vec![]);
    for name in names {
        let at = out.len() as u32;
        let n = (name.len() as u16).to_le_bytes();
        out.extend(b"PK\x03\x04");
        out.extend([0; 22]);
        out.extend(n);
        out.extend([0; 2]);
        out.extend(name.as_bytes());
        directory.extend(b"PK\x01\x02");
        directory.extend([0; 24]);
        directory.extend(n);
        directory.extend([0; 12]);
        directory.extend(at.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let count = (names.len() as u16).to_le_bytes();
    let start = out.len() as u32;
    out.extend(&directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend([count, count].concat());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    std::fs::write(path, out).unwrap();
}
const TOP: &str = "666666666666666666666666";
/// Onshape's side of a conversion. `public` is what the account's documents turn out to be.
fn converting(r: &Request, public: bool) -> Answer {
    let made = format!("/translations/d/{MADE}/w/{WORK}");
    match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/documents") => ok(json!({"jsonType": "document", "id": MADE, "public": public,
            "defaultWorkspace": {"id": WORK, "name": "Main"}})),
        ("POST", p) if p == made => {
            ok(json!({"id": "tr2", "requestState": "ACTIVE", "documentId": MADE}))
        }
        ("GET", "/translations/tr2") => ok(
            json!({"id": "tr2", "requestState": "DONE", "documentId": MADE,
            "resultDocumentId": MADE, "resultWorkspaceId": WORK, "resultElementIds": [INTAKE, TOP, STUDIO]}),
        ),
        ("GET", p) if p == format!("/documents/d/{MADE}/w/{WORK}/elements") => ok(json!([
            {"id": ELEMENT, "name": "Assembly 1", "elementType": "ASSEMBLY"},
            {"id": STUDIO, "name": "Plate", "elementType": "PARTSTUDIO"},
            {"id": INTAKE, "name": "Intake", "elementType": "ASSEMBLY"},
            {"id": TOP, "name": "Robot", "elementType": "ASSEMBLY"}])),
        ("DELETE", p) if p == format!("/documents/{MADE}") => ok(json!({})),
        _ => working(&Request {
            path: r.path.replace(MADE, DOC).replace(TOP, ELEMENT),
            ..r.clone()
        }),
    }
}
fn pack(server: &Server, zip: &Path, keep: bool, public: bool) -> anyhow::Result<Link> {
    server
        .client()
        .convert_pack(zip, keep, public, &|_| {}, &AtomicBool::new(false))
}
#[test]
fn converts_a_pack_and_go() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Robot.zip");
    zip(&file, &["Plate.SLDPRT", "Intake.SLDASM", "robot.sldasm"]);
    let server = Server::new(|r| converting(r, false));
    let link = pack(&server, &file, false, false).unwrap();
    assert_eq!((link.document.as_str(), link.element.as_str()), (MADE, TOP));
    assert!(link.temporary());
    assert_eq!(server.find("POST", "/documents").json()["isPublic"], false);
    let upload = server.find("POST", &format!("/w/{WORK}"));
    let text = String::from_utf8_lossy(&upload.body);
    let kind = upload.header("content-type");
    let boundary = kind.strip_prefix("multipart/form-data; boundary=").unwrap();
    assert!(text.ends_with(&format!("\r\n--{boundary}--\r\n")));
    for field in [
        "name=\"storeInDocument\"\r\n\r\ntrue\r\n",
        "name=\"flattenAssemblies\"\r\n\r\nfalse\r\n",
        "name=\"file\"; filename=\"Robot.zip\"",
    ] {
        assert!(text.contains(field), "{field}");
    }
    let bytes = std::fs::read(&file).unwrap();
    assert!(
        upload.body.windows(bytes.len()).any(|w| w == bytes),
        "whole file"
    );
    assert_eq!(server.count("DELETE", MADE), 0, "still needed");

    // Reading it back removes it, and leaves no dead link.
    let got = server.fetch(&link, &dir.path().join("out")).unwrap();
    assert_eq!(server.count("DELETE", MADE), 1);
    assert!(server.find("DELETE", MADE).has("forever=true"));
    assert_eq!(got.definition.source.document, None);
    assert_eq!(got.definition.source.name, "Robot");

    let kept = pack(&server, &file, true, false).unwrap();
    assert!(!kept.temporary());
    server.fetch(&kept, &dir.path().join("out")).unwrap();
    discard(&keys(), &kept).unwrap();
    assert_eq!(server.count("DELETE", MADE), 1, "a kept document stays");
}
#[test]
fn finds_the_top_assembly_by_size() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Robot.zip");
    zip(&file, &["Robot.SLDASM"]);
    let server = Server::new(|r| {
        if r.path.ends_with("/elements") {
            return ok(json!([
                {"id": INTAKE, "name": "Part A", "elementType": "ASSEMBLY"},
                {"id": TOP, "name": "Part B", "elementType": "ASSEMBLY"}]));
        }
        if r.is("GET", INTAKE) {
            return ok(json!({"rootAssembly": {"occurrences": [{"path": ["a"]}]}}));
        }
        converting(r, false)
    });
    assert_eq!(pack(&server, &file, true, false).unwrap().element, TOP);
}
#[test]
fn asks_before_anything_public() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Robot.zip");
    zip(&file, &["Robot.SLDASM"]);
    // The account makes public documents although a private one was asked for.
    let server = Server::new(|r| converting(r, true));
    let e = pack(&server, &file, false, false).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_PUBLIC");
    assert!(e.to_string().contains("Nothing was uploaded"), "{e}");
    assert_eq!(server.count("POST", &format!("/w/{WORK}")), 0);
    assert_eq!(
        server.count("DELETE", MADE),
        1,
        "the empty document goes too"
    );
    let said = Mutex::new(vec![]);
    let go = AtomicBool::new(false);
    server
        .client()
        .convert_pack(
            &file,
            false,
            true,
            &|s| said.lock().unwrap().push(s.to_owned()),
            &go,
        )
        .unwrap();
    let said = said.into_inner().unwrap();
    assert!(
        said.iter()
            .any(|s| s.contains("PUBLIC") && s.contains("Mates do not survive")),
        "{said:?}"
    );

    // Or it refuses the private one outright.
    let server = Server::new(|r| {
        if r.is("POST", "/documents") && r.json()["isPublic"] == false {
            return error(403, "Private documents are not available");
        }
        converting(r, true)
    });
    let e = pack(&server, &file, false, false).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_PUBLIC");
    assert_eq!(server.seen().len(), 1);
    pack(&server, &file, false, true).unwrap();
}
#[test]
fn cleans_up_after_a_failed_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Robot.zip");
    zip(&file, &["Robot.SLDASM"]);
    let failing = |r: &Request| match r.path.as_str() {
        "/translations/tr2" => {
            ok(json!({"id": "tr2", "requestState": "FAILED", "failureReason": "Missing part"}))
        }
        _ => converting(r, false),
    };
    let server = Server::new(failing);
    let e = pack(&server, &file, true, false).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_CONVERT");
    assert_eq!(
        server.count("DELETE", MADE),
        1,
        "even when asked to keep a good one"
    );

    // Deleting fails as well: the user is told where the document is.
    let server = Server::new(move |r| match r.method.as_str() {
        "DELETE" => error(403, "No delete permission"),
        _ => failing(r),
    });
    let e = pack(&server, &file, false, false).unwrap_err().to_string();
    assert!(e.starts_with("E_ONSHAPE_CONVERT"), "{e}");
    assert!(
        e.contains("could not be deleted") && e.contains(MADE),
        "{e}"
    );
    assert_eq!(
        server.count("DELETE", MADE),
        2,
        "for good, then to the trash"
    );

    // An import that fails after a good conversion.
    let server = Server::new(|r| match r.path.ends_with("/export/step") {
        true => error(500, ""),
        false => converting(r, false),
    });
    let link = pack(&server, &file, false, false).unwrap();
    server.fetch(&link, dir.path()).unwrap_err();
    assert_eq!(server.count("DELETE", MADE), 1);

    // Cancelled while Onshape works.
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let server = Server::new(move |r| {
        if r.is("POST", &format!("/w/{WORK}")) {
            flag.store(true, Ordering::Relaxed);
        }
        converting(r, false)
    });
    let e = server
        .client()
        .convert_pack(&file, false, false, &|_| {}, &cancel)
        .unwrap_err();
    assert_eq!(code(&e), "E_STOP");
    assert_eq!(server.count("DELETE", MADE), 1);
}
#[test]
fn checks_the_zip_before_asking_onshape() {
    let dir = tempfile::tempdir().unwrap();
    let go = AtomicBool::new(false);
    for (name, inside, says) in [
        ("Robot.zip", vec!["Robot.SLDPRT"], "no SolidWorks assembly"),
        ("My robot.zip", vec!["Robot.SLDASM"], "to Robot.zip"),
        ("Empty.zip", vec![], "no SolidWorks assembly"),
    ] {
        let file = dir.path().join(name);
        zip(&file, &inside);
        // The real host: a call would fail differently.
        let e =
            convert_pack(&keys(), "cad.onshape.com", &file, false, true, &|_| {}, &go).unwrap_err();
        assert_eq!(code(&e), "E_ONSHAPE_PACK");
        assert!(e.to_string().contains(says), "{e}");
    }
    let file = dir.path().join("Robot.zip");
    std::fs::write(&file, "not a zip").unwrap();
    let e = convert_pack(&keys(), "cad.onshape.com", &file, false, true, &|_| {}, &go).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_PACK");
}

// ---- Found in review ----
/// Imports `root` with `subs`, answering everything else as usual.
fn import(root: Value, subs: Value) -> Fetched {
    let whole = json!({"rootAssembly": root, "subAssemblies": subs});
    let server = Server::new(move |r| match r.is("GET", ELEMENT) {
        true => ok(whole.clone()),
        false => working(r),
    });
    let dir = tempfile::tempdir().unwrap();
    server.fetch(&link(), dir.path()).unwrap()
}
fn at(origin: [f64; 3]) -> Value {
    json!({"xAxis": [1., 0., 0.], "yAxis": [0., 1., 0.], "zAxis": [0., 0., 1.], "origin": origin})
}
/// Pairs of part names a Fastened mate holds together, in order; "ground" for none.
fn held(d: &Definition) -> Vec<String> {
    let name = |i: usize| d.components[i].path.join("/");
    let mut out: Vec<String> = d
        .mates
        .iter()
        .filter(|m| m.kind == MateKind::Fastened)
        .map(|m| format!("{} {}", name(m.a), m.b.map_or("ground".into(), name)))
        .collect();
    out.sort();
    out
}
#[test]
fn places_mates_two_subassemblies_deep() {
    let mut root = assembly(
        ELEMENT,
        json!([sub("A1", "A <1>", INTAKE), sub("A2", "A <2>", INTAKE)]),
        json!([
            // Gone, and ahead of everything, so indices have to follow what is kept.
            mate("bad", "Bad", "REVOLUTE", (&["nowhere"], at([0.; 3])), (&[], at([0.; 3]))),
            {"id": "g", "featureType": "mateRelation", "suppressed": false, "status": "OK", "featureData":
                {"name": "Gear", "relationType": "GEAR", "relationRatio": 3.0, "reverseDirection": true,
                "mates": [{"featureId": "spin", "occurrence": ["A2", "B1"]}, {"featureId": "spin", "occurrence": ["A1", "B2"]}]}}
        ]),
    );
    // A1 is turned 90 degrees about X at x = 1, A2 180 degrees about Z at x = -1. Inside each,
    // B1 is turned 90 degrees about Z at y = 2 and B2 is not moved. Products worked out by hand.
    let a1 = [
        1., 0., 0., 1., 0., 0., -1., 0., 0., 1., 0., 0., 0., 0., 0., 1.,
    ];
    let a2 = [
        -1., 0., 0., -1., 0., -1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let a1b1 = [
        0., -1., 0., 1., 0., 0., -1., 0., 1., 0., 0., 2., 0., 0., 0., 1.,
    ];
    let a2b1 = [
        0., 1., 0., -1., -1., 0., 0., -2., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let mut all = vec![occurrence(&["A1"], a1), occurrence(&["A2"], a2)];
    for (a, b, m) in [
        ("A1", "B1", a1b1),
        ("A1", "B2", a1),
        ("A2", "B1", a2b1),
        ("A2", "B2", a2),
    ] {
        all.push(occurrence(&[a, b], m));
        all.push(occurrence(&[a, b, "K"], m));
        all.push(occurrence(&[a, b, "Q"], m));
    }
    root["occurrences"] = json!(all);
    let a = assembly(
        INTAKE,
        json!([sub("B1", "B <1>", GEARBOX), sub("B2", "B <2>", GEARBOX)]),
        json!([]),
    );
    let b = assembly(
        GEARBOX,
        json!([
            part("K", "Case <1>", STUDIO, "JCD"),
            part("Q", "Shaft <1>", STUDIO, "JHD")
        ]),
        json!([
            {"id": "off", "featureType": "mate", "suppressed": true, "status": "OK", "featureData": {}},
            mate("spin", "Spin", "REVOLUTE", (&["Q"], at([3., 0., 0.])), (&["K"], at([3., 0., 0.])))
        ]),
    );
    let d = import(root, json!([a, b])).definition;
    for (name, origin, axis) in [
        ("A <1> / B <1> / Spin", [1., 0., 5.], [0., -1., 0.]),
        ("A <1> / B <2> / Spin", [4., 0., 0.], [0., -1., 0.]),
        ("A <2> / B <1> / Spin", [-1., -5., 0.], [0., 0., 1.]),
        ("A <2> / B <2> / Spin", [-4., 0., 0.], [0., 0., 1.]),
    ] {
        let m = named(&d, name);
        near(m.origin, origin, name);
        near(m.axis, axis, name);
        let path = &d.components[m.a].path;
        assert_eq!(
            path.join(" / "),
            name.replace("Spin", "Shaft <1>"),
            "{path:?}"
        );
    }
    assert_eq!((d.mates.len(), d.relations.len()), (4, 1));
    let gear = &d.relations[0];
    assert_eq!(d.mates[gear.a].name, "A <2> / B <1> / Spin");
    assert_eq!(d.mates[gear.b].name, "A <1> / B <2> / Spin");
    assert_eq!(gear.ratio, 3.);
}
#[test]
fn holds_a_rigid_subassembly_together() {
    // A case nobody mated, a shaft with a gear on it, and a loose pin.
    let mut root = assembly(ELEMENT, json!([sub("G", "Box <1>", GEARBOX)]), json!([]));
    let still = pose(0., [0.; 3]);
    let mut all = vec![occurrence(&["G"], still)];
    for id in ["C", "S", "W", "N"] {
        all.push(occurrence(&["G", id], still));
    }
    root["occurrences"] = json!(all);
    let mut inside = assembly(
        GEARBOX,
        json!([
            part("C", "Case", STUDIO, "JCD"),
            part("S", "Shaft", STUDIO, "JHD"),
            part("W", "Gear", STUDIO, "JGD"),
            part("N", "Pin", STUDIO, "JND")
        ]),
        json!([mate(
            "m",
            "Key",
            "FASTENED",
            (&["W"], at([0.; 3])),
            (&["S"], at([0.; 3]))
        )]),
    );
    inside["isRigid"] = json!(true);
    let d = import(root, json!([inside])).definition;
    assert_eq!(
        held(&d),
        [
            "Box <1>/Gear Box <1>/Shaft",
            "Box <1>/Pin Box <1>/Case",
            "Box <1>/Shaft Box <1>/Case"
        ],
        "the shaft and its gear are tied to the case once"
    );
}
#[test]
fn does_not_ground_what_is_only_fixed_in_a_subassembly() {
    let still = pose(0., [0.; 3]);
    let fixed = |path: &[&str]| {
        let mut o = occurrence(path, still);
        o["fixed"] = json!(true);
        o
    };
    let sketch = json!({"id": "S", "name": "Layout <1>", "type": "Feature", "suppressed": false});
    let spin =
        |a: &[&str], b: &[&str]| mate("sp", "Spin", "REVOLUTE", (a, at([0.; 3])), (b, at([0.; 3])));
    let mut root = assembly(
        ELEMENT,
        json!([
            part("F", "Frame", STUDIO, "JFD"),
            sub("I", "Arm", INTAKE),
            sketch.clone()
        ]),
        json!([
            spin(&["I"], &["F"]),
            // The layout sketch is fastened to the origin, and the frame to the sketch.
            mate(
                "a",
                "Hold",
                "FASTENED",
                (&["S"], at([0.; 3])),
                (&[], at([0.; 3]))
            ),
            mate(
                "b",
                "Seat",
                "FASTENED",
                (&["F"], at([0.; 3])),
                (&["S"], at([0.; 3]))
            )
        ]),
    );
    root["occurrences"] = json!([
        occurrence(&["F"], still),
        occurrence(&["S"], still),
        occurrence(&["I"], still),
        occurrence(&["I", "T"], still),
        fixed(&["I", "P"]),
        fixed(&["I", "Q"]),
        fixed(&["I", "S"])
    ]);
    // One end only: the other is the subassembly's own origin.
    let mut one = spin(&["T"], &[]);
    one["id"] = json!("one");
    one["featureData"]["name"] = json!("Wrist");
    let ends = one["featureData"]["matedEntities"].as_array_mut().unwrap();
    ends.pop();
    let mut slide = spin(&["T"], &["S"]);
    slide["id"] = json!("two");
    slide["featureData"]["name"] = json!("On sketch");
    let arm = assembly(
        INTAKE,
        json!([
            part("T", "Tip", STUDIO, "JRD"),
            part("P", "Plate", STUDIO, "JPD"),
            part("Q", "Rib", STUDIO, "JQD"),
            sketch
        ]),
        json!([one, slide]),
    );
    let got = import(root, json!([arm]));
    let d = &got.definition;
    let i = |path: &[&str]| component(d, path);
    assert!(d.components.iter().all(|c| !c.fixed), "{:?}", d.components);
    let (tip, plate) = (i(&["Arm", "Tip"]), i(&["Arm", "Plate"]));
    for name in ["Arm / Wrist", "Arm / On sketch"] {
        assert_eq!((named(d, name).a, named(d, name).b), (tip, Some(plate)));
    }
    assert_eq!(
        (named(d, "Spin").a, named(d, "Spin").b),
        (plate, Some(i(&["Frame"])))
    );
    assert_eq!(held(d), ["Arm/Rib Arm/Plate", "Frame ground"]);
    assert_eq!(got.notes, Vec::<String>::new());
}
#[test]
fn says_when_a_copy_of_a_copy_gets_no_mates() {
    let still = pose(0., [0.; 3]);
    let ids = ["W1", "W2", "W3", "F"];
    let parts: Vec<Value> = ids.iter().map(|i| part(i, i, STUDIO, "JWD")).collect();
    let mut root = assembly(
        ELEMENT,
        json!(parts),
        json!([mate(
            "m",
            "Axle",
            "REVOLUTE",
            (&["W1"], at([0.; 3])),
            (&["F"], at([0.; 3]))
        )]),
    );
    root["patterns"] = json!([
        {"suppressed": false, "seedToPatternInstances": {"W1": ["W2"]}},
        {"suppressed": false, "seedToPatternInstances": {"W2": ["W3"]}}]);
    let all: Vec<Value> = ids.iter().map(|i| occurrence(&[i], still)).collect();
    root["occurrences"] = json!(all);
    let got = import(root, json!([]));
    assert_eq!(got.definition.mates.len(), 2);
    assert!(
        got.notes
            .iter()
            .any(|n| n.starts_with("1 pattern copy was left without mates")),
        "{:?}",
        got.notes
    );
}
#[test]
fn keeps_the_limits_it_could_read() {
    // The root's features are refused, the intake's are not.
    let server = Server::new(|r| {
        if r.is("GET", "/features") && r.path.contains(ELEMENT) {
            return error(403, "Not yours");
        }
        working(r)
    });
    let dir = tempfile::tempdir().unwrap();
    let got = server.fetch(&link(), dir.path()).unwrap();
    assert!(named(&got.definition, "Intake <1> / Slide")
        .limits
        .is_some());
    let notes = got.notes.join("\n");
    assert!(
        notes.contains("Mate limits could not be read from 1 of 2 assemblies (Onshape refused"),
        "{notes}"
    );
}
#[test]
fn does_not_guess_a_material_between_configurations() {
    let with = |second: &'static str| {
        let server = Server::new(move |r| {
            if !r.is("GET", "/bom") {
                return working(r);
            }
            let mut b = bom();
            let rows = b["rows"].as_array_mut().unwrap();
            for (row, material) in [(0, "Steel"), (1, second)] {
                rows[row] = json!({"itemSource": {"documentId": DOC, "elementId": STUDIO, "partId": "JPD",
                    "configuration": format!("Size={row}")}, "headerIdToValue": {"h1": material}});
            }
            ok(b)
        });
        let dir = tempfile::tempdir().unwrap();
        let d = server.fetch(&link(), dir.path()).unwrap().definition;
        let plate = component(&d, &["Intake <1>", "Plate <1>"]);
        d.components[plate].material.clone()
    };
    assert_eq!(with("Brass"), None);
    assert_eq!(with("Steel").as_deref(), Some("Steel"));
}
#[test]
fn reaches_linked_parts_through_the_robot_document() {
    // A part of another document that names no version.
    let server = Server::new(|r| {
        if !r.is("GET", ELEMENT) {
            return working(r);
        }
        let mut a = robot();
        for i in [3, 4] {
            let wheel = a["rootAssembly"]["instances"][i].as_object_mut().unwrap();
            wheel.remove("documentVersion");
        }
        ok(a)
    });
    let dir = tempfile::tempdir().unwrap();
    server.fetch(&link(), dir.path()).unwrap();
    let r = server.find("GET", &format!("/m/{MICRO}/e/{VENDOR}/massproperties"));
    assert!(r.has(&format!("linkDocumentId={DOC}")), "{}", r.query);
}
#[test]
fn sits_through_a_hiccup_while_onshape_converts() {
    let looks = Mutex::new(0);
    let server = Server::new(move |r| {
        if r.path != "/translations/tr1" {
            return working(r);
        }
        let mut looks = looks.lock().unwrap();
        *looks += 1;
        match *looks {
            1 | 2 => error(502, "Bad gateway"),
            _ => working(r),
        }
    });
    let dir = tempfile::tempdir().unwrap();
    server.fetch(&link(), dir.path()).unwrap();
    // But not through a lasting failure.
    let server = Server::new(|r| match r.path.as_str() {
        "/translations/tr1" => error(502, "Bad gateway"),
        _ => working(r),
    });
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_SERVER");
    assert_eq!(server.count("GET", "/translations/tr1"), 4);
}
#[test]
fn does_not_trust_a_strange_retry_after() {
    for second in ["18446744073709551615", "-1", "0"] {
        let count = Mutex::new(0);
        let server = Server::new(move |r| {
            let mut n = count.lock().unwrap();
            *n += 1;
            let after = match *n {
                1 => "0",
                2 if second != "-1" => second,
                _ => return working(r),
            };
            let mut a = error(429, "Slow down");
            a.headers.push(("retry-after", after.into()));
            a
        });
        let dir = tempfile::tempdir().unwrap();
        let start = Instant::now();
        let got = server.fetch(&link(), dir.path());
        assert!(start.elapsed() >= Duration::from_secs(1), "not at once");
        assert_eq!(got.is_err(), second.len() > 2, "{second}");
    }
}
#[test]
fn keys_stay_out_of_reasons_and_notes() {
    let secretive = |text: &str| {
        for private in [ACCESS, SECRET, PAIR.trim_end_matches('=')] {
            assert!(!text.contains(private), "{text}");
        }
    };
    // The padding of the header percent-encoded, as in an echoed address.
    let echo = |r: &Request| {
        let sent = r.header("authorization").replace('=', "%3D");
        format!("{sent} {ACCESS}:{SECRET}")
    };
    let dir = tempfile::tempdir().unwrap();
    let server = Server::new(move |r| match r.path.as_str() {
        "/translations/tr1" => {
            ok(json!({"id": "tr1", "requestState": "FAILED", "failureReason": echo(r)}))
        }
        _ => working(r),
    });
    let e = server.fetch(&link(), dir.path()).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_CONVERT");
    secretive(&format!("{e} {e:?} {e:#}"));
    let server = Server::new(move |r| match r.path.rsplit('/').next().unwrap() {
        "massproperties" | "bom" | "features" => error(402, &echo(r)),
        _ => working(r),
    });
    let got = server.fetch(&link(), dir.path()).unwrap();
    assert_eq!(got.notes.len(), 4, "{:?}", got.notes);
    secretive(&format!("{got:?}"));
}
#[test]
fn never_loses_track_of_a_document_it_made() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Robot.zip");
    zip(&file, &["Robot.SLDASM"]);
    // Cancelled while Onshape makes the document: the answer is still read, and the document
    // removed.
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let server = Server::new(move |r| {
        if r.is("POST", "/documents") {
            flag.store(true, Ordering::Relaxed);
        }
        converting(r, false)
    });
    let e = server
        .client()
        .convert_pack(&file, false, false, &|_| {}, &cancel)
        .unwrap_err();
    assert_eq!(code(&e), "E_STOP");
    assert_eq!(server.count("DELETE", MADE), 1);
    assert_eq!(server.count("POST", &format!("/w/{WORK}")), 0);

    // No answer that names it: the user is told what to look for, cancelled or not.
    for (status, want) in [
        (0, "E_ONSHAPE_NETWORK"),
        (200, "E_ONSHAPE_REPLY"),
        (502, "E_ONSHAPE_SERVER"),
    ] {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let server = Server::new(move |_| {
            flag.store(status != 200, Ordering::Relaxed);
            Answer {
                status,
                ..raw("<html>")
            }
        });
        let e = server
            .client()
            .convert_pack(&file, false, false, &|_| {}, &cancel)
            .unwrap_err();
        assert_eq!(code(&e), want);
        assert!(
            e.to_string().contains("\"Fieldlab import (temporary)\""),
            "{e}"
        );
        assert_eq!(server.seen().len(), 1, "not made twice");
    }

    // The connection drops during the upload and is still down for the first delete.
    let drops = Mutex::new(0);
    let server = Server::new(move |r| {
        let gone = Answer {
            status: 0,
            ..raw("")
        };
        let mut drops = drops.lock().unwrap();
        if r.is("POST", &format!("/w/{WORK}")) || (r.method == "DELETE" && *drops == 0) {
            *drops += usize::from(r.method == "DELETE");
            return gone;
        }
        converting(r, false)
    });
    let e = pack(&server, &file, false, false).unwrap_err().to_string();
    assert!(!e.contains("could not be deleted"), "{e}");
    assert_eq!(server.count("DELETE", MADE), 2);
}
#[test]
fn does_not_return_the_empty_assembly_of_a_new_document() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Robot.zip");
    zip(&file, &["Robot.SLDASM"]);
    let server = Server::new(|r| {
        if r.path.ends_with("/elements") {
            return ok(json!([{"id": ELEMENT, "name": "Assembly 1", "elementType": "ASSEMBLY"}]));
        }
        if r.is("GET", ELEMENT) {
            return ok(json!({"rootAssembly": {"occurrences": []}}));
        }
        converting(r, false)
    });
    let e = pack(&server, &file, true, false).unwrap_err();
    assert_eq!(code(&e), "E_ONSHAPE_PACK");
    assert_eq!(server.count("DELETE", MADE), 1);
}
