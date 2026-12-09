//! The simulator for the browser: missions in as JSON, results out as JSON plus one
//! `Float64Array` per body track (see `ascent_sim::record::FIELDS` for the columns).

use ascent_sim::{MissionSpec, SimResult, catalog};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

/// Built-in missions, vehicles, payloads and launch sites.
#[wasm_bindgen(js_name = catalogJson)]
pub fn catalog_json() -> String {
    serde_json::to_string(&catalog::catalog()).expect("catalog serializes")
}

#[wasm_bindgen]
pub struct Run {
    inner: SimResult,
}

#[wasm_bindgen]
impl Run {
    /// Everything but the tracks: `{ info, bodies, events, summary }`.
    #[wasm_bindgen(js_name = resultJson)]
    pub fn result_json(&self) -> String {
        let r = &self.inner;
        serde_json::json!({ "info": r.info, "bodies": r.bodies, "events": r.events, "summary": r.summary }).to_string()
    }

    #[wasm_bindgen(js_name = bodyCount)]
    pub fn body_count(&self) -> usize {
        self.inner.tracks.len()
    }

    /// A body's samples, row-major.
    pub fn track(&self, body: usize) -> js_sys::Float64Array {
        js_sys::Float64Array::from(self.inner.tracks[body].as_slice())
    }
}

/// Runs a mission given as JSON (`MissionSpec`).
#[wasm_bindgen]
pub fn simulate(mission_json: &str) -> Result<Run, JsError> {
    let mission: MissionSpec =
        serde_json::from_str(mission_json).map_err(|e| JsError::new(&format!("Invalid mission: {e}")))?;
    let inner = ascent_sim::simulate(&mission).map_err(|e| JsError::new(&e))?;
    Ok(Run { inner })
}
