//! Prints a catalog mission's event timeline, key states and summary, for comparing the model with
//! published flight data:
//!
//! `cargo run --release -p ascent-sim --example timeline -- <mission-id> ['<json patch>']`
//!
//! The optional patch is merged into the mission's JSON first, to try parameters without editing
//! the catalog: `'{"vehicle": {"flightProfile": {"mecoAltitudeKm": 65}}}'`.
//!
//! `TRACE=<seconds>` also prints the launch vehicle's state at that interval through the ascent.

use ascent_sim::catalog;
use ascent_sim::record::{BodyKind, field};
use serde_json::Value;

/// Merges `patch` into `base`: objects key by key, anything else replaced.
fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                merge(b.entry(k).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p,
    }
}

fn main() {
    let id = std::env::args()
        .nth(1)
        .unwrap_or_else(|| catalog::missions()[0].id.clone());
    let Some(mut mission) = catalog::mission(&id) else {
        let ids: Vec<String> = catalog::missions().into_iter().map(|m| m.id).collect();
        eprintln!("No mission {id}. Missions: {}", ids.join(", "));
        std::process::exit(2);
    };
    if let Some(patch) = std::env::args().nth(2) {
        let mut value = serde_json::to_value(&mission).expect("serializes");
        merge(&mut value, serde_json::from_str(&patch).expect("patch is JSON"));
        mission = serde_json::from_value(value).expect("patched mission is valid");
    }
    let started = std::time::Instant::now();
    let result = match ascent_sim::simulate(&mission) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    println!(
        "{} ({:.0} ms)\n",
        mission.name,
        started.elapsed().as_secs_f64() * 1000.0
    );
    let stride = result.info.fields.len();
    let (alt, speed, fpa, downrange) = (field("alt"), field("speed"), field("fpa"), field("downrange"));
    let mut events = result.events.clone();
    events.sort_by(|a, b| a.t.total_cmp(&b.t));
    for e in &events {
        let track = &result.tracks[e.body];
        // The sample nearest the event, for the body's altitude and speed there.
        let row = (0..track.len() / stride).min_by(|&a, &b| {
            (track[a * stride] - e.t)
                .abs()
                .total_cmp(&(track[b * stride] - e.t).abs())
        });
        let state = row.map_or(String::new(), |r| {
            let x = &track[r * stride..(r + 1) * stride];
            format!(
                "{:7.1} km {:7.0} m/s {:6.1}° {:7.1} km dr",
                x[alt] / 1000.0,
                x[speed],
                x[fpa],
                x[downrange] / 1000.0
            )
        });
        println!("T+{:7.1}  {:<28} {:<44} {}", e.t, e.label, state, e.detail);
    }
    if let Some(step) = std::env::var("TRACE").ok().and_then(|v| v.parse::<f64>().ok()) {
        let names = ["alt", "speed", "q", "throttle", "accel", "mass", "prop", "fpa"];
        let cols: Vec<usize> = names.iter().map(|n| field(n)).collect();
        println!("\n{:>7} {}", "t", names.map(|n| format!("{n:>10}")).join(""));
        let track = &result.tracks[0];
        let mut next = 0.0;
        for r in 0..track.len() / stride {
            let x = &track[r * stride..(r + 1) * stride];
            if x[0] + 1e-9 >= next {
                next = x[0] + step;
                let row: String = cols.iter().map(|&c| format!("{:>10.2}", x[c])).collect();
                println!("{:>7.1} {row}", x[0]);
            }
        }
    }
    // Booster apogee.
    if let Some(b) = result.bodies.iter().position(|b| b.kind == BodyKind::Booster) {
        let track = &result.tracks[b];
        let best =
            (0..track.len() / stride).max_by(|&a, &c| track[a * stride + alt].total_cmp(&track[c * stride + alt]));
        if let Some(r) = best {
            println!(
                "\nBooster apogee {:.1} km at T+{:.0}",
                track[r * stride + alt] / 1000.0,
                track[r * stride]
            );
        }
    }
    // Where everything but the payloads comes down or the run ends, for comparing with the
    // catalogued re-entries.
    let (lat, lon) = (field("lat"), field("lon"));
    for (b, body) in result.bodies.iter().enumerate() {
        let track = &result.tracks[b];
        if body.kind == BodyKind::Payload || track.len() < stride {
            continue;
        }
        let x = &track[track.len() - stride..];
        println!(
            "{} ends T+{:.0} at {:.1} km, {:.1}°, {:.1}°",
            body.name,
            x[0],
            x[alt] / 1000.0,
            x[lat],
            x[lon]
        );
    }
    println!(
        "\n{}",
        serde_json::to_string_pretty(&result.summary).expect("serializes")
    );
}
