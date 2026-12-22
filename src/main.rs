#![recursion_limit = "256"]
#![cfg_attr(not(feature = "matrix"), allow(dead_code))]

use std::env;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

#[cfg(feature = "demo")]
use adapters::demo;
use adapters::handoff::{self, Forwarding};
use adapters::image_codecs::{self, svg};
use adapters::room_log::{self, RoomLogs};
#[cfg(feature = "demo")]
use adapters::ui::install_timeline_dump;
use adapters::ui::{Opening, SlintUiAdapter, UiEventOutput, open_external_link};
use adapters::{private_fs, termination};
use app::AppService;
use app::input::CommandSender;
use commands::effects::Effect;
use commands::sync::DirectoryUpdate;
use commands::ui::{
    ComposerActivity, TimelineVisibility, UiCommand, ViewportChanged, WindowAttention,
};
use commands::view::AppViewState;
use composition::Backend;
use config::START_IN_BACKGROUND;
use domain::settings::Settings;
use error::Result;
use ports::handoff::Handoff;
use ports::output::AppOutputPort;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, fmt};

const ASSERT_DEMO_ENV: &str = "U2DM_ASSERT_DEMO";
const DEMO_SCENARIOS_FLAG: &str = "--demo-scenarios";
const LOG_FORMAT_ENV: &str = "U2DM_LOG_FORMAT";
const ACTIVATION_TOKEN_ENV: &str = "XDG_ACTIVATION_TOKEN";
const UI_EVENT_CHANNEL_CAP: usize = 256;
const SHUTDOWN_WAIT: Duration = Duration::from_secs(6);
const SHUTDOWN_BACKSTOP: Duration = Duration::from_secs(1);

mod adapters;
mod app;
mod commands;
mod composition;
mod config;
mod domain;
mod error;
mod locale;
mod ports;
mod util;

fn main() -> ExitCode {
    if let Some(code) = svg::rasterizer_cli() {
        return code;
    }
    let room_logs = init_tracing();
    if let Some(code) = demo_scenarios_cli() {
        return code;
    }
    if demo_was_required_but_missing() {
        return ExitCode::FAILURE;
    }
    set_demo_clock();
    match run(room_logs) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn demo_was_required_but_missing() -> bool {
    if !env::var(ASSERT_DEMO_ENV).is_ok_and(|value| value == "1") {
        return false;
    }
    if cfg!(feature = "demo") {
        return false;
    }
    tracing::error!(
        "{ASSERT_DEMO_ENV}=1 was set, but this binary was built without --features demo; \
         refusing to start against a real account"
    );
    true
}

fn init_tracing() -> Arc<RoomLogs> {
    let room_logs = Arc::new(RoomLogs::new());
    let filter = EnvFilter::from_default_env();
    let subscriber = tracing_subscriber::registry().with(room_log::capture(Arc::clone(&room_logs)));
    let installed = if env::var(LOG_FORMAT_ENV).is_ok_and(|format| format == "json") {
        subscriber
            .with(
                fmt::layer()
                    .json()
                    .with_current_span(false)
                    .with_span_list(false)
                    .with_filter(filter),
            )
            .try_init()
    } else {
        subscriber
            .with(
                fmt::layer()
                    .with_ansi(io::stdout().is_terminal())
                    .with_filter(filter),
            )
            .try_init()
    };
    drop(installed);
    room_logs
}

fn run(room_logs: Arc<RoomLogs>) -> Result<()> {
    let catalog_dir = locale::catalog_dir();
    tracing::debug!(dir = %catalog_dir.display(), "loading translation catalogs");
    slint::init_translations!(catalog_dir);
    let rt = Runtime::new()?;
    let cfg = config::AppConfig::from_env()?;
    let link = launch_link();
    let in_background = link.is_none() && asks_for_background();
    let leaves_it_to_another = if in_background {
        runs_already(&cfg)
    } else {
        hands_over_to_running_instance(&cfg, link.as_deref())
    };
    if leaves_it_to_another {
        return Ok(());
    }
    tracing::info!(data_dir = %cfg.data_dir.display(), cache_dir = %cfg.cache_dir.display(), "starting U2DM");
    rt.block_on(async {
        private_fs::restrict_existing(&cfg.data_dir).await;
        private_fs::restrict_existing(&cfg.cache_dir).await;
        private_fs::restrict_existing(&cfg.config_dir).await;
    });
    image_codecs::install();
    let ui = SlintUiAdapter::compile(&rt)?;

    let (cmd_tx, inbox) = app::input::channel();
    let (ui_tx, ui_rx) = mpsc::channel::<Effect>(UI_EVENT_CHANNEL_CAP);

    let (dir_in_tx, dir_in_rx) = mpsc::unbounded_channel::<DirectoryUpdate>();
    let (scroll_tx, scroll_rx) = watch::channel::<ViewportChanged>(ViewportChanged::initial());
    let (visibility_tx, visibility_rx) = watch::channel(TimelineVisibility::default());
    let (composer_tx, composer_rx) = watch::channel(ComposerActivity::default());
    let (attention_tx, attention_rx) = watch::channel(WindowAttention::default());

    ui.register_callbacks(
        &cmd_tx,
        &scroll_tx,
        &visibility_tx,
        &composer_tx,
        &attention_tx,
    )?;
    size_window_for_demo(&ui);
    configure_demo_audio();

    let enter_guard = rt.enter();
    let backend = Backend::select(&cfg, rt.handle());
    let loaded_settings = load_settings(&backend);
    let opening = opening_of(in_background, &loaded_settings);
    ui.seed_settings(&loaded_settings);
    let (view_out_tx, view_out_rx) =
        watch::channel::<Arc<AppViewState>>(Arc::new(AppViewState::seeded(&loaded_settings)));
    let media_files = Arc::clone(&backend.media_files);
    let browser = Arc::clone(&backend.browser);
    let probe_view_rx = view_out_tx.subscribe();
    let output: Arc<dyn AppOutputPort> = Arc::new(UiEventOutput::new(ui_tx, view_out_tx));
    let output = attach_probe(output, &ui, probe_view_rx, &cmd_tx);

    ui.spawn_event_handler(
        ui_rx,
        view_out_rx,
        backend.media_cache,
        backend.notifier,
        backend.handoff.as_ref(),
        backend.call_video,
    );
    ui.follow_motion(backend.appearance.as_ref());
    ui.follow_tray(backend.tray);
    drop(cmd_tx.send(restore_of(in_background)));
    if let Some(link) = link {
        open_external_link(&cmd_tx, link);
    }
    let mut service = AppService::new(
        backend.auth,
        backend.storage,
        backend.keyring,
        media_files,
        browser,
        room_logs,
        backend.call_media,
        backend.settings,
        backend.background,
        loaded_settings,
        &cmd_tx,
        dir_in_tx,
        output,
    );
    let service_handle = tokio::spawn(async move {
        service
            .run(
                inbox,
                dir_in_rx,
                scroll_rx,
                visibility_rx,
                composer_rx,
                attention_rx,
            )
            .await;
    });

    termination::on_request(ui.quitter());
    let ui_result = ui.run(opening, &attention_tx);
    drop(enter_guard);

    shutdown(rt, &cmd_tx, service_handle);
    ui_result
}

fn launch_link() -> Option<String> {
    env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .find(|arg| !arg.starts_with('-'))
}

fn asks_for_background() -> bool {
    env::args_os().skip(1).any(|arg| arg == START_IN_BACKGROUND)
}

const fn restore_of(in_background: bool) -> UiCommand {
    if in_background {
        UiCommand::RestoreQuietly
    } else {
        UiCommand::RestoreSession
    }
}

const fn opening_of(in_background: bool, settings: &Settings) -> Opening {
    if in_background && settings.background.keep_running {
        Opening::InBackground
    } else {
        Opening::Shown
    }
}

fn load_settings(backend: &Backend) -> Settings {
    let mut settings = backend.settings.load();
    if let Some(starts_at_login) = backend.background.starts_at_login() {
        settings.background.start_at_login = starts_at_login;
    }
    settings
}

fn runs_already(cfg: &config::AppConfig) -> bool {
    let running = Backend::handoff_socket(cfg).is_some_and(|socket| handoff::is_listening(&socket));
    if running {
        tracing::info!("U2DM is already running, so this background start has nothing to do");
    }
    running
}

fn hands_over_to_running_instance(cfg: &config::AppConfig, link: Option<&str>) -> bool {
    let Some(socket) = Backend::handoff_socket(cfg) else {
        return false;
    };
    let handoff = Handoff {
        link: link.map(ToOwned::to_owned),
        token: env::var(ACTIVATION_TOKEN_ENV).ok(),
    };
    match handoff::forward(&socket, &handoff) {
        Forwarding::Delivered => {
            tracing::info!(
                link = link.is_some(),
                "handed over to the U2DM that is already running"
            );
            true
        }
        Forwarding::NoListener => false,
        Forwarding::Failed(reason) => {
            tracing::warn!("could not hand over to the U2DM that is already running: {reason}");
            false
        }
    }
}

fn demo_scenarios_cli() -> Option<ExitCode> {
    env::args_os()
        .any(|arg| arg == DEMO_SCENARIOS_FLAG)
        .then(list_demo_scenarios)
}

#[cfg(feature = "demo")]
fn list_demo_scenarios() -> ExitCode {
    demo::catalog::print()
}

#[cfg(not(feature = "demo"))]
fn list_demo_scenarios() -> ExitCode {
    tracing::error!(
        "{DEMO_SCENARIOS_FLAG} lists the demo scenarios, but this binary was built without \
         --features demo; refusing to start against a real account"
    );
    ExitCode::FAILURE
}

#[cfg(feature = "demo")]
fn set_demo_clock() {
    demo::clock::set_from_env();
}

#[cfg(not(feature = "demo"))]
fn set_demo_clock() {}

#[cfg(feature = "demo")]
fn size_window_for_demo(ui: &SlintUiAdapter) {
    demo::size_window_for_screenshots(ui);
}

#[cfg(not(feature = "demo"))]
fn size_window_for_demo(_ui: &SlintUiAdapter) {}

#[cfg(feature = "demo")]
fn configure_demo_audio() {
    demo::configure_audio();
}

#[cfg(not(feature = "demo"))]
fn configure_demo_audio() {}

#[cfg(feature = "demo")]
fn attach_probe(
    output: Arc<dyn AppOutputPort>,
    ui: &SlintUiAdapter,
    view_rx: watch::Receiver<Arc<AppViewState>>,
    cmd_tx: &CommandSender,
) -> Arc<dyn AppOutputPort> {
    let (output, probe) = demo::probe::wrap_output(output);
    if let Some(probe) = probe {
        install_timeline_dump(ui);
        demo::frames::paint_frames(ui);
        ui.enable_probe_introspection();
        demo::probe::spawn(probe, view_rx, cmd_tx.clone());
    }
    output
}

#[cfg(not(feature = "demo"))]
fn attach_probe(
    output: Arc<dyn AppOutputPort>,
    _ui: &SlintUiAdapter,
    _view_rx: watch::Receiver<Arc<AppViewState>>,
    _cmd_tx: &CommandSender,
) -> Arc<dyn AppOutputPort> {
    output
}

fn shutdown(rt: Runtime, cmd_tx: &CommandSender, service_handle: JoinHandle<()>) {
    drop(cmd_tx.send(UiCommand::Quit));
    match rt.block_on(async { timeout(SHUTDOWN_WAIT, service_handle).await }) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::error!("the service task ended abnormally: {e}"),
        Err(_) => {
            tracing::warn!("service cleanup did not finish before deadline; forcing shutdown");
        }
    }
    rt.shutdown_timeout(SHUTDOWN_BACKSTOP);
}
