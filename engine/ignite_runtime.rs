// SPDX-License-Identifier: MPL-2.0
//! Optional policies at the Servo fetch boundary.

use std::sync::OnceLock;

use http::Method;
use ignite_graph::{Node, Rank};
use ignite_network::Priority;
use net_traits::pub_domains::Site;
use net_traits::request::{Destination, Initiator, InternalRequest, ParserMetadata, Request, RequestMode};
use scorch_shields::Guard;
use servo_url::Host;

pub fn priority(request: &Request, fallback: Priority) -> Priority {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| flag("SCORCH_EXPERIMENTAL_GRAPH")) {
        return fallback;
    }
    let node = match request.destination {
        Destination::Style => Node::Style,
        Destination::Font => Node::Font,
        Destination::Script => Node::Script,
        Destination::Image => Node::Image,
        _ => return fallback,
    };
    static PROOF: std::sync::Once = std::sync::Once::new();
    PROOF.call_once(|| {
        if flag("SCORCH_BENCH_POLICIES") {
            eprintln!("Scorch Graph: ranked resource");
        }
    });
    match ignite_graph::priority(
        node,
        request.parser_metadata == ParserMetadata::ParserInserted,
        request.preload_id.is_some(),
        request.initiator == Initiator::Prefetch,
    ) {
        Rank::Critical => Priority::Critical,
        Rank::High => Priority::High,
        Rank::Normal => Priority::Normal,
        Rank::Background => Priority::Background,
    }
}

fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v == "1")
}

pub fn memory_budget(private: bool) -> Option<ignite_memory::Budget> {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    ENABLED.get_or_init(|| flag("SCORCH_EXPERIMENTAL_MEMORY"))
        .then(|| ignite_memory::Budget::for_cache(private))
}

/// Evaluate every HTTP redirect target before cache selection or network I/O.
/// Internal requests, user navigations and opaque/unknown sites keep Servo behavior.
pub fn blocked(request: &Request) -> bool {
    let Some(guard) = Guard::configured() else { return false };
    if request.method != Method::GET ||
        request.body.is_some() || request.is_internal_request == InternalRequest::Yes ||
        matches!(request.mode, RequestMode::Navigate | RequestMode::WebSocket { .. }) ||
        !matches!(request.destination, Destination::Style | Destination::Image |
            Destination::Script | Destination::Font)
    {
        return false;
    }
    let Some(Site::Tuple { host: Host::Domain(site), .. }) =
        request.client.as_ref().and_then(|client| client.network_partition_key.as_ref())
    else { return false };
    let url = request.current_url();
    let Some(target) = url.host_str() else { return false };
    if !matches!(url.scheme(), "http" | "https") || !guard.blocks(site, target) {
        return false;
    }
    // Keep same-site resources even when a subdomain is on a block list.
    matches!(Site::from_origin(&url.origin()),
        Site::Tuple { host: Host::Domain(domain), .. }
            if domain.trim_end_matches('.') != site.trim_end_matches('.'))
}
