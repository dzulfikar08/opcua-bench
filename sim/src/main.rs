//! OPC UA server for the benchmark: N Double tags, a share of them changed every tick.
//!
//!     opcua-sim --tags 10000 [--rate-ms 1000] [--change-pct 10] [--port 4840] [--host 127.0.0.1]
//!               [--max-items-per-call N]
//!
//! Serves `ns=<ns>;s=Bench.T000000`.. and `Bench.SendTime` (the namespace index is logged at start). Every
//! `--rate-ms` it changes `--change-pct` % of the tags (a window that moves on by its length each tick, so every
//! tag changes in turn) and then `SendTime`, the tick's send time in Unix ms, in one batch, so a client can measure
//! end-to-end latency. Tick `n` is written to tag `k` as `n + k * 1e-6`, so a client can tell which tick a value
//! belongs to. Once a second it logs `bench ticks=<ticks> produced=<values>`.
//!
//! Endpoint security None, anonymous. Any number of monitored items per subscription and any message size are
//! allowed; `--max-items-per-call` sets the MaxMonitoredItemsPerCall the server announces and enforces
//! (async-opcua's default is 1,000).

use std::time::Duration;

use anyhow::Result;
use opcua::crypto::SecurityPolicy;
use opcua::server::ANONYMOUS_USER_TOKEN_ID;
use opcua::server::ServerBuilder;
use opcua::server::address_space::Variable;
use opcua::server::diagnostics::NamespaceMetadata;
use opcua::server::node_manager::memory::{SimpleNodeManager, simple_node_manager};
use opcua::types::{BuildInfo, DataValue, DateTime, MessageSecurityMode, NodeId, NumericRange};

const NAMESPACE: &str = "urn:opcua-bench:tags";

#[derive(Clone, Copy)]
struct Bench {
    tags: usize,
    change_pct: f64,
    /// MaxMonitoredItemsPerCall the server announces and enforces.
    max_items_per_call: Option<usize>,
}

struct Args {
    host: String,
    port: u16,
    rate_ms: u64,
    bench: Bench,
}

fn parse_args() -> Result<Args> {
    let args: Vec<String> = std::env::args().collect();
    let get = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let num = |name: &str| get(name).and_then(|v| v.parse::<f64>().ok());
    let tags = num("--tags")
        .map(|n| n as usize)
        .filter(|n| *n > 0)
        .ok_or_else(|| anyhow::anyhow!("--tags N is required"))?;
    Ok(Args {
        host: get("--host").unwrap_or_else(|| "127.0.0.1".into()),
        port: num("--port").map_or(4840, |n| n as u16),
        rate_ms: num("--rate-ms").map_or(1000, |n| (n as u64).max(1)),
        bench: Bench {
            tags,
            change_pct: num("--change-pct").unwrap_or(100.0).clamp(0.0, 100.0),
            max_items_per_call: num("--max-items-per-call").map(|n| n as usize),
        },
    })
}

/// Node id of benchmark tag `k`.
fn bench_node(ns: u16, k: usize) -> NodeId {
    NodeId::new(ns, format!("Bench.T{k:06}"))
}

/// Add the benchmark tags and `SendTime` under a `Bench` folder.
fn add_bench_nodes(manager: &SimpleNodeManager, ns: u16, bench: Bench) {
    let address_space = manager.address_space();
    let mut address_space = address_space.write();
    let folder_id = NodeId::new(ns, "Bench");
    address_space.add_folder(
        &folder_id,
        "Bench",
        "Benchmark tags",
        &NodeId::objects_folder_id(),
    );
    let mut vars: Vec<Variable> = (0..bench.tags)
        .map(|k| {
            let name = format!("T{k:06}");
            Variable::new(&bench_node(ns, k), name.as_str(), name.as_str(), 0.0f64)
        })
        .collect();
    vars.push(Variable::new(
        &NodeId::new(ns, "Bench.SendTime"),
        "SendTime",
        "Send time (Unix ms)",
        0.0f64,
    ));
    address_space.add_variables(vars, &folder_id);
}

/// Every tick, change `change_pct` % of the tags (a window that moves on, so
/// each tag changes in turn) and then `SendTime`, in one notification batch.
async fn run_bench_ticker(
    nm: std::sync::Arc<SimpleNodeManager>,
    subs: std::sync::Arc<opcua::server::SubscriptionCache>,
    ns: u16,
    bench: Bench,
    tick: Duration,
) {
    let ids: Vec<NodeId> = (0..bench.tags).map(|k| bench_node(ns, k)).collect();
    let send_time = NodeId::new(ns, "Bench.SendTime");
    let per_tick = ((bench.tags as f64 * bench.change_pct / 100.0).ceil() as usize).min(bench.tags);
    let mut interval = tokio::time::interval(tick);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut start = 0usize;
    let mut ticks: u64 = 0;
    let mut produced: u64 = 0;
    let mut last_log = std::time::Instant::now();
    loop {
        interval.tick().await;
        ticks += 1;
        let now = DateTime::now();
        let mut values: Vec<(&NodeId, Option<&NumericRange>, DataValue)> =
            Vec::with_capacity(per_tick + 1);
        for j in 0..per_tick {
            let k = (start + j) % bench.tags;
            let v = ticks as f64 + k as f64 * 1e-6;
            values.push((&ids[k], None, DataValue::new_at(v, now)));
        }
        start = (start + per_tick) % bench.tags;
        let sent_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or_default();
        values.push((&send_time, None, DataValue::new_at(sent_ms, now)));
        produced += values.len() as u64;
        if let Err(e) = nm.set_values(&subs, values.into_iter()) {
            tracing::warn!("bench tick failed: {e:?}");
        }
        // Once a second, so a benchmark can tell how many ticks really ran
        // (a busy machine delays them) over its measured window.
        if last_log.elapsed() >= Duration::from_secs(1) {
            last_log = std::time::Instant::now();
            tracing::info!("bench ticks={ticks} produced={produced}");
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    let Args {
        host,
        port,
        rate_ms,
        bench,
    } = parse_args()?;

    let url = format!("opc.tcp://{host}:{port}");
    let mut builder = ServerBuilder::new()
        .application_name("opcua-bench simulator")
        .application_uri("urn:opcua-bench:sim")
        .product_uri("urn:opcua-bench:sim")
        .host(host.clone())
        .port(port)
        .discovery_urls(vec![url])
        .create_sample_keypair(true)
        .pki_dir("./pki-opcua-sim")
        .add_endpoint(
            "none",
            (
                "/",
                SecurityPolicy::None,
                MessageSecurityMode::None,
                &[ANONYMOUS_USER_TOKEN_ID] as &[&str],
            ),
        )
        .trust_client_certs(true)
        .with_node_manager(simple_node_manager(
            NamespaceMetadata {
                namespace_uri: NAMESPACE.to_owned(),
                ..Default::default()
            },
            "bench",
        ))
        .build_info(BuildInfo {
            product_uri: "urn:opcua-bench:sim".into(),
            manufacturer_name: "opcua-bench".into(),
            product_name: "opcua-bench simulator".into(),
            software_version: env!("CARGO_PKG_VERSION").into(),
            build_number: "1".into(),
            build_date: DateTime::now(),
        });
    let limits = builder.limits_mut();
    // Tens of thousands of items on one subscription, and responses that
    // carry all of them.
    limits.subscriptions.max_monitored_items_per_sub = 0;
    limits.max_message_size = 0;
    limits.max_chunk_count = 0;
    if let Some(n) = bench.max_items_per_call {
        limits.operational.max_monitored_items_per_call = n;
    }
    let (server, handle) = builder
        .build()
        .map_err(|e| anyhow::anyhow!("Failed to build server: {e}"))?;

    let node_manager = handle
        .node_managers()
        .get_of_type::<SimpleNodeManager>()
        .ok_or_else(|| anyhow::anyhow!("SimpleNodeManager not found"))?;
    let ns = handle
        .get_namespace_index(NAMESPACE)
        .ok_or_else(|| anyhow::anyhow!("Namespace {NAMESPACE} not found"))?;
    tracing::info!("namespace {NAMESPACE} has index {ns}");

    add_bench_nodes(&node_manager, ns, bench);
    let tick = Duration::from_millis(rate_ms);
    tokio::spawn(run_bench_ticker(
        node_manager.clone(),
        handle.subscriptions().clone(),
        ns,
        bench,
        tick,
    ));
    tracing::info!(
        "OPC UA benchmark simulator on {host}:{port}: {} tags, {} % changed every {} ms",
        bench.tags,
        bench.change_pct,
        tick.as_millis()
    );

    let handle_c = handle.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        handle_c.cancel();
    });
    server
        .run()
        .await
        .map_err(|e| anyhow::anyhow!("Server error: {e}"))?;
    Ok(())
}
