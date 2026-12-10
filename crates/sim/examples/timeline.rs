//! Prints a catalog mission's event timeline, key states and summary, for comparing the model with
//! published flight data:
//!
//! `cargo run --release -p ascent-sim --example timeline -- <mission-id> ['<json patch>']`
//!
//! The optional patch is merged into the mission's JSON first, to try parameters without editing
//! the catalog: `'{"vehicle": {"flightProfile": {"mecoAltitudeKm": 65}}}'`.
//!
//! `TRACE=<seconds>` also prints the launch vehicle's state at that interval through the ascent;
//! `TRACE_BODY=<index>` another body's and `TRACE_FROM=<t>` from a later time.

use ascent_sim::catalog;
use ascent_sim::record::{BodyKind, field};
use serde_json::Value;
use std::f64::consts::PI;

/// Merges `patch` into `base`: objects key by key, arrays of the same length element by element
/// (`{}` leaves one as it is), anything else replaced.
fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                merge(b.entry(k).or_insert(Value::Null), v);
            }
        }
        (Value::Array(b), Value::Array(p)) if b.len() == p.len() => {
            for (b, p) in b.iter_mut().zip(p) {
                merge(b, p);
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
        let env_num = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok());
        let names = [
            "alt",
            "speed",
            "q",
            "throttle",
            "accel",
            "mass",
            "prop",
            "fpa",
            "mach",
            "downrange",
        ];
        let cols: Vec<usize> = names.iter().map(|n| field(n)).collect();
        println!("\n{:>7} {}", "t", names.map(|n| format!("{n:>10}")).join(""));
        let track = &result.tracks[env_num("TRACE_BODY").map_or(0, |b| b as usize)];
        let mut next = env_num("TRACE_FROM").unwrap_or(0.0);
        for r in 0..track.len() / stride {
            let x = &track[r * stride..(r + 1) * stride];
            if x[0] + 1e-9 >= next {
                next = x[0] + step;
                let row: String = cols.iter().map(|&c| format!("{:>10.2}", x[c])).collect();
                println!("{:>7.1} {row}", x[0]);
            }
        }
    }
    // `CLOUD=<seconds>`: the ground cloud's visible part at that interval, for comparing with
    // measured stabilised clouds (centre, top and base heights, and its drift from the pad).
    if let Some(step) = std::env::var("CLOUD").ok().and_then(|v| v.parse::<f64>().ok()) {
        let c = &result.info.cloud;
        let n = c.fields.len();
        println!(
            "\n{:>7} {:>6} {:>8} {:>8} {:>8} {:>8} {:>8}",
            "t", "lumps", "white", "centre", "top", "base", "drift"
        );
        let mut next = 0.0;
        for (k, &t) in c.times.iter().enumerate() {
            if t + 1e-9 < next {
                continue;
            }
            next = t + step;
            let rows = result.cloud[k * c.lumps * n..(k + 1) * c.lumps * n].chunks(n);
            let live: Vec<&[f32]> = rows.filter(|l| l[6] > 0.0).collect();
            // The ground cloud's white part: lumps below 5 km with an optical depth through them
            // (extinction cross-section over silhouette) over 0.05.
            let white: Vec<&[f32]> = live
                .iter()
                .copied()
                .filter(|l| l[2] < 5000.0 && f64::from(l[7] + l[8]) / (PI * f64::from(l[6]).powi(2)) > 0.05)
                .collect();
            let (mut weight, mut centre, mut drift) = (0.0, 0.0, 0.0);
            let (mut top, mut base) = (f64::NEG_INFINITY, f64::INFINITY);
            for l in &white {
                let (z, r) = (f64::from(l[2] + l[5]) * 0.5, f64::from(l[6]));
                let w = f64::from(l[7] + l[8]);
                weight += w;
                centre += w * z;
                drift += w * f64::from(l[0] + l[3]).hypot(f64::from(l[1] + l[4])) * 0.5;
                top = top.max(z + r);
                base = base.min(z - r);
            }
            if weight > 0.0 {
                println!(
                    "{t:>7.1} {:>6} {:>8} {:>8.0} {top:>8.0} {:>8.0} {:>8.0}",
                    live.len(),
                    white.len(),
                    centre / weight,
                    base.max(0.0),
                    drift / weight
                );
            } else {
                println!("{t:>7.1} {:>6} {:>8}", live.len(), 0);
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
