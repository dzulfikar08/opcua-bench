/* Baseline: an open62541 (C) subscription client, in the library's documented style (one data change callback
 * per monitored item, the client driven by UA_Client_run_iterate on one thread).
 *
 *   open62541-client --url opc.tcp://127.0.0.1:4840 --ns 2 --tags 10000 --interval-ms 1000
 *
 * Subscribes to Bench.SendTime and Bench.T000000.. (tags - 1 data tags) with the settings every client in this
 * benchmark uses: publishing and sampling interval = --interval-ms, queue size 10, discard oldest, lifetime count
 * 90, keep-alive count 30, at most 5000 notifications per publish, source timestamps. Items are created in calls
 * of at most the server's MaxMonitoredItemsPerCall (capped at 1000).
 *
 * The callback only counts values and, for SendTime, prints the latency; it stores nothing. Prints the lines
 * bench.py reads. No allocation count (allocs=0).
 */
#include "open62541.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define ITEMS_PER_CALL 1000

static unsigned long long delivered = 0;
static const int SEND_TIME = 1; /* monContext of the SendTime item */

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static void on_change(UA_Client *client, UA_UInt32 subId, void *subContext, UA_UInt32 monId, void *monContext,
                      UA_DataValue *value) {
    (void)client; (void)subId; (void)subContext; (void)monId;
    delivered++;
    if(monContext == &SEND_TIME && value->hasValue && UA_Variant_hasScalarType(&value->value, &UA_TYPES[UA_TYPES_DOUBLE])) {
        printf("opcua_bench latency_ms=%.1f\n", now_ms() - *(UA_Double *)value->value.data);
    }
}

static const char *arg(int argc, char **argv, const char *name, const char *fallback) {
    for(int i = 1; i + 1 < argc; i++)
        if(strcmp(argv[i], name) == 0) return argv[i + 1];
    return fallback;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    const char *url = arg(argc, argv, "--url", NULL);
    int ns = atoi(arg(argc, argv, "--ns", "2"));
    int tags = atoi(arg(argc, argv, "--tags", "0"));
    double interval = atof(arg(argc, argv, "--interval-ms", "1000"));
    if(!url || tags < 1) {
        printf("OPC-UA device bench0 error: --url and --tags are required\n");
        return 2;
    }

    UA_ClientConfig config;
    memset(&config, 0, sizeof(config));
    config.logging = UA_Log_Stdout_new(UA_LOGLEVEL_WARNING);
    UA_ClientConfig_setDefault(&config);
    config.timeout = 30000;
    UA_Client *client = UA_Client_newWithConfig(&config);
    UA_StatusCode rc = UA_Client_connect(client, url);
    if(rc != UA_STATUSCODE_GOOD) {
        printf("OPC-UA device bench0 error: connect: %s\n", UA_StatusCode_name(rc));
        return 1;
    }

    UA_CreateSubscriptionRequest sreq = UA_CreateSubscriptionRequest_default();
    sreq.requestedPublishingInterval = interval;
    sreq.requestedLifetimeCount = 90;
    sreq.requestedMaxKeepAliveCount = 30;
    sreq.maxNotificationsPerPublish = 5000;
    sreq.publishingEnabled = true;
    sreq.priority = 0;
    UA_CreateSubscriptionResponse sresp = UA_Client_Subscriptions_create(client, sreq, NULL, NULL, NULL);
    if(sresp.responseHeader.serviceResult != UA_STATUSCODE_GOOD) {
        printf("OPC-UA device bench0 error: create subscription: %s\n",
               UA_StatusCode_name(sresp.responseHeader.serviceResult));
        return 1;
    }
    UA_UInt32 subId = sresp.subscriptionId;

    size_t per_call = ITEMS_PER_CALL;
    UA_Variant limit;
    UA_Variant_init(&limit);
    if(UA_Client_readValueAttribute(client,
           UA_NODEID_NUMERIC(0, UA_NS0ID_SERVER_SERVERCAPABILITIES_OPERATIONLIMITS_MAXMONITOREDITEMSPERCALL),
           &limit) == UA_STATUSCODE_GOOD &&
       UA_Variant_hasScalarType(&limit, &UA_TYPES[UA_TYPES_UINT32])) {
        UA_UInt32 n = *(UA_UInt32 *)limit.data;
        if(n > 0 && n < per_call) per_call = n;
    }
    UA_Variant_clear(&limit);

    size_t created = 0;
    char name[32];
    UA_MonitoredItemCreateRequest *items = calloc(per_call, sizeof(UA_MonitoredItemCreateRequest));
    UA_Client_DataChangeNotificationCallback *callbacks = calloc(per_call, sizeof(*callbacks));
    void **contexts = calloc(per_call, sizeof(void *));
    for(size_t start = 0; start < (size_t)tags; start += per_call) {
        size_t n = (size_t)tags - start < per_call ? (size_t)tags - start : per_call;
        for(size_t j = 0; j < n; j++) {
            size_t i = start + j;
            if(i == 0) snprintf(name, sizeof(name), "Bench.SendTime");
            else snprintf(name, sizeof(name), "Bench.T%06zu", i - 1);
            items[j] = UA_MonitoredItemCreateRequest_default(UA_NODEID_STRING_ALLOC((UA_UInt16)ns, name));
            items[j].requestedParameters.samplingInterval = interval;
            items[j].requestedParameters.queueSize = 10;
            items[j].requestedParameters.discardOldest = true;
            callbacks[j] = on_change;
            contexts[j] = i == 0 ? (void *)&SEND_TIME : NULL;
        }
        UA_CreateMonitoredItemsRequest mreq;
        UA_CreateMonitoredItemsRequest_init(&mreq);
        mreq.subscriptionId = subId;
        mreq.timestampsToReturn = UA_TIMESTAMPSTORETURN_SOURCE;
        mreq.itemsToCreate = items;
        mreq.itemsToCreateSize = n;
        UA_CreateMonitoredItemsResponse mresp =
            UA_Client_MonitoredItems_createDataChanges(client, mreq, contexts, callbacks, NULL);
        if(mresp.responseHeader.serviceResult != UA_STATUSCODE_GOOD) {
            printf("OPC-UA device bench0 error: create monitored items: %s\n",
                   UA_StatusCode_name(mresp.responseHeader.serviceResult));
            return 1;
        }
        for(size_t j = 0; j < mresp.resultsSize; j++)
            if(mresp.results[j].statusCode == UA_STATUSCODE_GOOD) created++;
        UA_CreateMonitoredItemsResponse_clear(&mresp);
        for(size_t j = 0; j < n; j++) UA_MonitoredItemCreateRequest_clear(&items[j]);
    }
    free(items);
    free(callbacks);
    free(contexts);
    printf("OPC-UA device bench0 created %zu/%d monitored items\n", created, tags);

    double next = now_ms() + 1000;
    for(;;) {
        rc = UA_Client_run_iterate(client, 100);
        if(rc != UA_STATUSCODE_GOOD) {
            printf("OPC-UA device bench0 error: %s\n", UA_StatusCode_name(rc));
            return 1;
        }
        double t = now_ms();
        if(t >= next) {
            printf("opcua_bench delivered=%llu superseded=0 allocs=0\n", delivered);
            next += 1000;
            if(next < t) next = t + 1000;
        }
    }
}
