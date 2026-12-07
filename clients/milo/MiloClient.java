// Baseline: an Eclipse Milo (Java) subscription client, using Milo's high-level OpcUaSubscription API with one
// DataValueListener per monitored item, as in Milo's examples.
//
//   java -cp <classes>:<lib/*> MiloClient --url opc.tcp://127.0.0.1:4840 --ns 2 --tags 10000 --interval-ms 1000
//
// Subscribes to Bench.SendTime and Bench.T000000.. (tags - 1 data tags) with the settings every client in this
// benchmark uses: publishing and sampling interval = --interval-ms, queue size 10, discard oldest, lifetime count
// 90, keep-alive count 30, at most 5000 notifications per publish. Items are created in calls of at most the
// server's MaxMonitoredItemsPerCall (capped at 1000). One difference: OpcUaSubscription always asks for both
// source and server timestamps (the other clients ask for source timestamps only).
//
// The listener only counts values and, for SendTime, prints the latency; it stores nothing. Prints the lines
// bench.py reads. No allocation count (allocs=0).

import static org.eclipse.milo.opcua.stack.core.types.builtin.unsigned.Unsigned.ubyte;
import static org.eclipse.milo.opcua.stack.core.types.builtin.unsigned.Unsigned.uint;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.concurrent.atomic.AtomicLong;
import org.eclipse.milo.opcua.sdk.client.OpcUaClient;
import org.eclipse.milo.opcua.sdk.client.subscriptions.OpcUaMonitoredItem;
import org.eclipse.milo.opcua.sdk.client.subscriptions.OpcUaSubscription;
import org.eclipse.milo.opcua.stack.core.security.SecurityPolicy;
import org.eclipse.milo.opcua.stack.core.types.builtin.LocalizedText;
import org.eclipse.milo.opcua.stack.core.types.builtin.NodeId;
import org.eclipse.milo.opcua.stack.core.types.builtin.unsigned.UInteger;
import org.eclipse.milo.opcua.stack.core.types.enumerated.MessageSecurityMode;

public class MiloClient {
  static final int ITEMS_PER_CALL = 1000;

  static String arg(String[] args, String name, String fallback) {
    for (int i = 0; i + 1 < args.length; i++) {
      if (args[i].equals(name)) return args[i + 1];
    }
    return fallback;
  }

  public static void main(String[] args) {
    try {
      run(args);
    } catch (Throwable e) {
      System.out.println("OPC-UA device bench0 error: " + e);
      System.out.flush();
      System.exit(1);
    }
  }

  static void run(String[] args) throws Exception {
    String url = arg(args, "--url", null);
    int ns = Integer.parseInt(arg(args, "--ns", "2"));
    int tags = Integer.parseInt(arg(args, "--tags", "0"));
    double interval = Double.parseDouble(arg(args, "--interval-ms", "1000"));

    OpcUaClient client =
        OpcUaClient.create(
            url,
            endpoints ->
                endpoints.stream()
                    .filter(e -> SecurityPolicy.None.getUri().equals(e.getSecurityPolicyUri()))
                    .filter(e -> e.getSecurityMode() == MessageSecurityMode.None)
                    .findFirst(),
            transport -> {},
            config ->
                config
                    .setApplicationName(LocalizedText.english("opcua-bench milo client"))
                    .setApplicationUri("urn:opcua-bench:milo")
                    .setRequestTimeout(uint(30_000)));
    client.connect();

    OpcUaSubscription subscription = new OpcUaSubscription(client, interval);
    subscription.setLifetimeAndKeepAliveCalculated(false);
    subscription.setLifetimeCount(uint(90));
    subscription.setMaxKeepAliveCount(uint(30));
    subscription.setMaxNotificationsPerPublish(uint(5000));
    subscription.setPriority(ubyte(0));
    Optional<UInteger> limit = client.getOperationLimits().maxMonitoredItemsPerCall();
    long perCall = ITEMS_PER_CALL;
    if (limit.isPresent() && limit.get().longValue() > 0) perCall = Math.min(perCall, limit.get().longValue());
    subscription.setMaxMonitoredItemsPerCall(uint(perCall));
    subscription.create();

    AtomicLong delivered = new AtomicLong();
    List<OpcUaMonitoredItem> items = new ArrayList<>(tags);
    for (int i = 0; i < tags; i++) {
      String id = i == 0 ? "Bench.SendTime" : String.format("Bench.T%06d", i - 1);
      OpcUaMonitoredItem item = OpcUaMonitoredItem.newDataItem(new NodeId(ns, id));
      item.setSamplingInterval(interval);
      item.setQueueSize(uint(10));
      item.setDiscardOldest(true);
      if (i == 0) {
        item.setDataValueListener(
            (it, value) -> {
              delivered.incrementAndGet();
              Object v = value.value().value();
              if (v instanceof Double sent) {
                System.out.printf("opcua_bench latency_ms=%.1f%n", System.currentTimeMillis() - sent);
              }
            });
      } else {
        item.setDataValueListener((it, value) -> delivered.incrementAndGet());
      }
      items.add(item);
    }
    subscription.addMonitoredItems(items);
    try {
      subscription.synchronizeMonitoredItems();
    } catch (Exception e) {
      // Items that failed are counted below.
    }
    long created =
        items.stream()
            .filter(it -> it.getCreateResult().map(s -> s.isGood()).orElse(false))
            .count();
    System.out.printf("OPC-UA device bench0 created %d/%d monitored items%n", created, tags);
    System.out.flush();

    while (true) {
      Thread.sleep(1000);
      System.out.printf("opcua_bench delivered=%d superseded=0 allocs=0%n", delivered.get());
      System.out.flush();
    }
  }
}
