// SPDX-License-Identifier: MPL-2.0
use std::time::Duration;

/// Align software callbacks to the refresh driver's own frame period.
/// If the next boundary is too close, wait a quarter frame instead of
/// skipping the boundary and sleeping another full frame.
pub fn next_delay(elapsed: Duration, period: Duration) -> Duration {
    let nanos = u64::try_from(period.as_nanos()).expect("frame period exceeds u64 nanoseconds");
    assert!(nanos > 0);
    let phase = (elapsed.as_nanos() % u128::from(nanos)) as u64;
    Duration::from_nanos(ignite_native::portable::frame_delay(phase, nanos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_frames_never_wait_more_than_one_period() {
        let period = Duration::from_millis(8);
        for us in 0..100_000 {
            let t = Duration::from_micros(us);
            let delay = next_delay(t, period);
            assert!(delay >= period / 4 && delay <= period);
            if delay > period / 4 {
                assert_eq!((t + delay).as_nanos() % period.as_nanos(), 0);
            }
        }
    }

    #[test]
    fn follows_driver_cadence_and_recovers_after_a_late_tick() {
        for ms in [8, 16] {
            let period = Duration::from_millis(ms);
            let late = period * 3 - Duration::from_micros(1);
            assert_eq!(next_delay(Duration::ZERO, period), period);
            assert_eq!(next_delay(late, period), period / 4);
            let next = late + period / 4;
            assert_eq!(next + next_delay(next, period), period * 4);
        }
    }
}
