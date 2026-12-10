//! The simulator for the browser: missions in as JSON, results out as JSON plus one
//! `Float64Array` per body track (see `ascent_sim::record::FIELDS` for the columns).

use ascent_sim::atmosphere::{Atmosphere, Sounding};
use ascent_sim::vehicle::{PayloadSpec, VehicleSpec};
use ascent_sim::{MissionSpec, SimResult, catalog, design, optics};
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

/// A design on paper, as JSON `{ problem, performance }`: what's wrong with the vehicle and payload
/// (given as JSON) if they can't fly together, otherwise the rocket equation through their burns.
#[wasm_bindgen(js_name = designJson)]
pub fn design_json(vehicle_json: &str, payload_json: &str) -> Result<String, JsError> {
    let vehicle: VehicleSpec =
        serde_json::from_str(vehicle_json).map_err(|e| JsError::new(&format!("Invalid vehicle: {e}")))?;
    let payload: PayloadSpec =
        serde_json::from_str(payload_json).map_err(|e| JsError::new(&format!("Invalid payload: {e}")))?;
    let out = match design::check(&vehicle, &payload) {
        Ok(()) => serde_json::json!({ "problem": null, "performance": design::performance(&vehicle, &payload) }),
        Err(problem) => serde_json::json!({ "problem": problem, "performance": null }),
    };
    Ok(out.to_string())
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

    /// A body's nozzle-skirt temperatures, row-major (see `ascent_sim::skirt::record`).
    pub fn wall(&self, body: usize) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.walls[body].as_slice())
    }

    /// The exhaust cloud, sample by sample and lump by lump (see `ascent_sim::cloud::CLOUD_FIELDS`).
    pub fn cloud(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.cloud.as_slice())
    }

    /// The stack's exhaust jet, firing by firing and station by station (see
    /// `ascent_sim::cloud::JET_FIELDS`).
    pub fn jet(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.jet.as_slice())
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

/// The tables the renderer's sky, haze and lighting read (see `ascent_sim::optics`).
#[wasm_bindgen]
pub struct Sky {
    inner: optics::SkyTables,
}

#[wasm_bindgen]
impl Sky {
    pub fn transmittance(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.transmittance.as_slice())
    }

    #[wasm_bindgen(js_name = multipleScattering)]
    pub fn multiple_scattering(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.multiple_scattering.as_slice())
    }

    pub fn irradiance(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.irradiance.as_slice())
    }

    pub fn density(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.density.as_slice())
    }

    pub fn pressure(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.inner.pressure.as_slice())
    }

    /// Rayleigh at standard density, aerosol scattering and extinction at the surface, and ozone
    /// absorption at its peak, m⁻¹, three channels each.
    pub fn coefficients(&self) -> js_sys::Float64Array {
        let t = &self.inner;
        let all: Vec<f64> = [t.rayleigh, t.mie_scattering, t.mie_extinction, t.ozone].concat();
        js_sys::Float64Array::from(all.as_slice())
    }
}

/// Sky tables for the air of a mission's weather (a `Sounding` as JSON), or the standard
/// atmosphere's.
#[wasm_bindgen(js_name = skyTables)]
pub fn sky_tables(weather_json: Option<String>) -> Result<Sky, JsError> {
    let sounding = weather_json
        .map(|w| serde_json::from_str::<Sounding>(&w))
        .transpose()
        .map_err(|e| JsError::new(&format!("Invalid weather: {e}")))?;
    Ok(Sky {
        inner: optics::SkyTables::new(&Atmosphere::new(sounding)),
    })
}

/// The tables' sizes and the constants the renderer's shaders share with them, as JSON.
#[wasm_bindgen(js_name = skyLayout)]
pub fn sky_layout() -> String {
    serde_json::json!({
        "top": optics::TOP,
        "transmittance": optics::TRANSMITTANCE_SIZE,
        "multipleScattering": optics::MULTIPLE_SCATTERING_SIZE,
        "irradiance": optics::IRRADIANCE_SIZE,
        "densitySamples": optics::DENSITY_SAMPLES,
        "sunRadius": optics::SUN_RADIUS,
        "aerosolAsymmetry": optics::AEROSOL_ASYMMETRY,
        "aerosolScaleHeight": optics::AEROSOL_SCALE_HEIGHT,
        "groundAlbedo": optics::GROUND_ALBEDO,
        "sunAt1Au": optics::sun_illuminance(1.0),
        "blackbodySamples": optics::BLACKBODY_SAMPLES,
        "blackbodyRange": optics::BLACKBODY_RANGE,
    })
    .to_string()
}

/// Blackbody luminance (linear sRGB, cd/m²) log-evenly over the layout's range, RGBA.
#[wasm_bindgen(js_name = blackbodyTable)]
pub fn blackbody_table() -> js_sys::Float32Array {
    js_sys::Float32Array::from(optics::blackbody_table().as_slice())
}
