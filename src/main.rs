//! miniservo — a minimal `libservo` embedder: a chrome-less window with **one**
//! `WebView`, no servoshell (no tabs/toolbar). The "fully ours" web window — an
//! engine you own and can fork.
//!
//! Reconciled against Servo's canonical `components/servo/examples/winit_minimal.rs`
//! at the pinned rev. The three things that pin the embedding API:
//!   * the `WebView` builder takes the rendering context as the **2nd ctor arg**
//!     (`WebViewBuilder::new(&servo, rendering_context)`), not a builder method;
//!   * `RedrawRequested` does `webview.paint()` **then** `rendering_context.present()`;
//!   * an `EventLoopWaker` drives `spin_event_loop`, so async page loads advance.
//!
//! Build needs Servo's build env (see `.cargo/config.toml` + `rust-toolchain.toml`)
//! because libservo is consumed as a git dependency. See the README.

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use euclid::Scale;
use servo::{
    EventLoopWaker, RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder,
    WebViewDelegate, WindowRenderingContext,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

#[cfg(feature = "rpc-bridge")]
mod rpc;

/// `AppState` is its own `WebViewDelegate`: the only thing a bare WebView needs
/// is to repaint the window when Servo has produced a new frame.
struct AppState {
    window: Window,
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    webviews: RefCell<Vec<WebView>>,
}

impl WebViewDelegate for AppState {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.window.request_redraw();
    }
}

enum App {
    Initial { waker: Waker, url: Url },
    Running(Rc<AppState>),
}

impl ApplicationHandler<WakerEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let App::Initial { waker, url } = self {
            let display_handle = event_loop.display_handle().expect("display handle");
            let window = event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("miniservo")
                        .with_inner_size(PhysicalSize::new(1000u32, 700u32)),
                )
                .expect("create winit Window");
            let window_handle = window.window_handle().expect("window handle");

            // Servo renders directly into this window's surface.
            let rendering_context = Rc::new(
                WindowRenderingContext::new(display_handle, window_handle, window.inner_size())
                    .expect("WindowRenderingContext"),
            );
            let _ = rendering_context.make_current();

            // A plain embedder; the `rpc-bridge` feature adds the host's native
            // rpc: transport seam (see src/rpc.rs).
            let builder = ServoBuilder::default().event_loop_waker(Box::new(waker.clone()));
            #[cfg(feature = "rpc-bridge")]
            let builder = builder.protocol_registry(rpc::registry());
            let servo = builder.build();
            servo.setup_logging();

            let app_state = Rc::new(AppState {
                window,
                servo,
                rendering_context,
                webviews: Default::default(),
            });

            // One WebView, no chrome. `AppState` is the delegate.
            let webview =
                WebViewBuilder::new(&app_state.servo, app_state.rendering_context.clone())
                    .url(url.clone())
                    .hidpi_scale_factor(Scale::new(app_state.window.scale_factor() as f32))
                    .delegate(app_state.clone())
                    .build();
            webview.focus();

            app_state.webviews.borrow_mut().push(webview);
            *self = App::Running(app_state);
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: WakerEvent) {
        if let App::Running(state) = self {
            state.servo.spin_event_loop();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let App::Running(state) = self {
            state.servo.spin_event_loop();
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let App::Running(state) = self {
                    if let Some(webview) = state.webviews.borrow().last() {
                        webview.paint();
                    }
                    state.rendering_context.present();
                }
            },
            WindowEvent::Resized(size) => {
                if let App::Running(state) = self {
                    if let Some(webview) = state.webviews.borrow().last() {
                        webview.resize(size);
                    }
                }
            },
            _ => {},
        }
    }
}

#[derive(Clone)]
struct Waker(EventLoopProxy<WakerEvent>);
#[derive(Debug)]
struct WakerEvent;

impl Waker {
    fn new(event_loop: &EventLoop<WakerEvent>) -> Self {
        Self(event_loop.create_proxy())
    }
}

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        if let Err(error) = self.0.send_event(WakerEvent) {
            eprintln!("miniservo: failed to wake event loop: {error}");
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("install rustls crypto provider");

    let url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "https://servo.org".to_string());
    let url = Url::parse(&url).expect("valid URL");

    let event_loop = EventLoop::with_user_event().build()?;
    let mut app = App::Initial {
        waker: Waker::new(&event_loop),
        url,
    };
    Ok(event_loop.run_app(&mut app)?)
}
