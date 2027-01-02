//! Structured logging (GCP Cloud Logging JSON), W3C `traceparent`, and optional OTLP setup.

use std::fmt;
use std::io;
use std::sync::OnceLock;

use chrono::Utc;
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram};
use opentelemetry::trace::{
    SpanContext, SpanId, TraceContextExt as _, TraceFlags, TraceId, TraceState, TracerProvider as _,
};
use opentelemetry_otlp::{MetricExporter, SpanExporter, WithExportConfig as _};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::metrics::periodic_reader_with_async_runtime::PeriodicReader;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::runtime::Tokio as OtelTokioRuntime;
use opentelemetry_sdk::trace::SdkTracerProvider;
use opentelemetry_sdk::trace::span_processor_with_async_runtime::BatchSpanProcessor;
use rand::Rng as _;
use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::layer::{Context as LayerContext, SubscriberExt as _};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::config::{AppConfig, LogFormat};

/// Parsed W3C Trace Context (`00-<trace_id>-<span_id>-<flags>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceContext {
    /// 32 lowercase hex characters representing a 128-bit trace ID.
    pub trace_id: String,
    /// 16 lowercase hex characters representing a 64-bit span ID.
    pub span_id: String,
    /// Trace flags byte.
    pub trace_flags: u8,
}

impl TraceContext {
    /// Formats this context as a W3C `traceparent` header value.
    #[must_use]
    pub fn to_traceparent(&self) -> String {
        format!(
            "00-{}-{}-{:02x}",
            self.trace_id, self.span_id, self.trace_flags
        )
    }

    /// Formats the GCP Cloud Logging trace resource path when `gcp_project_id` is configured.
    #[must_use]
    pub fn gcp_trace_path(&self, gcp_project_id: Option<&str>) -> Option<String> {
        gcp_project_id.map(|project| format!("projects/{project}/traces/{}", self.trace_id))
    }
}

/// Converts a validated W3C [`TraceContext`] into a remote OpenTelemetry parent context.
#[must_use]
pub fn remote_parent_context(trace_ctx: &TraceContext) -> opentelemetry::Context {
    let Ok(trace_id) = TraceId::from_hex(&trace_ctx.trace_id) else {
        return opentelemetry::Context::current();
    };
    let Ok(span_id) = SpanId::from_hex(&trace_ctx.span_id) else {
        return opentelemetry::Context::current();
    };
    let span_context = SpanContext::new(
        trace_id,
        span_id,
        TraceFlags::new(trace_ctx.trace_flags),
        true,
        TraceState::default(),
    );
    opentelemetry::Context::current().with_remote_span_context(span_context)
}

/// Strictly validates and parses a W3C `traceparent` header value.
///
/// Rejects wrong versions, uppercase hex, wrong segment lengths, and all-zero trace/span IDs.
#[must_use]
pub fn parse_traceparent(raw: &str) -> Option<TraceContext> {
    let trimmed = raw.trim();
    let mut parts = trimmed.split('-');
    let version = parts.next()?;
    let trace_id = parts.next()?;
    let span_id = parts.next()?;
    let flags = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if version != "00" || trace_id.len() != 32 || span_id.len() != 16 || flags.len() != 2 {
        return None;
    }
    if !is_lower_hex(trace_id) || !is_lower_hex(span_id) || !is_lower_hex(flags) {
        return None;
    }
    if is_all_zero(trace_id) || is_all_zero(span_id) {
        return None;
    }
    let trace_flags = u8::from_str_radix(flags, 16).ok()?;
    Some(TraceContext {
        trace_id: trace_id.to_owned(),
        span_id: span_id.to_owned(),
        trace_flags,
    })
}

/// Generates a fresh root W3C [`TraceContext`] using the OS CSPRNG.
#[must_use]
pub fn generate_trace_context() -> TraceContext {
    let mut trace_bytes = [0u8; 16];
    let mut span_bytes = [0u8; 8];
    rand::rng().fill_bytes(&mut trace_bytes);
    rand::rng().fill_bytes(&mut span_bytes);
    // Guarantee non-zero IDs per W3C Trace Context spec.
    if trace_bytes.iter().all(|b| *b == 0) {
        trace_bytes[15] = 1;
    }
    if span_bytes.iter().all(|b| *b == 0) {
        span_bytes[7] = 1;
    }
    TraceContext {
        trace_id: encode_lower_hex(&trace_bytes),
        span_id: encode_lower_hex(&span_bytes),
        trace_flags: 0x01,
    }
}

fn is_lower_hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_all_zero(s: &str) -> bool {
    s.bytes().all(|b| b == b'0')
}

fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

struct TelemetryMetrics {
    http_request_duration_ms: Histogram<f64>,
    sync_jobs_total: Counter<u64>,
    jev_decisions_total: Counter<u64>,
    llm_tokens_total: Counter<u64>,
}

static METRICS: OnceLock<TelemetryMetrics> = OnceLock::new();

fn telemetry_metrics() -> &'static TelemetryMetrics {
    METRICS.get_or_init(|| {
        let meter = opentelemetry::global::meter("switchback-server");
        TelemetryMetrics {
            http_request_duration_ms: meter
                .f64_histogram("http.server.request.duration")
                .with_description("HTTP request latency in milliseconds")
                .with_unit("ms")
                .build(),
            sync_jobs_total: meter
                .u64_counter("switchback.sync.jobs")
                .with_description("Total sync job executions by trigger, status, and provider mode")
                .build(),
            jev_decisions_total: meter
                .u64_counter("switchback.jev.decisions")
                .with_description("Layer 2 decision distribution by source, layer, and outcome")
                .build(),
            llm_tokens_total: meter
                .u64_counter("switchback.llm.tokens")
                .with_description(
                    "LLM and System One token usage by provider, model, and direction",
                )
                .build(),
        }
    })
}

/// Records an HTTP request latency observation on the global `OTel` meter.
pub fn record_http_request(method: &str, route: &str, status_code: u16, duration_ms: f64) {
    telemetry_metrics().http_request_duration_ms.record(
        duration_ms,
        &[
            KeyValue::new("http.request.method", method.to_owned()),
            KeyValue::new("http.route", route.to_owned()),
            KeyValue::new("http.response.status_code", i64::from(status_code)),
        ],
    );
}

/// Records a completed or failed sync job execution on the global `OTel` meter.
pub fn record_sync_job(trigger: &str, status: &str, provider_mode: &str) {
    telemetry_metrics().sync_jobs_total.add(
        1,
        &[
            KeyValue::new("sync.trigger", trigger.to_owned()),
            KeyValue::new("sync.status", status.to_owned()),
            KeyValue::new("provider.mode", provider_mode.to_owned()),
        ],
    );
}

/// Records a Layer 2 triage/intent/safety decision on the global `OTel` meter.
pub fn record_jev_decision(source: &str, decision_layer: &str, outcome: &str) {
    telemetry_metrics().jev_decisions_total.add(
        1,
        &[
            KeyValue::new("decision.source", source.to_owned()),
            KeyValue::new("decision.layer", decision_layer.to_owned()),
            KeyValue::new("decision.outcome", outcome.to_owned()),
        ],
    );
}

/// Records input and output token usage counters on the global `OTel` meter.
pub fn record_llm_tokens(provider: &str, model: &str, input_tokens: u64, output_tokens: u64) {
    let counter = &telemetry_metrics().llm_tokens_total;
    if input_tokens > 0 {
        counter.add(
            input_tokens,
            &[
                KeyValue::new("ai.provider", provider.to_owned()),
                KeyValue::new("ai.model", model.to_owned()),
                KeyValue::new("token.type", "input"),
            ],
        );
    }
    if output_tokens > 0 {
        counter.add(
            output_tokens,
            &[
                KeyValue::new("ai.provider", provider.to_owned()),
                KeyValue::new("ai.model", model.to_owned()),
                KeyValue::new("token.type", "output"),
            ],
        );
    }
}

/// Guard returned by [`init_telemetry`] that flushes `OTel` providers on graceful shutdown.
pub struct TelemetryGuard {
    tracer_provider: Option<SdkTracerProvider>,
    meter_provider: Option<SdkMeterProvider>,
}

impl TelemetryGuard {
    /// Flushes and shuts down OpenTelemetry exporters without panicking.
    pub fn shutdown(&self) {
        if let Some(provider) = &self.tracer_provider
            && let Err(err) = provider.shutdown()
        {
            tracing::warn!(error = %err, "failed to flush OpenTelemetry tracer provider");
        }
        if let Some(provider) = &self.meter_provider
            && let Err(err) = provider.shutdown()
        {
            tracing::warn!(error = %err, "failed to flush OpenTelemetry meter provider");
        }
    }
}

/// Initializes global `tracing` subscriber and optional non-blocking OTLP HTTP exporters.
///
/// # Errors
/// Returns an error if subscriber initialization fails.
pub fn init_telemetry(config: &AppConfig) -> Result<TelemetryGuard, anyhow::Error> {
    opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());
    let filter = EnvFilter::try_new(&config.log_level).unwrap_or_else(|_| EnvFilter::new("info"));

    let (tracer_provider, meter_provider) = match &config.otel_exporter_otlp_endpoint {
        Some(endpoint) => init_otlp_providers(endpoint.as_str(), config),
        None => (None, None),
    };

    if let Some(provider) = &meter_provider {
        opentelemetry::global::set_meter_provider(provider.clone());
    }
    let _ = telemetry_metrics();

    let otel_layer = tracer_provider.as_ref().map(|provider| {
        let tracer = provider.tracer("switchback-server");
        tracing_opentelemetry::layer().with_tracer(tracer)
    });

    match config.log_format {
        LogFormat::Pretty => {
            tracing_subscriber::registry()
                .with(filter)
                .with(SpanFieldsLayer)
                .with(otel_layer)
                .with(tracing_subscriber::fmt::layer().with_target(true))
                .try_init()
                .map_err(|err| {
                    anyhow::anyhow!("failed to initialize pretty tracing subscriber: {err}")
                })?;
        }
        LogFormat::Json => {
            tracing_subscriber::registry()
                .with(filter)
                .with(SpanFieldsLayer)
                .with(otel_layer)
                .with(
                    tracing_subscriber::fmt::layer()
                        .event_format(GcpJsonFormatter {
                            gcp_project_id: config.gcp_project_id.clone(),
                        })
                        .with_writer(io::stdout),
                )
                .try_init()
                .map_err(|err| {
                    anyhow::anyhow!("failed to initialize JSON tracing subscriber: {err}")
                })?;
        }
    }

    Ok(TelemetryGuard {
        tracer_provider,
        meter_provider,
    })
}

fn init_otlp_providers(
    endpoint: &str,
    config: &AppConfig,
) -> (Option<SdkTracerProvider>, Option<SdkMeterProvider>) {
    let resource = Resource::builder()
        .with_service_name("switchback-server")
        .build();

    let traces_endpoint = format!("{}/v1/traces", endpoint.trim_end_matches('/'));
    let tracer_provider = match SpanExporter::builder()
        .with_http()
        .with_endpoint(traces_endpoint)
        .build()
    {
        Ok(exporter) => {
            // Async reqwest-client MUST run on Tokio runtime; plain std::thread panics.
            let processor = BatchSpanProcessor::builder(exporter, OtelTokioRuntime).build();
            Some(
                SdkTracerProvider::builder()
                    .with_resource(resource.clone())
                    .with_span_processor(processor)
                    .build(),
            )
        }
        Err(err) => {
            // Tracing subscriber is not yet installed during telemetry bootstrap.
            eprintln!(
                "warning: failed to initialize OTLP trace exporter (env={}): {err}",
                config.app_env.as_str()
            );
            None
        }
    };

    let metrics_endpoint = format!("{}/v1/metrics", endpoint.trim_end_matches('/'));
    let meter_provider = match MetricExporter::builder()
        .with_http()
        .with_endpoint(metrics_endpoint)
        .build()
    {
        Ok(exporter) => {
            let reader = PeriodicReader::builder(exporter, OtelTokioRuntime).build();
            Some(
                SdkMeterProvider::builder()
                    .with_resource(resource)
                    .with_reader(reader)
                    .build(),
            )
        }
        Err(err) => {
            // Tracing subscriber is not yet installed during telemetry bootstrap.
            eprintln!(
                "warning: failed to initialize OTLP metric exporter (env={}): {err}",
                config.app_env.as_str()
            );
            None
        }
    };

    (tracer_provider, meter_provider)
}

struct SpanFieldsLayer;

impl<S> tracing_subscriber::Layer<S> for SpanFieldsLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: LayerContext<'_, S>) {
        if let Some(span) = ctx.span(id) {
            let mut fields = SpanFields::default();
            let mut visitor = JsonFieldVisitor(&mut fields.values);
            attrs.record(&mut visitor);
            span.extensions_mut().insert(fields);
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: LayerContext<'_, S>) {
        if let Some(span) = ctx.span(id) {
            let mut exts = span.extensions_mut();
            let fields = exts.get_mut::<SpanFields>();
            if let Some(existing) = fields {
                let mut visitor = JsonFieldVisitor(&mut existing.values);
                values.record(&mut visitor);
            } else {
                let mut created = SpanFields::default();
                let mut visitor = JsonFieldVisitor(&mut created.values);
                values.record(&mut visitor);
                exts.insert(created);
            }
        }
    }
}

struct GcpJsonFormatter {
    gcp_project_id: Option<String>,
}

impl<S, N> FormatEvent<S, N> for GcpJsonFormatter
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let mut map = Map::new();
        let meta = event.metadata();
        let severity = match *meta.level() {
            Level::ERROR => "ERROR",
            Level::WARN => "WARNING",
            Level::INFO => "INFO",
            Level::DEBUG | Level::TRACE => "DEBUG",
        };
        map.insert("severity".to_owned(), Value::String(severity.to_owned()));
        map.insert(
            "timestamp".to_owned(),
            Value::String(Utc::now().to_rfc3339()),
        );
        map.insert("target".to_owned(), Value::String(meta.target().to_owned()));

        // Collect parent span fields (correlationId, operation, traceId, spanId, userId).
        if let Some(scope) = ctx.event_scope() {
            for span in scope.from_root() {
                let exts = span.extensions();
                if let Some(recorded) = exts.get::<SpanFields>() {
                    for (k, v) in &recorded.values {
                        map.insert(k.clone(), v.clone());
                    }
                }
            }
        }

        let mut visitor = JsonFieldVisitor(&mut map);
        event.record(&mut visitor);

        // Emit canonical GCP Cloud Logging trace/spanId fields whenever traceId/spanId exist.
        if let Some(Value::String(trace_id)) = map.remove("traceId") {
            let formatted = self
                .gcp_project_id
                .as_deref()
                .map_or(trace_id.clone(), |project| {
                    format!("projects/{project}/traces/{trace_id}")
                });
            map.insert(
                "logging.googleapis.com/trace".to_owned(),
                Value::String(formatted),
            );
        }
        if let Some(span_id) = map.remove("spanId") {
            map.insert("logging.googleapis.com/spanId".to_owned(), span_id);
        }

        if let Ok(line) = serde_json::to_string(&Value::Object(map)) {
            writeln!(writer, "{line}")?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct SpanFields {
    values: Map<String, Value>,
}

struct JsonFieldVisitor<'a>(&'a mut Map<String, Value>);

impl Visit for JsonFieldVisitor<'_> {
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0
            .insert(field.name().to_owned(), Value::Number(value.into()));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0
            .insert(field.name().to_owned(), Value::Number(value.into()));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.insert(field.name().to_owned(), Value::Bool(value));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0
            .insert(field.name().to_owned(), Value::String(value.to_owned()));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0
            .insert(field.name().to_owned(), Value::String(format!("{value:?}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;

    #[test]
    fn test_parse_traceparent_accepts_valid_w3c_header() {
        let header = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let ctx = parse_traceparent(header).unwrap();
        assert_eq!(ctx.trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
        assert_eq!(ctx.span_id, "00f067aa0ba902b7");
        assert_eq!(ctx.trace_flags, 1);
        assert_eq!(ctx.to_traceparent(), header);
        assert_eq!(
            ctx.gcp_trace_path(Some("switchback-prod")).as_deref(),
            Some("projects/switchback-prod/traces/4bf92f3577b34da6a3ce929d0e0e4736")
        );
    }

    #[test]
    fn test_parse_traceparent_rejects_malformed_and_zero_ids() {
        let invalid = [
            "",
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            "00-short-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-extra",
        ];
        for sample in invalid {
            assert!(
                parse_traceparent(sample).is_none(),
                "should reject {sample}"
            );
        }
    }

    #[test]
    fn test_generate_trace_context_produces_parseable_roundtrip() {
        let generated = generate_trace_context();
        let parsed = parse_traceparent(&generated.to_traceparent()).unwrap();
        assert_eq!(parsed, generated);
    }

    #[test]
    fn test_span_fields_layer_propagates_trace_and_correlation_to_child_logs() {
        #[derive(Clone, Default)]
        struct BufWriter(Arc<Mutex<Vec<u8>>>);
        impl io::Write for BufWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let buf = Arc::new(Mutex::new(Vec::new()));
        let writer = BufWriter(Arc::clone(&buf));
        let subscriber = tracing_subscriber::registry().with(SpanFieldsLayer).with(
            tracing_subscriber::fmt::layer()
                .event_format(GcpJsonFormatter {
                    gcp_project_id: Some("switchback-test".to_owned()),
                })
                .with_writer(move || writer.clone()),
        );

        tracing::subscriber::with_default(subscriber, || {
            let parent = tracing::info_span!(
                "http_operation",
                correlationId = "cid-abc-123",
                operation = "GET /api/v1/health",
                traceId = "4bf92f3577b34da6a3ce929d0e0e4736",
                spanId = "00f067aa0ba902b7",
                userId = tracing::field::Empty,
            );
            let _entered = parent.enter();
            parent.record("userId", "athlete-42");
            tracing::info!("child handler log");
        });

        let raw = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        let line: Value = serde_json::from_str(raw.trim()).unwrap();
        assert_eq!(line["correlationId"], "cid-abc-123");
        assert_eq!(line["userId"], "athlete-42");
        assert_eq!(
            line["logging.googleapis.com/trace"],
            "projects/switchback-test/traces/4bf92f3577b34da6a3ce929d0e0e4736"
        );
        assert_eq!(line["logging.googleapis.com/spanId"], "00f067aa0ba902b7");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_otlp_trace_exporter_posts_protobuf_over_loopback_without_panic() {
        type CapturedOtlpRequests = Arc<Mutex<Vec<(String, Vec<u8>)>>>;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let received: CapturedOtlpRequests = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&received);

        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            if let Some(req) = read_single_http_request(&mut stream).await {
                captured.lock().unwrap().push(req);
            }
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            let _ = stream.flush().await;
        });

        let endpoint = format!("http://{addr}");
        let mut vars = BTreeMap::new();
        vars.insert("APP_ENV".to_owned(), "local".to_owned());
        vars.insert("DEV_AUTH_BYPASS".to_owned(), "true".to_owned());
        vars.insert("OTEL_EXPORTER_OTLP_ENDPOINT".to_owned(), endpoint.clone());
        let cfg = AppConfig::from_map(&vars).unwrap();

        let (tracer_provider, meter_provider) = init_otlp_providers(&endpoint, &cfg);
        let tracer_provider = tracer_provider.expect("tracer provider initialized");
        let otel_layer =
            tracing_opentelemetry::layer().with_tracer(tracer_provider.tracer("switchback-test"));
        let subscriber = tracing_subscriber::registry().with(otel_layer);

        tracing::subscriber::with_default(subscriber, || {
            let trace_ctx =
                parse_traceparent("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01")
                    .unwrap();
            let span = tracing::info_span!("otlp_loopback_probe", test = true);
            let _ = span.set_parent(remote_parent_context(&trace_ctx));
            let _guard = span.enter();
            tracing::info!("emitted probe span");
        });

        let guard = TelemetryGuard {
            tracer_provider: Some(tracer_provider),
            meter_provider,
        };
        guard.shutdown();
        server.await.unwrap();

        let requests = received.lock().unwrap();
        assert_eq!(requests.len(), 1, "expected 1 OTLP POST /v1/traces request");
        assert!(
            requests[0].0.starts_with("POST /v1/traces "),
            "unexpected request line: {}",
            requests[0].0
        );
        assert!(
            !requests[0].1.is_empty(),
            "expected non-empty OTLP protobuf trace payload"
        );
    }

    async fn read_single_http_request(
        stream: &mut tokio::net::TcpStream,
    ) -> Option<(String, Vec<u8>)> {
        let mut raw = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut content_length = 0usize;
        let mut header_end = None;
        loop {
            let n = stream.read(&mut chunk).await.unwrap();
            if n == 0 {
                return None;
            }
            raw.extend_from_slice(&chunk[..n]);
            if header_end.is_none()
                && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
            {
                header_end = Some(pos + 4);
                content_length = parse_content_length(&raw[..pos]);
            }
            if let Some(end) = header_end
                && raw.len() >= end + content_length
            {
                let req_line = String::from_utf8_lossy(&raw[..end])
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                return Some((req_line, raw[end..end + content_length].to_vec()));
            }
        }
    }

    fn parse_content_length(header_bytes: &[u8]) -> usize {
        String::from_utf8_lossy(header_bytes)
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|val| val.trim().parse().ok())
            })
            .unwrap_or(0)
    }
}
