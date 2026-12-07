//! OPC UA subscription client under test, built on async-opcua.
//!
//!     opcua-bench-client --url opc.tcp://127.0.0.1:4840 --ns 2 --tags 10000 --interval-ms 1000 [--mode ingest|plain]
//!
//! Subscribes to `Bench.SendTime` and `Bench.T000000`.. (tags - 1 data tags) like every other client in this
//! benchmark: publishing and sampling interval = --interval-ms, queue size 10, discard oldest, lifetime count 90,
//! keep-alive count 30, at most 5000 notifications per publish, source timestamps, monitored items created in
//! calls of at most the server's MaxMonitoredItemsPerCall (capped at 1000).
//!
//! Two modes:
//!
//! * `ingest` (default): the OPC UA ingest path of Voltrus SCADA, extracted from its `src/opcua.rs`. Each publish
//!   response is taken whole and its data changes are filed by client handle into a per-tag feed that keeps at
//!   most one pending change per tag (a newer change of the same tag replaces the older one and is counted as
//!   superseded). A writer task takes all pending changes at once and merges them into a latest-value table keyed
//!   by tag name (value, source time, quality), like the SCADA's live cache. What the SCADA does after that
//!   (historian, alarms, WebSocket stream) is not part of this client.
//! * `plain`: async-opcua's documented `DataChangeCallback`, one call per value, which only counts. The library
//!   baseline for the `ingest` mode.
//!
//! Prints the lines bench.py reads: `OPC-UA device bench0 created x/y monitored items`, once a second
//! `opcua_bench delivered=... superseded=... allocs=...`, and `opcua_bench latency_ms=...` each time `SendTime`
//! reaches the table (or the callback, in `plain` mode). With `BENCH_SEQ=1` (ingest mode) it also logs, per
//! simulator tick, the changes received and stored (see [`seq`]).

mod alloc_count;

#[cfg(feature = "alloc-count")]
#[global_allocator]
static ALLOC: alloc_count::Counting = alloc_count::Counting;

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use opcua::client::{
    ClientBuilder, DataChangeCallback, IdentityToken, MonitoredItemMap,
    OnSubscriptionNotificationCore, Session,
};
use opcua::types::{
    AttributeId, DataChangeNotification, DataValue, EndpointDescription, MessageSecurityMode,
    MonitoredItemCreateRequest, MonitoringMode, MonitoringParameters, NodeId, NotificationMessage,
    NumericRange, ReadValueId, StatusCode, TimestampsToReturn, UserTokenPolicy, VariableId,
    Variant,
};

/// Data changes received from the server since start.
static VALUES_DELIVERED: AtomicU64 = AtomicU64::new(0);
/// Data changes replaced by a newer value of the same tag before the writer
/// took them (the writer was behind). Nothing else is ever dropped.
static VALUES_SUPERSEDED: AtomicU64 = AtomicU64::new(0);

/// Monitored items per CreateMonitoredItems call, unless the server allows
/// fewer: a common server default, and requests that stay far below the
/// default message size limit (about 60 bytes per item).
const ITEMS_PER_CALL: usize = 1000;

/// Values per publish response asked of the server; it sends the rest in the
/// next responses, one round trip each. At 1000, a subscription of 50,000 tags
/// all changing every second got 38 % of the changes from async-opcua's server
/// (which queues 20 notification messages per subscription by default). 5000
/// Double values with their source time are ~125 kB, well inside the default
/// 320 kB message limit. The client must decode arrays that long: see
/// [`MAX_ARRAY_LENGTH`].
const MAX_NOTIFICATIONS_PER_PUBLISH: u32 = 5000;

/// Longest array the client decodes. async-opcua's default, 1000, makes the
/// session drop on the first publish response with more values.
const MAX_ARRAY_LENGTH: usize = MAX_NOTIFICATIONS_PER_PUBLISH as usize;

/// The latency probe: the simulator writes its send time (Unix ms) here.
const SEND_TIME: &str = "send_time";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Ingest,
    Plain,
}

struct Args {
    url: String,
    ns: u16,
    tags: usize,
    interval_ms: u64,
    mode: Mode,
}

fn parse_args() -> Result<Args> {
    let args: Vec<String> = std::env::args().collect();
    let get = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let mode = match get("--mode").as_deref() {
        None | Some("ingest") => Mode::Ingest,
        Some("plain") => Mode::Plain,
        Some(other) => anyhow::bail!("unknown --mode {other} (ingest or plain)"),
    };
    Ok(Args {
        url: get("--url").context("--url is required")?,
        ns: get("--ns").context("--ns is required")?.parse()?,
        tags: get("--tags").context("--tags is required")?.parse()?,
        interval_ms: get("--interval-ms").map_or(Ok(1000), |v| v.parse())?,
        mode,
    })
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or_default()
}

fn log_latency(sent_ms: f64) {
    println!("opcua_bench latency_ms={:.1}", now_ms() - sent_ms);
}

#[tokio::main]
async fn main() {
    let args = match parse_args() {
        Ok(args) => args,
        Err(e) => {
            println!("OPC-UA device bench0 error: {e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = run(args).await {
        println!("OPC-UA device bench0 error: {e:#}");
        std::process::exit(1);
    }
}

async fn run(args: Args) -> Result<()> {
    let pki = std::env::current_dir()?.join("pki-client");
    let mut client = ClientBuilder::new()
        .application_name("opcua-bench async-opcua client")
        .application_uri("urn:opcua-bench:client")
        .pki_dir(pki)
        .trust_server_certs(true)
        .create_sample_keypair(true)
        .max_array_length(MAX_ARRAY_LENGTH)
        .session_retry_limit(3)
        .client()
        .map_err(|e| anyhow::anyhow!("client build errors: {e:?}"))?;
    let endpoint = EndpointDescription::from((
        args.url.as_str(),
        "None",
        MessageSecurityMode::None,
        UserTokenPolicy::anonymous(),
    ));
    let (session, event_loop) = client
        .connect_to_matching_endpoint(endpoint, IdentityToken::Anonymous)
        .await
        .map_err(|e| anyhow::anyhow!("connect: {e}"))?;
    let mut event_loop = event_loop.spawn();
    tokio::select! {
        connected = session.wait_for_connection() => {
            anyhow::ensure!(connected, "the session did not connect");
        }
        code = &mut event_loop => anyhow::bail!("the session ended while connecting: {:?}", code?),
    }

    // Tag i is monitored with client handle i + 1; SendTime is tag 0.
    let names: Arc<[String]> = std::iter::once(SEND_TIME.to_string())
        .chain((0..args.tags.saturating_sub(1)).map(|k| format!("t{k:06}")))
        .collect();
    let node_ids: Vec<NodeId> = std::iter::once(format!("ns={};s=Bench.SendTime", args.ns))
        .chain((0..args.tags.saturating_sub(1)).map(|k| format!("ns={};s=Bench.T{k:06}", args.ns)))
        .map(|id| NodeId::from_str(&id).map_err(|e| anyhow::anyhow!("node id {id}: {e:?}")))
        .collect::<Result<_>>()?;

    let interval = Duration::from_millis(args.interval_ms.max(1));
    let subscription_id = match args.mode {
        Mode::Ingest => {
            let feed = Arc::new(Feed::new(names.len()));
            tokio::spawn(write_to_table(Table::default(), feed.clone(), names));
            session
                .create_subscription(
                    interval,
                    90,
                    30,
                    MAX_NOTIFICATIONS_PER_PUBLISH,
                    0,
                    true,
                    Notifier { feed },
                )
                .await
        }
        Mode::Plain => {
            let callback = DataChangeCallback::new(|value: DataValue, item| {
                VALUES_DELIVERED.fetch_add(1, Ordering::Relaxed);
                if item.client_handle() == 1
                    && let Some(Variant::Double(sent)) = value.value
                {
                    log_latency(sent);
                }
            });
            session
                .create_subscription(
                    interval,
                    90,
                    30,
                    MAX_NOTIFICATIONS_PER_PUBLISH,
                    0,
                    true,
                    callback,
                )
                .await
        }
    }
    .map_err(|e| anyhow::anyhow!("create subscription: {e}"))?;

    start_stats_log();

    let per_call = items_per_call(&session).await;
    let mut created = 0;
    for (chunk_index, chunk) in node_ids.chunks(per_call).enumerate() {
        let first = chunk_index * per_call;
        let items: Vec<MonitoredItemCreateRequest> = chunk
            .iter()
            .enumerate()
            .map(|(j, node_id)| MonitoredItemCreateRequest {
                item_to_monitor: ReadValueId {
                    node_id: node_id.clone(),
                    attribute_id: AttributeId::Value as u32,
                    index_range: NumericRange::None,
                    data_encoding: opcua::types::QualifiedName::null(),
                },
                monitoring_mode: MonitoringMode::Reporting,
                requested_parameters: MonitoringParameters {
                    client_handle: (first + j + 1) as u32,
                    sampling_interval: interval.as_millis() as f64,
                    queue_size: 10,
                    discard_oldest: true,
                    filter: opcua::types::ExtensionObject::null(),
                },
            })
            .collect();
        let results = session
            .create_monitored_items(subscription_id, TimestampsToReturn::Source, items)
            .await
            .map_err(|e| anyhow::anyhow!("create monitored items: {e}"))?;
        created += results
            .iter()
            .filter(|r| r.result.status_code.is_good())
            .count();
    }
    println!(
        "OPC-UA device bench0 created {created}/{} monitored items",
        node_ids.len()
    );

    let code = event_loop.await?;
    anyhow::bail!("the session ended: {code:?}")
}

/// How many monitored items to create per call: the server's
/// MaxMonitoredItemsPerCall when it announces one, at most [`ITEMS_PER_CALL`].
async fn items_per_call(session: &Session) -> usize {
    let limit = ReadValueId {
        node_id: VariableId::Server_ServerCapabilities_OperationLimits_MaxMonitoredItemsPerCall
            .into(),
        attribute_id: AttributeId::Value as u32,
        index_range: NumericRange::None,
        data_encoding: opcua::types::QualifiedName::null(),
    };
    let announced = session
        .read(&[limit], TimestampsToReturn::Neither, 0.0)
        .await
        .ok()
        .and_then(|values| values.into_iter().next())
        .and_then(|value| match value.value {
            Some(Variant::UInt32(n)) if n > 0 => Some(n as usize),
            _ => None,
        });
    announced.map_or(ITEMS_PER_CALL, |n| n.min(ITEMS_PER_CALL))
}

/// Logs the counters once a second (and closed ticks, with `BENCH_SEQ`).
fn start_stats_log() {
    tokio::spawn(async {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            println!(
                "opcua_bench delivered={} superseded={} allocs={}",
                VALUES_DELIVERED.load(Ordering::Relaxed),
                VALUES_SUPERSEDED.load(Ordering::Relaxed),
                alloc_count::allocations().unwrap_or(0)
            );
            if let Some(seq) = seq::SEQ.as_ref() {
                seq.lock().unwrap_or_else(|e| e.into_inner()).log_closed();
            }
        }
    });
}

/// Quality of a value, from its OPC UA status code.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Quality {
    #[default]
    Good,
    Uncertain,
    UncertainStale,
    Bad,
    BadCommFailure,
    BadDeviceError,
    BadConfigError,
}

impl Quality {
    fn is_good(self) -> bool {
        self == Quality::Good
    }
    fn is_bad(self) -> bool {
        matches!(
            self,
            Quality::Bad
                | Quality::BadCommFailure
                | Quality::BadDeviceError
                | Quality::BadConfigError
        )
    }
}

/// One tag's latest change not yet in the table.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Change {
    value: f64,
    quality: Quality,
    /// The server's source timestamp in Unix ms.
    source_ms: Option<i64>,
}

/// The changes of the subscription's tags between the subscription callback
/// and the task that writes them to the table: at most one per tag, so it is
/// bounded by the tag count and never drops a tag's latest value. A tag that
/// changes again before the writer took its last change keeps the newer one
/// (counted in [`VALUES_SUPERSEDED`]).
struct Feed {
    pending: Mutex<Pending>,
    wake: tokio::sync::Notify,
    /// The subscription is gone: the writer stops once it has written the rest.
    closed: AtomicBool,
}

#[derive(Default)]
struct Pending {
    /// By tag index; `Some` while waiting for the writer.
    slots: Vec<Option<Change>>,
    /// Tags with a change waiting, in the order they first changed.
    waiting: Vec<u32>,
    /// `BENCH_SEQ`: what the subscription received, per tick.
    seq: Option<seq::SeqStage>,
}

impl Pending {
    /// Store the change of the tag with `client_handle` (index + 1). Returns
    /// whether it replaced one the writer had not taken yet, `None` for a
    /// handle that is not ours.
    fn set(&mut self, client_handle: u32, change: Change) -> Option<bool> {
        let index = client_handle.checked_sub(1)?;
        let slot = self.slots.get_mut(index as usize)?;
        let superseded = slot.replace(change).is_some();
        if !superseded {
            self.waiting.push(index);
        }
        Some(superseded)
    }

    /// Move every waiting change into `out` as `(tag index, change)`.
    fn take(&mut self, out: &mut Vec<(u32, Change)>) {
        for index in self.waiting.drain(..) {
            if let Some(change) = self.slots.get_mut(index as usize).and_then(Option::take) {
                out.push((index, change));
            }
        }
    }
}

impl Feed {
    fn new(tags: usize) -> Self {
        Self {
            pending: Mutex::new(Pending {
                slots: vec![None; tags],
                waiting: Vec::new(),
                seq: seq::SeqStage::new(tags, 0),
            }),
            wake: tokio::sync::Notify::new(),
            closed: AtomicBool::new(false),
        }
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The subscription callback: takes each publish response whole and files its
/// data changes into the [`Feed`] by client handle, with no lookup by node id
/// and no allocation per value.
struct Notifier {
    feed: Arc<Feed>,
}

impl OnSubscriptionNotificationCore for Notifier {
    fn on_subscription_notification(
        &mut self,
        notification: NotificationMessage,
        _items: MonitoredItemMap<'_>,
    ) {
        self.file(notification);
    }
}

impl Notifier {
    fn file(&mut self, notification: NotificationMessage) {
        let Some(data) = notification.notification_data else {
            return;
        };
        let (mut received, mut superseded) = (0u64, 0u64);
        {
            let mut pending = self.feed.pending();
            for object in data {
                let Some(changes) = object.into_inner_as::<DataChangeNotification>() else {
                    continue;
                };
                for item in changes.monitored_items.into_iter().flatten() {
                    let Some((value, quality)) = reading_of(&item.value) else {
                        continue;
                    };
                    let change = Change {
                        value,
                        quality,
                        source_ms: item
                            .value
                            .source_timestamp
                            .map(|t| t.as_chrono().timestamp_millis()),
                    };
                    if let Some(seq) = pending.seq.as_mut() {
                        seq.see(item.client_handle.wrapping_sub(1), value);
                    }
                    if let Some(replaced) = pending.set(item.client_handle, change) {
                        received += 1;
                        superseded += u64::from(replaced);
                    }
                }
            }
            if let Some(seq) = pending.seq.as_mut() {
                seq.flush();
            }
        }
        if received > 0 {
            VALUES_DELIVERED.fetch_add(received, Ordering::Relaxed);
            if superseded > 0 {
                VALUES_SUPERSEDED.fetch_add(superseded, Ordering::Relaxed);
            }
            self.feed.wake.notify_one();
        }
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        self.feed.closed.store(true, Ordering::Release);
        self.feed.wake.notify_one();
    }
}

/// The latest value of every tag, keyed by tag name, as a SCADA's live cache
/// keeps it: value, time (the source time unless it is in the future) and the
/// quality of tags that are not good.
#[derive(Clone, Default)]
struct Table {
    inner: Arc<tokio::sync::RwLock<TableInner>>,
}

#[derive(Default)]
struct TableInner {
    values: HashMap<String, f64>,
    ts_ms: HashMap<String, i64>,
    quality: HashMap<String, Quality>,
}

/// A source time further ahead of our clock than this is not believed.
const MAX_SOURCE_CLOCK_AHEAD_MS: i64 = 5_000;

/// Set `map[name] = value`, allocating the key only the first time.
fn set_in_place<V>(map: &mut HashMap<String, V>, name: &str, value: V) {
    match map.get_mut(name) {
        Some(slot) => *slot = value,
        None => {
            map.insert(name.to_string(), value);
        }
    }
}

impl Table {
    async fn merge<'a>(&self, readings: impl IntoIterator<Item = (&'a str, Change)>) {
        let mut t = self.inner.write().await;
        let now = now_ms() as i64;
        for (name, change) in readings {
            let ts = change
                .source_ms
                .filter(|t| *t <= now + MAX_SOURCE_CLOCK_AHEAD_MS)
                .unwrap_or(now);
            set_in_place(&mut t.values, name, change.value);
            set_in_place(&mut t.ts_ms, name, ts);
            if change.quality.is_good() {
                if !t.quality.is_empty() {
                    t.quality.remove(name);
                }
            } else {
                set_in_place(&mut t.quality, name, change.quality);
            }
        }
    }

    #[cfg(test)]
    async fn get(&self, name: &str) -> Option<(f64, i64, Quality)> {
        let t = self.inner.read().await;
        Some((
            *t.values.get(name)?,
            *t.ts_ms.get(name)?,
            t.quality.get(name).copied().unwrap_or_default(),
        ))
    }
}

/// Writes the changes to the table as they come, one merge for all the
/// changes waiting, until the subscription is gone.
async fn write_to_table(table: Table, feed: Arc<Feed>, names: Arc<[String]>) {
    let latency_tag = names.iter().position(|name| name == SEND_TIME);
    let mut batch: Vec<(u32, Change)> = Vec::new();
    let mut seq = seq::SeqStage::new(names.len(), 1);
    loop {
        feed.wake.notified().await;
        // Read before taking: a change filed after this is still taken now or
        // on the wake-up it sent.
        let closed = feed.closed.load(Ordering::Acquire);
        feed.pending().take(&mut batch);
        if !batch.is_empty() {
            table
                .merge(batch.iter().filter_map(|(index, change)| {
                    Some((names.get(*index as usize)?.as_str(), *change))
                }))
                .await;
            if let Some(tag) = latency_tag
                && let Some((_, change)) = batch.iter().find(|(index, _)| *index as usize == tag)
            {
                log_latency(change.value);
            }
            if let Some(seq) = seq.as_mut() {
                for (index, change) in &batch {
                    seq.see(*index, change.value);
                }
                seq.flush();
            }
            batch.clear();
        }
        if closed {
            break;
        }
    }
}

/// The value and quality a data change carries. A bad status yields NaN
/// whatever value came with it (servers often repeat the last one); a value
/// that is not a number is skipped unless the status already says bad.
fn reading_of(data_value: &DataValue) -> Option<(f64, Quality)> {
    let quality = data_value
        .status
        .map(status_quality)
        .unwrap_or(Quality::Good);
    if quality.is_bad() {
        return Some((f64::NAN, quality));
    }
    let value = data_value.value.as_ref().and_then(variant_to_f64)?;
    Some((value, quality))
}

/// Map an OPC UA status code to a quality, keeping the reasons a SCADA acts on.
fn status_quality(status: StatusCode) -> Quality {
    if status.is_good() {
        return Quality::Good;
    }
    if status.is_uncertain() {
        return if status.sub_code() == StatusCode::UncertainLastUsableValue.sub_code() {
            Quality::UncertainStale
        } else {
            Quality::Uncertain
        };
    }
    let sub = status.sub_code();
    let is = |code: StatusCode| sub == code.sub_code();
    if is(StatusCode::BadCommunicationError)
        || is(StatusCode::BadNoCommunication)
        || is(StatusCode::BadTimeout)
        || is(StatusCode::BadServerNotConnected)
        || is(StatusCode::BadWaitingForInitialData)
    {
        Quality::BadCommFailure
    } else if is(StatusCode::BadConfigurationError)
        || is(StatusCode::BadNodeIdUnknown)
        || is(StatusCode::BadNotConnected)
    {
        Quality::BadConfigError
    } else if is(StatusCode::BadDeviceFailure)
        || is(StatusCode::BadSensorFailure)
        || is(StatusCode::BadOutOfService)
    {
        Quality::BadDeviceError
    } else {
        Quality::Bad
    }
}

/// A number from a scalar Variant: booleans as 0/1, integers and floats as
/// f64, anything else `None`.
fn variant_to_f64(variant: &Variant) -> Option<f64> {
    match variant {
        Variant::Boolean(b) => Some(if *b { 1.0 } else { 0.0 }),
        Variant::SByte(v) => Some(*v as f64),
        Variant::Byte(v) => Some(*v as f64),
        Variant::Int16(v) => Some(*v as f64),
        Variant::UInt16(v) => Some(*v as f64),
        Variant::Int32(v) => Some(*v as f64),
        Variant::UInt32(v) => Some(*v as f64),
        Variant::Int64(v) => Some(*v as f64),
        Variant::UInt64(v) => Some(*v as f64),
        Variant::Float(v) => Some(*v as f64),
        Variant::Double(v) => Some(*v),
        _ => None,
    }
}

/// `BENCH_SEQ=1`: count every change of the simulator once, by the tick it
/// was made in. `opcua-sim --tags` writes tick `n` to tag `k` as
/// `n + k * 1e-6`, so the whole part of a value names its tick. Per tag the
/// check keeps the last tick it saw, at two points: received from the server
/// (the subscription callback) and written to the table (after the feed kept
/// only each tag's newest change). A tick is logged once it is
/// [`SEQ_CLOSE_AFTER`](seq) ticks old, as
/// `opcua_bench seq tick=N received=R cached=C repeated=D reordered=O`:
/// distinct changes received, those that reached the table, changes seen
/// again (same tag, same tick) and changes older than one already seen.
/// bench.py compares `received` with the changes the simulator made in each
/// tick, which it knows exactly, so the count does not depend on where a time
/// window starts or ends.
mod seq {
    use std::sync::{LazyLock, Mutex};

    pub(super) static SEQ: LazyLock<Option<Mutex<SeqCounts>>> = LazyLock::new(|| {
        std::env::var_os("BENCH_SEQ").map(|_| Mutex::new(SeqCounts::default()))
    });

    /// Ticks this much older than the newest seen are complete and logged.
    const SEQ_CLOSE_AFTER: u64 = 10;

    /// The tick a benchmark value was made in: `None` for the initial 0 and
    /// for `SendTime` (Unix ms, far above any tick count).
    pub(super) fn tick_of(value: f64) -> Option<u64> {
        (value.is_finite() && (1.0..1e9).contains(&value)).then_some(value as u64)
    }

    /// Counts per tick: received, cached, repeated, reordered.
    #[derive(Default)]
    pub(super) struct SeqCounts {
        ticks: std::collections::BTreeMap<u64, [u64; 4]>,
        newest: u64,
        /// Ticks up to this one have been logged.
        logged: u64,
    }

    impl SeqCounts {
        pub(super) fn log_closed(&mut self) {
            let close = self.newest.saturating_sub(SEQ_CLOSE_AFTER);
            while let Some(entry) = self.ticks.first_entry() {
                if *entry.key() > close {
                    break;
                }
                let (tick, [received, cached, repeated, reordered]) = entry.remove_entry();
                println!(
                    "opcua_bench seq tick={tick} received={received} cached={cached} repeated={repeated} reordered={reordered}"
                );
                self.logged = tick;
            }
        }
    }

    /// One stage of the check (received or cached): the last tick per tag
    /// index, and what one batch added, merged into [`SEQ`] at the end.
    pub(super) struct SeqStage {
        last: Vec<u64>,
        /// 0 = received, 1 = cached.
        stage: usize,
        batch: Vec<(u64, [u64; 4])>,
    }

    impl SeqStage {
        pub(super) fn new(tags: usize, stage: usize) -> Option<Self> {
            SEQ.as_ref().map(|_| Self {
                last: vec![0; tags],
                stage,
                batch: Vec::new(),
            })
        }

        pub(super) fn see(&mut self, index: u32, value: f64) {
            let (Some(tick), Some(last)) = (tick_of(value), self.last.get_mut(index as usize))
            else {
                return;
            };
            let slot = if tick > *last {
                *last = tick;
                self.stage
            } else if tick == *last {
                2
            } else {
                3
            };
            match self.batch.iter_mut().find(|(t, _)| *t == tick) {
                Some((_, counts)) => counts[slot] += 1,
                None => {
                    let mut counts = [0; 4];
                    counts[slot] = 1;
                    self.batch.push((tick, counts));
                }
            }
        }

        pub(super) fn flush(&mut self) {
            if self.batch.is_empty() {
                return;
            }
            let Some(seq) = SEQ.as_ref() else { return };
            let mut seq = seq.lock().unwrap_or_else(|e| e.into_inner());
            for (tick, counts) in self.batch.drain(..) {
                // A tick already logged is not reopened: the late change is
                // missing from its line, the conservative error.
                if tick <= seq.logged {
                    continue;
                }
                seq.newest = seq.newest.max(tick);
                let entry = seq.ticks.entry(tick).or_default();
                for (sum, n) in entry.iter_mut().zip(counts) {
                    *sum += n;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_to_f64_converts_numbers_and_skips_the_rest() {
        assert_eq!(variant_to_f64(&Variant::Boolean(true)), Some(1.0));
        assert_eq!(variant_to_f64(&Variant::Int16(-100)), Some(-100.0));
        assert_eq!(variant_to_f64(&Variant::UInt32(300)), Some(300.0));
        assert_eq!(variant_to_f64(&Variant::Byte(255)), Some(255.0));
        assert_eq!(variant_to_f64(&Variant::Double(3.5)), Some(3.5));
        assert_eq!(
            variant_to_f64(&Variant::String(opcua::types::UAString::from("hello"))),
            None
        );
        assert_eq!(variant_to_f64(&Variant::Empty), None);
    }

    fn data_value(value: Option<Variant>, status: Option<StatusCode>) -> DataValue {
        DataValue {
            value,
            status,
            ..Default::default()
        }
    }

    #[test]
    fn status_codes_map_to_quality() {
        assert_eq!(status_quality(StatusCode::Good), Quality::Good);
        assert_eq!(status_quality(StatusCode::Uncertain), Quality::Uncertain);
        assert_eq!(
            status_quality(StatusCode::UncertainLastUsableValue),
            Quality::UncertainStale
        );
        assert_eq!(
            status_quality(StatusCode::BadCommunicationError),
            Quality::BadCommFailure
        );
        assert_eq!(
            status_quality(StatusCode::BadNodeIdUnknown),
            Quality::BadConfigError
        );
        assert_eq!(
            status_quality(StatusCode::BadSensorFailure),
            Quality::BadDeviceError
        );
        assert_eq!(status_quality(StatusCode::BadUnexpectedError), Quality::Bad);
    }

    #[test]
    fn a_bad_data_change_is_nan_whatever_value_it_carries() {
        let (v, q) = reading_of(&data_value(
            Some(Variant::Double(12.0)),
            Some(StatusCode::BadSensorFailure),
        ))
        .unwrap();
        assert!(v.is_nan());
        assert_eq!(q, Quality::BadDeviceError);
        assert!(reading_of(&data_value(None, Some(StatusCode::BadTimeout))).is_some());
        assert_eq!(reading_of(&data_value(None, None)), None);
    }

    fn change(value: f64) -> Change {
        Change {
            value,
            quality: Quality::Good,
            source_ms: None,
        }
    }

    #[test]
    fn pending_keeps_the_latest_change_per_tag_in_first_change_order() {
        let mut pending = Pending {
            slots: vec![None; 3],
            ..Default::default()
        };
        assert_eq!(pending.set(3, change(1.0)), Some(false));
        assert_eq!(pending.set(1, change(2.0)), Some(false));
        assert_eq!(pending.set(3, change(3.0)), Some(true), "superseded");
        assert_eq!(pending.set(0, change(9.0)), None, "handles start at 1");
        assert_eq!(pending.set(4, change(9.0)), None, "not one of ours");
        let mut out = Vec::new();
        pending.take(&mut out);
        assert_eq!(out, vec![(2, change(3.0)), (0, change(2.0))]);
        out.clear();
        pending.take(&mut out);
        assert!(out.is_empty(), "taken changes are gone");
        assert_eq!(pending.set(3, change(4.0)), Some(false), "a new change");
    }

    #[test]
    fn bench_ticks_come_from_the_whole_part() {
        assert_eq!(seq::tick_of(17.000_042), Some(17));
        assert_eq!(seq::tick_of(1.0), Some(1));
        assert_eq!(seq::tick_of(0.0), None);
        assert_eq!(seq::tick_of(1_764_000_000_000.0), None);
        assert_eq!(seq::tick_of(f64::NAN), None);
    }

    fn notification(items: Vec<(u32, DataValue)>) -> NotificationMessage {
        let changes = DataChangeNotification {
            monitored_items: Some(
                items
                    .into_iter()
                    .map(
                        |(client_handle, value)| opcua::types::MonitoredItemNotification {
                            client_handle,
                            value,
                        },
                    )
                    .collect(),
            ),
            diagnostic_infos: None,
        };
        NotificationMessage {
            sequence_number: 1,
            publish_time: opcua::types::DateTime::now(),
            notification_data: Some(vec![opcua::types::ExtensionObject::from_message(changes)]),
        }
    }

    /// Publish responses go through the feed to the table by client handle,
    /// with the server's source time; the writer stops with the subscription.
    #[tokio::test]
    async fn notifications_reach_the_table_by_client_handle() {
        let table = Table::default();
        let names: Arc<[String]> = ["a".to_string(), "b".to_string()].into();
        let feed = Arc::new(Feed::new(names.len()));
        let writer = tokio::spawn(write_to_table(table.clone(), feed.clone(), names));
        let mut notifier = Notifier { feed };
        let source_ms = opcua::types::DateTime::now().as_chrono().timestamp_millis() - 60_000;
        let earlier = opcua::types::DateTime::from(
            opcua::types::DateTimeUtc::from_timestamp_millis(source_ms).unwrap(),
        );
        notifier.file(notification(vec![
            (2, DataValue::new_at(7.5f64, earlier)),
            (
                1,
                data_value(
                    Some(Variant::Int32(3)),
                    Some(StatusCode::BadSensorFailure),
                ),
            ),
            (9, DataValue::new_now(1.0f64)),
        ]));
        drop(notifier);
        tokio::time::timeout(Duration::from_secs(5), writer)
            .await
            .expect("the writer stops once the subscription is gone")
            .unwrap();

        let (b, b_ts, b_q) = table.get("b").await.unwrap();
        assert_eq!((b, b_ts, b_q), (7.5, source_ms, Quality::Good));
        let (a, _, a_q) = table.get("a").await.unwrap();
        assert!(a.is_nan());
        assert_eq!(a_q, Quality::BadDeviceError);
    }
}
