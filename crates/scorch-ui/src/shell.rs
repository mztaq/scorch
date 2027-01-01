// SPDX-License-Identifier: MPL-2.0
//! The caller supplies a serialized JSON string with '<' escaped and the
//! same URL byte encoder as Servo. Only window-local data changes at runtime.
const PREFIX: &str = "data:text/html;charset=utf-8,";

pub fn shell_url(data: &str, encode: impl FnOnce(&str) -> String) -> String {
    const BEFORE: &str = include_str!(concat!(env!("OUT_DIR"), "/before.txt"));
    const AFTER: &str = include_str!(concat!(env!("OUT_DIR"), "/after.txt"));
    let settings = encode(&format!("JSON.parse({data})"));
    format!("{PREFIX}{BEFORE}{settings}{AFTER}")
}
