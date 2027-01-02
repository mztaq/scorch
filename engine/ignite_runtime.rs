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

// Preserve Servo's request and URL types at this boundary. Both consumers
// use the same Blood-generated decision for each combination of metadata.
pub(crate) fn fetch(request: &Request, scheme: &str) -> ignite_graph::Fetch {
    ignite_graph::Fetch {
        get: request.method == Method::GET,
        body: request.body.is_some(),
        keep_alive: request.keep_alive,
        synchronous: request.synchronous,
        internal: request.is_internal_request == InternalRequest::Yes,
        navigation: matches!(request.mode, RequestMode::Navigate),
        socket: matches!(request.mode, RequestMode::WebSocket { .. }),
        web: matches!(scheme, "http" | "https"),
    }
}

// Keep Servo's enum conversion here. The Blood tables define both the
// default priority and the effect of parser, preload and prefetch metadata.
fn resource(request: &Request) -> Option<Node> {
    match request.destination {
        Destination::Style => Some(Node::Style),
        Destination::Font => Some(Node::Font),
        Destination::Script => Some(Node::Script),
        Destination::Image => Some(Node::Image),
        _ => None,
    }
}

fn priority(rank: Rank) -> Priority {
    match rank {
        Rank::Critical => Priority::Critical,
        Rank::High => Priority::High,
        Rank::Normal => Priority::Normal,
        Rank::Background => Priority::Background,
    }
}

pub fn rank(request: &Request) -> Option<Priority> {
    let node = resource(request)?;
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| flag("SCORCH_EXPERIMENTAL_GRAPH")) {
        return Some(priority(ignite_graph::priority(node, false, false, false)));
    }
    static PROOF: std::sync::Once = std::sync::Once::new();
    PROOF.call_once(|| {
        if flag("SCORCH_BENCH_POLICIES") {
            eprintln!("Scorch Graph: ranked resource");
        }
    });
    Some(priority(ignite_graph::priority(
        node,
        request.parser_metadata == ParserMetadata::ParserInserted,
        request.preload_id.is_some(),
        request.initiator == Initiator::Prefetch,
    )))
}

pub fn recall(request: &Request) -> Option<(u8, Priority, bool)> {
    let (kind, rank, hinted) = ignite_graph::recall(
        resource(request)?,
        request.parser_metadata == ParserMetadata::ParserInserted,
        request.preload_id.is_some(),
        request.initiator == Initiator::Prefetch,
    )?;
    Some((kind, priority(rank), hinted))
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
    if resource(request).is_none() { return false; }
    let Some(Site::Tuple { host: Host::Domain(site), .. }) =
        request.client.as_ref().and_then(|client| client.network_partition_key.as_ref())
    else { return false };
    let url = request.current_url();
    if !fetch(request, url.scheme()).guard() { return false; }
    let Some(target) = url.host_str() else { return false };
    if !guard.blocks(site, target) {
        return false;
    }
    // Keep same-site resources even when a subdomain is on a block list.
    matches!(Site::from_origin(&url.origin()),
        Site::Tuple { host: Host::Domain(domain), .. }
            if domain.trim_end_matches('.') != site.trim_end_matches('.'))
}
