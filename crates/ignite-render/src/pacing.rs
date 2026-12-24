// SPDX-License-Identifier: MPL-2.0
use std::time::Duration;

/// Align the software timer to a 120 Hz clock instead of adding another
/// eight milliseconds after every late tick. Never run a burst to catch up.
pub fn next_delay(elapsed: Duration) -> Duration {
    const PERIOD: u64 = 1_000_000_000 / 120;
    let phase = (elapsed.as_nanos() % u128::from(PERIOD)) as u64;
    let remaining = PERIOD - phase;
    Duration::from_nanos(if remaining < PERIOD / 4 {
        remaining + PERIOD
    } else {
        remaining
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_frames_rejoin_the_clock_without_busy_looping() {
        let period = next_delay(Duration::ZERO);
        for us in 0..100_000 {
            let t = Duration::from_micros(us);
            let delay = next_delay(t);
            assert!(delay >= period / 4 && delay <= period + period / 4);
            assert_eq!((t + delay).as_nanos() % period.as_nanos(), 0);
        }
    }
}
