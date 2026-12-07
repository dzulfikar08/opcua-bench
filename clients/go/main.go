// Baseline: a plain gopcua (github.com/gopcua/opcua) subscription client, the library Telegraf's opcua_listener is
// built on, pinned to the same version as the Telegraf release in clients/setup.sh.
//
//	gopcua-client --url opc.tcp://127.0.0.1:4840 --ns 2 --tags 10000 --interval-ms 1000
//
// Subscribes to Bench.SendTime and Bench.T000000.. (tags - 1 data tags) with the settings every client in this
// benchmark uses: publishing and sampling interval = --interval-ms, queue size 10, discard oldest, lifetime count
// 90, keep-alive count 30, at most 5000 notifications per publish, source timestamps. Items are created in calls
// of at most the server's MaxMonitoredItemsPerCall (capped at 1000).
//
// The notification loop only counts values and, for SendTime, logs the latency; it stores nothing. Prints the
// lines bench.py reads. allocs= is the Go runtime's count of heap objects allocated (/gc/heap/allocs:objects),
// which is not the same unit as malloc calls: small objects can share one allocation.
package main

import (
	"context"
	"flag"
	"fmt"
	"os"
	"runtime/metrics"
	"sync/atomic"
	"time"

	"github.com/gopcua/opcua"
	"github.com/gopcua/opcua/id"
	"github.com/gopcua/opcua/ua"
)

const itemsPerCall = 1000

func main() {
	url := flag.String("url", "", "server endpoint")
	ns := flag.Int("ns", 2, "namespace index of the bench tags")
	tags := flag.Int("tags", 0, "monitored items (SendTime + tags-1 data tags)")
	intervalMs := flag.Int("interval-ms", 1000, "publishing and sampling interval")
	flag.Parse()
	if err := run(*url, uint16(*ns), *tags, *intervalMs); err != nil {
		fmt.Printf("OPC-UA device bench0 error: %v\n", err)
		os.Exit(1)
	}
}

func run(url string, ns uint16, tags, intervalMs int) error {
	ctx := context.Background()
	endpoints, err := opcua.GetEndpoints(ctx, url)
	if err != nil {
		return fmt.Errorf("get endpoints: %w", err)
	}
	ep, err := opcua.SelectEndpoint(endpoints, ua.SecurityPolicyURINone, ua.MessageSecurityModeNone)
	if err != nil {
		return err
	}
	c, err := opcua.NewClient(url,
		opcua.SecurityFromEndpoint(ep, ua.UserTokenTypeAnonymous),
		opcua.AuthAnonymous(),
		opcua.RequestTimeout(30*time.Second),
		opcua.AutoReconnect(false),
	)
	if err != nil {
		return err
	}
	if err := c.Connect(ctx); err != nil {
		return err
	}
	defer c.Close(ctx)

	interval := time.Duration(intervalMs) * time.Millisecond
	notify := make(chan *opcua.PublishNotificationData, 64)
	sub, err := c.Subscribe(ctx, &opcua.SubscriptionParameters{
		Interval:                   interval,
		LifetimeCount:              90,
		MaxKeepAliveCount:          30,
		MaxNotificationsPerPublish: 5000,
		Priority:                   0,
	}, notify)
	if err != nil {
		return fmt.Errorf("subscribe: %w", err)
	}

	perCall := itemsPerCall
	if res, err := c.Read(ctx, &ua.ReadRequest{
		NodesToRead:        []*ua.ReadValueID{{NodeID: ua.NewNumericNodeID(0, id.Server_ServerCapabilities_OperationLimits_MaxMonitoredItemsPerCall), AttributeID: ua.AttributeIDValue}},
		TimestampsToReturn: ua.TimestampsToReturnNeither,
	}); err == nil && len(res.Results) == 1 && res.Results[0].Value != nil {
		if n, ok := res.Results[0].Value.Value().(uint32); ok && n > 0 && int(n) < perCall {
			perCall = int(n)
		}
	}

	ids := make([]*ua.NodeID, 0, tags)
	ids = append(ids, ua.NewStringNodeID(ns, "Bench.SendTime"))
	for k := 0; k < tags-1; k++ {
		ids = append(ids, ua.NewStringNodeID(ns, fmt.Sprintf("Bench.T%06d", k)))
	}

	var delivered atomic.Uint64
	go func() {
		for msg := range notify {
			if msg.Error != nil {
				fmt.Printf("subscription error: %v\n", msg.Error)
				continue
			}
			changes, ok := msg.Value.(*ua.DataChangeNotification)
			if !ok {
				continue
			}
			delivered.Add(uint64(len(changes.MonitoredItems)))
			for _, item := range changes.MonitoredItems {
				if item.ClientHandle == 1 && item.Value != nil && item.Value.Value != nil {
					if sent, ok := item.Value.Value.Value().(float64); ok {
						fmt.Printf("opcua_bench latency_ms=%.1f\n", float64(time.Now().UnixNano())/1e6-sent)
					}
				}
			}
		}
	}()

	ok := 0
	for start := 0; start < len(ids); start += perCall {
		end := min(start+perCall, len(ids))
		reqs := make([]*ua.MonitoredItemCreateRequest, 0, end-start)
		for i := start; i < end; i++ {
			req := opcua.NewMonitoredItemCreateRequestWithDefaults(ids[i], ua.AttributeIDValue, uint32(i+1))
			req.RequestedParameters.SamplingInterval = float64(intervalMs)
			req.RequestedParameters.QueueSize = 10
			req.RequestedParameters.DiscardOldest = true
			reqs = append(reqs, req)
		}
		res, err := sub.Monitor(ctx, ua.TimestampsToReturnSource, reqs...)
		if err != nil {
			return fmt.Errorf("create monitored items: %w", err)
		}
		for _, r := range res.Results {
			if r.StatusCode == ua.StatusOK {
				ok++
			}
		}
	}
	fmt.Printf("OPC-UA device bench0 created %d/%d monitored items\n", ok, len(ids))

	sample := []metrics.Sample{{Name: "/gc/heap/allocs:objects"}}
	for range time.Tick(time.Second) {
		metrics.Read(sample)
		fmt.Printf("opcua_bench delivered=%d superseded=0 allocs=%d\n", delivered.Load(), sample[0].Value.Uint64())
	}
	return nil
}
