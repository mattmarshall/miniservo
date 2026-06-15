# miniservo

A minimal [`libservo`](https://github.com/servo/servo) embedder: a **chrome-less
window with one `WebView`** — no servoshell, no tabs/toolbar. The "fully ours" web
window: like a `WKWebView` host, but on an engine you can actually fork.

It's a **host**, not a renderer: it owns the OS window + event loop and hands a
single `WebView` a URL. Point it at any web app and that app runs on an engine you
own instead of a system WebView or a browser tab.

```sh
miniservo https://servo.org              # or any URL, incl. a local app
```

## Building

libservo is **not on crates.io**, so it's pinned as a git dependency in
`Cargo.toml`. Because of that, the build needs Servo's own build environment,
which a git-dependency does **not** inherit — this repo replicates the necessary
pieces so a plain `cargo build` works:

- **`rust-toolchain.toml`** pins the Rust channel Servo requires (`1.95.0`).
- **`.cargo/config.toml`** sets `RUSTC_BOOTSTRAP=crown,script,…` (Servo's crates
  use nightly features on stable through it) and `MACOSX_DEPLOYMENT_TARGET`.
- **`Cargo.toml`** dep versions (`winit`, `euclid`, `url`, `rustls`, `headers`)
  are matched to Servo's workspace pins at the rev so Cargo unifies them with
  libservo's own copies.

You still need Servo's **system** build prerequisites once (see Servo's
[building guide](https://book.servo.org/hacking/setting-up-your-environment.html)).
The **first build compiles all of libservo (SpiderMonkey included) from scratch —
expect 30–60 min and several GB.** Incremental builds after that are fast.

```sh
cargo build --release
./target/release/miniservo https://servo.org
```

To bump the engine, change the `rev` in `Cargo.toml` and re-sync
`rust-toolchain.toml` + `.cargo/config.toml` to that rev's values.

## The `rpc-bridge` feature — the host's native transport seam

A proto-driven web UI framework calls an `RpcInvoker.invoke(service, method,
request)`. In a Servo-hosted renderer that becomes `fetch("rpc://Service/Method",
…)`, and this feature serves it from **native Rust** — no CORS, no browser
gRPC-Web:

```sh
cargo build --release --features rpc-bridge
```

With it on, a page can do:

```js
const res = await fetch("rpc://my.Service/Method", { method: "POST", body });
const data = await res.json();   // produced by native Rust, not the network
```

The bundled handler (`src/rpc.rs`) returns canned rows to prove the
page → native → page round-trip; a real host swaps that body for a gRPC call
(`load()` is async). Off by default — miniservo is a generic embedder.

## Using miniservo as a host (e.g. for the meridian UI framework)

- **Now (subprocess):** serve your web app locally and launch `miniservo
  --features rpc-bridge <app-url>`; the app's RPC layer targets `rpc://…`, served
  by the handler above. Owned window + owned transport, no browser.
- **Later (library):** expose `libservo` wiring as a small lib API so a host can
  embed the window in-process. (Not yet — miniservo is a binary today.)

## Provenance

Distilled from a citizen-sh feasibility spike (`docs/spike-miniservo-meridian-backend.md`
in the citizen-sh repo). The embedding API was reconciled against Servo's
canonical `components/servo/examples/winit_minimal.rs`, and a capability probe in
the running window confirmed web components, WebAssembly (with `js_jit`), and the
`rpc:` transport bridge all work.
