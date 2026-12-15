//! The engine-mode telemetry file: one CSV row per engine tick, the
//! `SCHEMA.md` columns, from the [`TickRecord`] the ride publishes after each
//! tick. The viewer writes it to its telemetry file; the web build's drift
//! check (`ksps-web` `replay`) hands the same rows to the page, so the two
//! compare byte for byte.
//!
//! `stick_y` is the engine's own control 3 (-1 for up, as the real-game
//! files have it) and `buttons` its bits, so the file replays through the
//! viewer's input replay as it is. Position and velocity are the rider node's;
//! `zone` is left empty, which the schema allows for a side that cannot
//! supply it.

use super::TickRecord;
use crate::input::REAL_BUTTONS;

/// The CSV header line, as `SCHEMA.md` gives it.
pub const COLUMNS: &str = "t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons";

/// The header of an engine-mode file, `beach` named in the first line.
pub fn engine_header(beach: &str) -> Vec<String> {
    let bits: Vec<String> = REAL_BUTTONS
        .iter()
        .map(|b| format!("bit{}={}", b.bit, b.playstation.to_ascii_lowercase()))
        .collect();
    vec![
        format!("# source: rebuild, beach: {beach}, fps: 60, step: fixed 1/60, driven by the ported engine"),
        format!("# buttons: {}", bits.join(" ")),
        "# position, velocity: the engine's rider node, after the tick".to_string(),
        "# zone: empty, the session does not expose it".to_string(),
        "# stick_x, stick_y: the engine's controls 2 and 3 as given, stick_y -1 for up".to_string(),
        COLUMNS.to_string(),
    ]
}

/// One row: the record of the tick just taken, `frame` counting from 0.
pub fn engine_line(rec: &TickRecord) -> String {
    let frame = rec.tick.saturating_sub(1);
    let f = |v: f32| format!("{v:.5}");
    format!(
        "{:.9},{frame},{},{},{},{},{},{},{:x},,{},{},{},{:x}",
        (frame + 1) as f64 / 60.0,
        f(rec.pos[0]),
        f(rec.pos[1]),
        f(rec.pos[2]),
        f(rec.velocity[0]),
        f(rec.velocity[1]),
        f(rec.velocity[2]),
        rec.state,
        u8::from(rec.airborne),
        rec.stick_x,
        rec.stick_y,
        rec.buttons,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_as_the_native_file() {
        let rec = TickRecord {
            tick: 1,
            state: 6,
            airborne: false,
            pos: [7.097946, 0.71922004, -8.749957],
            velocity: [0.0, 0.0, 0.0],
            stick_x: 0.0,
            stick_y: -1.0,
            buttons: 0,
        };
        // A first data row of the drift guard's carve run (the numbers are
        // the rebuild's own, not a recording's).
        assert_eq!(engine_line(&rec), "0.016666667,0,7.09795,0.71922,-8.74996,0.00000,0.00000,0.00000,6,,0,0,-1,0");
        let h = engine_header("SEBASTIAN");
        assert_eq!(h[1], "# buttons: bit0=triangle bit1=cross bit2=circle bit3=square bit4=l1 bit5=r1 bit6=- bit7=-");
        assert_eq!(h.len(), 6);
        assert_eq!(h[5], COLUMNS);
    }
}
