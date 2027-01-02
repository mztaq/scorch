// SPDX-License-Identifier: MPL-2.0
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Waker};
use std::time::Duration;

use ignite_network::{Config, Outcome, Priority, Scope};
use net::ignite_flow::FlowGate;
use tokio::time::timeout;

#[test]
fn ignite_flow_backend_matches_build() {
    let mut gate = ignite_network::Gate::new(FlowGate::profile_config(false)).unwrap();
    let ticket = gate.try_admit(scope("https://origin.example")).unwrap();
    assert_eq!(gate.counts(), (1, 0));
    gate.release(ticket, Some(Outcome::Success), 1);
    assert_eq!(gate.counts(), (0, 0));
}

// Poll exactly once without enabling extra futures crate features.
fn assert_pending<F: Future>(future: Pin<&mut F>) {
    let mut context = Context::from_waker(Waker::noop());
    assert!(future.poll(&mut context).is_pending());
}

fn scope(origin: &str) -> Scope {
    Scope {
        partition: "https://top.example".into(),
        origin: origin.into(),
    }
}

fn gate(max_in_flight: usize, max_queued: usize) -> Arc<FlowGate> {
    Arc::new(FlowGate::with_config(Config {
        max_in_flight,
        max_queued,
        min_per_scope: 1,
        initial_per_scope: 1,
        max_per_scope: 1,
        aging_ms: 500,
    }))
}

#[tokio::test]
async fn ignite_flow_tuned_window_and_congestion() {
    assert_eq!(FlowGate::profile_config(true).initial_per_scope, 4);
    let config = FlowGate::profile_config(false);
    assert_eq!(config.initial_per_scope, 16);
    assert_eq!(config.max_per_scope, 24);
    assert_eq!(config.max_in_flight, 32);
    let gate = Arc::new(FlowGate::with_config(config));
    let mut held = Vec::new();
    for _ in 0..16 {
        held.push(timeout(Duration::from_secs(1),
            gate.acquire(scope("https://a.example"), Priority::Normal))
            .await.unwrap().unwrap());
    }
    let mut queued = Box::pin(gate.acquire(scope("https://a.example"), Priority::Critical));
    assert_pending(queued.as_mut());
    assert_eq!(gate.counts(), (16, 1));
    // Congestion halves the window to 8; live permits are not revoked.
    held.pop().unwrap().finish(Outcome::Congested);
    for _ in 0..7 {
        held.pop().unwrap().finish(Outcome::Cancelled);
    }
    assert_eq!(gate.counts(), (8, 1));
    assert_pending(queued.as_mut());
    held.pop().unwrap().finish(Outcome::Cancelled);
    let next = timeout(Duration::from_secs(1), queued).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (8, 0));
    drop(next);
    drop(held);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_waiter_cancellation_and_capacity() {
    let gate = gate(1, 1);
    let held = gate.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut queued = Box::pin(gate.acquire(scope("https://a.example"), Priority::Normal));
    assert_pending(queued.as_mut());
    assert_eq!(gate.counts(), (1, 1));
    let mut full = Box::pin(gate.acquire(scope("https://a.example"), Priority::High));
    assert_pending(full.as_mut());
    assert_eq!(gate.counts(), (1, 1));
    drop(queued);
    assert_eq!(gate.counts(), (1, 0));
    assert_pending(full.as_mut());
    held.finish(Outcome::Success);
    let next = timeout(Duration::from_secs(1), full).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (1, 0));
    drop(next);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_unclaimed_grant_is_released() {
    let gate = gate(1, 2);
    let held = gate.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut queued = Box::pin(gate.acquire(scope("https://a.example"), Priority::Normal));
    assert_pending(queued.as_mut());
    drop(held);
    assert_eq!(gate.counts(), (1, 0));
    // The scheduler reserved a grant, but the request future never claimed it.
    drop(queued);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_redirect_rekeys_and_old_body_retains_its_permit() {
    let gate = gate(2, 3);
    let old = gate.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut same = Box::pin(gate.acquire(scope("https://a.example"), Priority::Normal));
    assert_pending(same.as_mut());
    let redirect = timeout(
        Duration::from_secs(1),
        gate.acquire(scope("https://b.example"), Priority::Normal),
    ).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (2, 1));
    old.finish(Outcome::Success);
    let next = timeout(Duration::from_secs(1), same).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (2, 0));
    drop(redirect);
    drop(next);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_priority_and_independent_state() {
    let public = gate(1, 3);
    let private = gate(1, 3);
    let held = public.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut background = Box::pin(public.acquire(scope("https://a.example"), Priority::Background));
    let mut critical = Box::pin(public.acquire(scope("https://a.example"), Priority::Critical));
    assert_pending(background.as_mut());
    assert_pending(critical.as_mut());
    let isolated = private.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    held.finish(Outcome::Success);
    assert_pending(background.as_mut());
    let high = timeout(Duration::from_secs(1), critical).await.unwrap().unwrap();
    high.finish(Outcome::Success);
    let low = timeout(Duration::from_secs(1), background).await.unwrap().unwrap();
    drop(low);
    drop(isolated);
    assert_eq!(public.counts(), (0, 0));
    assert_eq!(private.counts(), (0, 0));
}

// One real Hyper HTTP/2 connection over a bounded in-memory transport. Keep a
// response open after headers, complete another stream, then cancel the first.
// This exercises the gate and H2 multiplexing without contacting an external site.
#[tokio::test]
async fn ignite_flow_slow_h2_stream_does_not_starve_a_second_partition() {
    use std::convert::Infallible;
    use http_body_util::{BodyExt, Empty, StreamBody};
    use hyper::body::{Bytes, Frame, Incoming};
    use hyper::service::service_fn;
    use hyper_util::rt::tokio::{TokioExecutor, TokioIo};

    timeout(Duration::from_secs(10), async {
        let (client_io, server_io) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            let service = service_fn(|request: http::Request<Incoming>| async move {
                let slow = request.uri().path() == "/slow";
                let stream = futures::stream::once(async move {
                    if slow {
                        std::future::pending::<()>().await;
                    }
                    Ok::<_, Infallible>(Frame::data(Bytes::from_static(b"payload")))
                });
                Ok::<_, Infallible>(http::Response::new(StreamBody::new(stream)))
            });
            hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                .serve_connection(TokioIo::new(server_io), service).await
        });
        let (mut client, connection) = hyper::client::conn::http2::handshake(
            TokioExecutor::new(), TokioIo::new(client_io)
        ).await.unwrap();
        let driver = tokio::spawn(connection);
        let gate = gate(2, 4);
        let first = scope("https://cdn.test");
        let mut second = first.clone();
        second.partition = "https://another.test".into();
        let slow = gate.acquire(first.clone(), Priority::Normal).await.unwrap();
        let response = client.send_request(http::Request::get("https://cdn.test/slow")
            .body(Empty::<Bytes>::new()).unwrap()).await.unwrap();
        assert_eq!(response.version(), http::Version::HTTP_2);
        let mut queued = Box::pin(gate.acquire(first, Priority::High));
        assert_pending(queued.as_mut());
        let fast = gate.acquire(second, Priority::High).await.unwrap();
        let other = client.send_request(http::Request::get("https://cdn.test/fast")
            .body(Empty::<Bytes>::new()).unwrap()).await.unwrap();
        assert_eq!(other.version(), http::Version::HTTP_2);
        assert_eq!(other.into_body().collect().await.unwrap().to_bytes().as_ref(), b"payload");
        fast.finish(Outcome::Success);
        assert_eq!(gate.counts(), (1, 1));
        assert_pending(queued.as_mut());
        drop(response);
        slow.finish(Outcome::Cancelled);
        queued.await.unwrap().finish(Outcome::Success);
        assert_eq!(gate.counts(), (0, 0));
        driver.abort();
        server.abort();
    }).await.expect("H2 fixture stalled");
}

fn resource(site: &str, target: &str) -> net_traits::request::Request {
    use net_traits::blob_url_store::UrlWithBlobClaim;
    use net_traits::pub_domains::Site;
    use net_traits::request::{
        Destination, InsecureRequestsPolicy, Origin, Referrer, RequestBuilder, RequestClient,
    };
    use servo_url::ServoUrl;
    let top = ServoUrl::parse(site).unwrap();
    let target = ServoUrl::parse(target).unwrap();
    RequestBuilder::new(None, UrlWithBlobClaim::new(target, None), Referrer::NoReferrer)
        .client(RequestClient {
            preloaded_resources: Default::default(),
            policy_container: Default::default(),
            origin: Origin::Origin(top.origin()),
            is_nested_browsing_context: false,
            insecure_requests_policy: InsecureRequestsPolicy::DoNotUpgrade,
            upgrade_insecure_navigations_set: Default::default(),
            has_trustworthy_ancestor_origin: true,
            network_partition_key: Some(Site::from_origin(&top.origin())),
        })
        .origin(top.origin())
        .destination(Destination::Script)
        .build()
}

#[test]
fn ignite_flow_runtime_guard_graph_and_missing_partitions() {
    use net::ignite_flow::classify;
    use net::ignite_runtime::blocked;
    use net_traits::request::{Initiator, ParserMetadata, RequestMode};
    let mut request = resource("https://shop.test", "https://a.ads.test/script");
    assert!(blocked(&request));
    request.keep_alive = true;
    assert!(classify(&request).is_none());
    assert!(blocked(&request));
    request.keep_alive = false;
    request.synchronous = true;
    assert!(classify(&request).is_none());
    assert!(blocked(&request));
    request.synchronous = false;
    request.method = http::Method::POST;
    assert!(classify(&request).is_none());
    assert!(!blocked(&request));
    request.method = http::Method::GET;
    let same = resource("https://ads.test", "https://a.ads.test/script");
    assert!(!blocked(&same));
    let exception = resource("https://news.test", "https://ads.test/script");
    assert!(!blocked(&exception));
    assert_eq!(classify(&request).unwrap().1, Priority::High);
    request.parser_metadata = ParserMetadata::ParserInserted;
    assert_eq!(classify(&request).unwrap().1, Priority::Critical);
    request.initiator = Initiator::Prefetch;
    assert_eq!(classify(&request).unwrap().1, Priority::Background);
    request.mode = RequestMode::Navigate;
    assert!(!blocked(&request));
    assert!(classify(&request).is_none());
    request.mode = RequestMode::NoCors;
    request.client.as_mut().unwrap().network_partition_key = None;
    assert!(!blocked(&request));
    assert!(classify(&request).is_none());
}

#[tokio::test]
async fn ignite_flow_runtime_partitioned_http_cache() {
    use http::header::{CACHE_CONTROL, CONTENT_LENGTH, HeaderValue};
    use net::http_cache::{CacheKey, HttpCache, HttpCacheAssignment};
    use net_traits::response::{Response, ResponseBody};
    use net_traits::{ResourceFetchTiming, ResourceTimingType};
    let url = "https://cdn.test/icon";
    let a = resource("https://a.test", url);
    let b = resource("https://b.test", url);
    assert_ne!(CacheKey::new(&a), CacheKey::new(&b));
    let cache = HttpCache::new(HttpCacheAssignment::Private);
    let mut response = Response::new(a.current_url(), ResourceFetchTiming::new(ResourceTimingType::Navigation));
    response.headers.insert(CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600"));
    response.headers.insert(CONTENT_LENGTH, HeaderValue::from_static("3"));
    *response.body.lock() = ResponseBody::Done(b"img".to_vec());
    cache.store(&a, &response).await;
    assert!(cache.construct_response(&a, &mut None).await.is_some());
    assert!(cache.construct_response(&b, &mut None).await.is_none());
    let mut unknown = resource("https://a.test", url);
    unknown.client = None;
    cache.store(&unknown, &response).await;
    assert!(cache.construct_response(&unknown, &mut None).await.is_none());
    response.headers.insert(CONTENT_LENGTH, HeaderValue::from_static("8388609"));
    cache.store(&b, &response).await;
    assert!(cache.construct_response(&b, &mut None).await.is_none());
    response.headers.insert(CONTENT_LENGTH, HeaderValue::from_static("3"));
    response.headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    cache.store(&b, &response).await;
    assert!(cache.construct_response(&b, &mut None).await.is_none());
}

#[test]
fn ignite_flow_recall_is_partitioned_private_safe_and_clearable() {
    use net_traits::request::{Initiator, ParserMetadata};
    let url = "https://cdn.test/app.js";
    let mut strong = resource("https://a.test", url);
    strong.parser_metadata = ParserMetadata::ParserInserted;
    let weak = resource("https://a.test", url);
    let other = resource("https://b.test", url);
    let public = FlowGate::public();
    let private = FlowGate::default();
    let rank = |gate: &FlowGate, request: &_| gate.classify_for_load(request).unwrap().1;
    assert_eq!(rank(&public, &strong), Priority::Critical);
    assert_eq!(rank(&public, &other), Priority::High);
    assert_eq!(rank(&private, &strong), Priority::Critical);
    assert_eq!(rank(&private, &weak), Priority::High);
    let mut speculative = resource("https://a.test", url);
    speculative.initiator = Initiator::Prefetch;
    assert_eq!(rank(&public, &speculative), Priority::Background);
    assert_eq!(rank(&public, &weak), Priority::Critical);
    assert_eq!(rank(&public, &weak), Priority::High);
    rank(&public, &strong);
    public.clear_recall();
    assert_eq!(rank(&public, &weak), Priority::High);
}
