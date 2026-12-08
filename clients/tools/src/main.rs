//! The OPC UA client session of Voltrus Tools under test: `vt_engine::start()`, one `OpcuaClient` session
//! monitoring `Bench.SendTime` and `Bench.T000000`.. (tags - 1 data tags), publishing and sampling interval =
//! --interval-ms, as the app opens it. Everything after the engine (GPUI, charts) is not part of it; this client
//! only reads the engine's events.
//!
//!     vt-bench-client --url opc.tcp://127.0.0.1:4840 --ns 2 --tags 10000 --interval-ms 1000
//!
//! Prints the lines bench.py reads: `OPC-UA device bench0 created x/y monitored items` when the engine reports
//! the session's points (or `... error: ...` when the session closes or refuses nodes), once a second
//! `opcua_bench delivered=... superseded=0 allocs=...` where delivered is the engine's count of data changes
//! (`Stats::frames`), and `opcua_bench latency_ms=...` each time a value frame carries a new SendTime (the
//! engine sends frames at most every 100 ms, so that delay is in it).

mod alloc_count;

#[cfg(feature = "alloc-count")]
#[global_allocator]
static ALLOC: alloc_count::Counting = alloc_count::Counting;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use vt_protocol::{
    Command, EventKind, OpcuaClientSpec, OpcuaNode, SessionId, SessionSpec, SessionState,
};

static DELIVERED: AtomicU64 = AtomicU64::new(0);

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or_default()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let url = arg(&args, "--url").expect("--url");
    let ns: u16 = arg(&args, "--ns").expect("--ns").parse().expect("--ns");
    let tags: usize = arg(&args, "--tags").expect("--tags").parse().expect("--tags");
    let interval: u32 = arg(&args, "--interval-ms").map_or(1000, |v| v.parse().expect("--interval-ms"));

    // Certificates in the run's work directory, away from the user's.
    vt_engine::opcua::set_pki_root(std::env::current_dir().expect("cwd").join("vt-pki"));
    let nodes: Vec<OpcuaNode> = std::iter::once(OpcuaNode {
        node_id: format!("ns={ns};s=Bench.SendTime"),
        name: "send_time".into(),
    })
    .chain((0..tags.saturating_sub(1)).map(|k| OpcuaNode {
        node_id: format!("ns={ns};s=Bench.T{k:06}"),
        name: format!("t{k:06}"),
    }))
    .collect();
    let requested = nodes.len();
    let (engine, events) = vt_engine::start().expect("engine");
    let session = SessionId(1);
    assert!(engine.send(Command::Open {
        session,
        spec: SessionSpec::OpcuaClient(OpcuaClientSpec {
            endpoint: url,
            publishing_ms: interval,
            sampling_ms: interval,
            nodes,
            ..OpcuaClientSpec::default()
        }),
    }));

    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            println!(
                "opcua_bench delivered={} superseded=0 allocs={}",
                DELIVERED.load(Ordering::Relaxed),
                alloc_count::allocations().unwrap_or(0)
            );
        }
    });

    let mut last_sent = f64::NAN;
    while let Ok(event) = events.recv_blocking() {
        if event.session != session {
            continue;
        }
        match event.kind {
            EventKind::Points(points) => {
                println!("OPC-UA device bench0 created {}/{requested} monitored items", points.len());
            }
            EventKind::Stats(stats) => DELIVERED.store(stats.frames, Ordering::Relaxed),
            EventKind::Values(frame) => {
                if let Some(sent) = frame.readings.first().map(|r| r.value)
                    && sent.is_finite()
                    && sent != last_sent
                {
                    last_sent = sent;
                    println!("opcua_bench latency_ms={:.3}", now_ms() - sent);
                }
            }
            EventKind::State(SessionState::Closed { error }) => {
                println!("OPC-UA device bench0 error: {}", error.unwrap_or_else(|| "closed".into()));
                std::process::exit(1);
            }
            EventKind::State(SessionState::Reconnecting { reason, .. }) => {
                println!("OPC-UA device bench0 error: {reason}");
            }
            _ => {}
        }
    }
}
