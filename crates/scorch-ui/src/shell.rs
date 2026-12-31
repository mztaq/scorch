// SPDX-License-Identifier: MPL-2.0
//! The caller supplies a serialized JSON string with '<' escaped and the
//! same URL byte encoder as Servo. Only window-local data changes at runtime.
const PREFIX: &str = "data:text/html;charset=utf-8,";

#[cfg(ignite_blood)]
pub fn shell_url(data: &str, encode: impl FnOnce(&str) -> String) -> String {
    const BEFORE: &str = include_str!(concat!(env!("OUT_DIR"), "/before.txt"));
    const AFTER: &str = include_str!(concat!(env!("OUT_DIR"), "/after.txt"));
    let settings = encode(&format!("JSON.parse({data})"));
    format!("{PREFIX}{BEFORE}{settings}{AFTER}")
}

#[cfg(not(ignite_blood))]
pub use original as shell_url;

#[cfg(any(not(ignite_blood), test))]
pub fn original(data: &str, encode: impl FnOnce(&str) -> String) -> String {
    let css = include_str!("../desktop/style.css")
        .replace(
            "@manrope-regular@",
            include_str!("../desktop/manrope-regular.b64"),
        )
        .replace(
            "@manrope-bold@",
            include_str!("../desktop/manrope-bold.b64"),
        );
    let html = include_str!("../desktop/shell.html")
        .replace("@style@", &css)
        .replace(
            "@shell@",
            concat!(
                include_str!("../desktop/shell.js"),
                "\n",
                include_str!("../desktop/host.js")
            ),
        )
        .replace("@settings@", &format!("JSON.parse({data})"));
    format!("{PREFIX}{}", encode(&html))
}
