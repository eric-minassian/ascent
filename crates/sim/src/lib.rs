//! Rocket launch and satellite deployment simulation.
//!
//! Point-mass, three-degree-of-freedom flight of every object over an oblate, rotating Earth with
//! a standard atmosphere, flown by closed-loop guidance; see [`flight::simulate`].

pub mod atmosphere;
pub mod catalog;
pub mod cloud;
pub mod constants;
pub mod design;
pub mod dynamics;
pub mod ephemeris;
pub mod flight;
pub mod frames;
pub mod gravity;
pub mod guidance;
pub mod mission;
pub mod nozzle;
pub mod optics;
pub mod orbit;
pub mod record;
pub mod skirt;
pub mod time;
pub mod vehicle;

pub use flight::simulate;
pub use mission::MissionSpec;
pub use record::SimResult;
