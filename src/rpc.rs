//! The host's native rpc: transport seam (the `rpc-bridge` feature).
//!
//! A web UI framework's `RpcInvoker.invoke(service, method, request)` becomes, in
//! a Servo-hosted renderer, `fetch("rpc://Service/Method", …)` — served here by
//! native Rust: no CORS, no browser gRPC-Web. A real host swaps the canned rows
//! for a gRPC call (`load` is async, so it can `.await`).

use std::future::Future;
use std::pin::Pin;

use headers::{ContentType, HeaderMapExt};
use servo::protocol_handler::{
    DoneChannel, FetchContext, HttpStatus, ProtocolHandler, ProtocolRegistry, Request, Response,
    ResourceFetchTiming, ResponseBody,
};

/// A `ProtocolRegistry` with the `rpc:` scheme registered, to hand to `ServoBuilder`.
pub fn registry() -> ProtocolRegistry {
    let mut registry = ProtocolRegistry::default();
    let _ = registry.register("rpc", RpcProtocolHandler::default());
    registry
}

#[derive(Default)]
struct RpcProtocolHandler;

impl ProtocolHandler for RpcProtocolHandler {
    fn load(
        &self,
        request: &mut Request,
        _done_chan: &mut DoneChannel,
        _context: &FetchContext,
    ) -> Pin<Box<dyn Future<Output = Response> + Send>> {
        let url = request.current_url();
        let service = url.host_str().unwrap_or_default().to_string();
        let method = url.path().trim_start_matches('/').to_string();
        // A real host dispatches the gRPC call here and serializes the result.
        let body = format!(
            r#"{{"rows":[{{"source":"native-rpc-handler","service":"{service}","method":"{method}"}}]}}"#
        );
        let mut response = Response::new(url, ResourceFetchTiming::new(request.timing_type()));
        *response.body.lock() = ResponseBody::Done(body.into_bytes());
        response.headers.typed_insert(ContentType::json());
        response.status = HttpStatus::default();
        Box::pin(std::future::ready(response))
    }

    fn is_fetchable(&self) -> bool {
        true
    }

    // Secure-context pages (e.g. served from 127.0.0.1) otherwise block a fetch to
    // a non-secure scheme as mixed content; mark rpc: secure to bypass that.
    fn is_secure(&self) -> bool {
        true
    }
}
