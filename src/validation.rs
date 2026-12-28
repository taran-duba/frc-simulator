//! One coverage report for season authors, the desktop inspector and result exports.
use crate::model::{Season, Status};
use serde_json::{json, Value};

pub(crate) fn legacy(s: &Season) -> Value {
    let coverage: Vec<_> = s
        .coverage
        .iter()
        .enumerate()
        .map(|(index, c)| {
            let severity = match c.status {
                Status::Automatic => "info",
                Status::Unsupported if c.required => "blocker",
                Status::Unsupported | Status::Manual => "warning",
                Status::Approximate => "estimate",
            };
            let rules: Vec<_> = s
                .rules
                .iter()
                .flatten()
                .filter(|r| r.source == c.source)
                .map(|r| &r.id)
                .collect();
            json!({"path":format!("/coverage/{index}"),"source":c.source,"required":c.required,
            "status":c.status,"severity":severity,"impact":c.impact,"rules":rules,
            "review":c.status!=Status::Automatic})
        })
        .collect();
    let error = s.validate().err().map(|e| e.to_string());
    json!({"validation_version":1,"id":s.id,"revision":s.revision,"manual":s.manual,"variant":s.variant,
        "draft":true,"valid":error.is_none(),"error":error,"human_review_required":true,
        "scope":"Declared coverage only. Check for omitted rules against the manual.",
        "coverage":coverage,"units":"m","field":s.field,"cad_offset":s.cad_offset,"cad_rotation":s.cad_rotation})
}

pub fn report(s: &Season) -> Value {
    let mut v = legacy(s);
    v["validation_version"] = json!(2);
    v["playable"] = v["valid"].clone();
    v["review_status"] = json!(if s.evidence.is_some() {
        "Human review required"
    } else {
        "Legacy · evidence missing"
    });
    v["registration"] = json!({"state":"missing"});
    // Not errors: what a valid season can still get wrong, each with what to add.
    v["advice"] = json!(if v["valid"] == json!(true) {
        crate::advice::season(s)
    } else {
        vec![]
    });
    v["evidence"] = json!(s.evidence);
    for row in v["coverage"].as_array_mut().unwrap() {
        let builtin = s
            .evidence
            .as_ref()
            .and_then(|e| e.builtins.get(row["source"].as_str()?));
        row["builtin"] = json!(builtin);
        if builtin.is_none() && row["rules"] == json!([]) {
            row["unmapped"] = json!(true);
        }
    }
    v
}

/// Optional season data that is missing and what the app shows instead. Nothing here makes a season
/// invalid.
pub fn missing_names(s: &Season) -> Vec<String> {
    (s.phases.iter().enumerate())
        .filter(|(_, p)| p.label.is_none())
        .map(|(i, p)| {
            format!(
                "/phases/{i} has no label, so the driver reads its id \"{}\". Add the name the manual gives this period, such as \"Shift 2\".",
                p.id
            )
        })
        .collect()
}

/// What each robot measures against each declared limit, so nobody has to build an illegal robot
/// to see how a limit is counted. Not part of the stored package report.
pub fn robot_limits(s: &Season) -> Value {
    let Some(limits) = &s.robot_limits else {
        return Value::Null;
    };
    s.robots
        .iter()
        .map(|r| {
            let rows: Vec<_> = crate::limits::measure(limits, r)
                .iter()
                .map(|m| {
                    json!({"limit":m.what,"value":m.value,"max":m.limit.max,
                        "unit":match m.unit { crate::limits::Unit::Mass => "kg", crate::limits::Unit::Length => "m", crate::limits::Unit::Count => "pieces" },"source":m.limit.source,"over":m.over()})
                })
                .collect();
            json!({"robot":r.id,"measured":rows})
        })
        .collect()
}
