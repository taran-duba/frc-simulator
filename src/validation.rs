//! One coverage report for season authors, the desktop inspector and result exports.
use crate::model::{Season, Status};
use serde_json::{json, Value};

pub fn report(s: &Season) -> Value {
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
