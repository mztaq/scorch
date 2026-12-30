// SPDX-License-Identifier: MPL-2.0
//! Preserve engine-supplied site identity. No URL parsing or synthetic site keys.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Servo,
    Partitioned,
}

impl Mode {
    pub fn current() -> Self {
        static MODE: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();
        *MODE.get_or_init(|| {
            if std::env::var_os("SCORCH_EXPERIMENTAL_CACHE").is_some_and(|v| v == "1") {
                Self::Partitioned
            } else {
                Self::Servo
            }
        })
    }

    pub fn partition<T: Clone>(self, site: Option<&T>) -> Option<T> {
        match self {
            Self::Servo => None,
            Self::Partitioned => site.map(|key| {
                static PROOF: std::sync::Once = std::sync::Once::new();
                PROOF.call_once(|| {
                    if std::env::var_os("SCORCH_BENCH_POLICIES").is_some_and(|v| v == "1") {
                        eprintln!("Scorch Cache: partitioned key");
                    }
                });
                key.clone()
            }),
        }
    }

    pub fn allow_store(self, has_site: bool) -> bool {
        #[cfg(ignite_blood)]
        {
            ignite_native::portable::policies::allow_store(self == Self::Partitioned, has_site)
        }
        #[cfg(not(ignite_blood))]
        {
            self == Self::Servo || has_site
        }
    }

    pub fn use_url_only_disk(self) -> bool {
        #[cfg(ignite_blood)]
        {
            ignite_native::portable::policies::url_disk(self == Self::Partitioned)
        }
        #[cfg(not(ignite_blood))]
        {
            self == Self::Servo
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Mode::*;

    #[test]
    fn site_is_part_of_the_actual_key() {
        let key = |site| (Partitioned.partition(Some(&site)), "https://cdn.test/a");
        assert_ne!(key("https://a.test"), key("https://b.test"));
        assert_ne!(key("http://a.test"), key("https://a.test"));
        assert_eq!(key("https://a.test"), key("https://a.test"));
        assert!(!Partitioned.allow_store(false));
        assert!(!Partitioned.use_url_only_disk());
        assert!(Servo.use_url_only_disk());
        assert!(Servo.allow_store(false));
        assert_eq!(Servo.partition(Some(&1)), None);
    }
}
