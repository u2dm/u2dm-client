use std::sync::Arc;

use ksni::menu::StandardItem;
use ksni::{Category, Handle, Icon, MenuItem, Status, ToolTip, Tray, TrayMethods};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use tokio::sync::mpsc;

use crate::config::{APP_ID, APP_NAME};
use crate::ports::tray::{TrayAction, TrayActivation, TrayLook, TrayPort, TraySink, TrayStatus};

const LOGO: &[u8] = include_bytes!("../../../assets/logo-app.svg");
const PIXMAP_EDGES: [u16; 6] = [16, 22, 24, 32, 48, 64];
const QUIT_ICON: &str = "application-exit";

enum Request {
    Show(TrayLook),
    Hide,
    Follow(TraySink),
}

pub(super) struct SniTray {
    requests: mpsc::UnboundedSender<Request>,
}

impl SniTray {
    pub(super) fn new() -> Self {
        let (requests, requests_rx) = mpsc::unbounded_channel();
        tokio::spawn(serve(requests_rx));
        Self { requests }
    }

    fn ask(&self, request: Request) {
        if self.requests.send(request).is_err() {
            tracing::debug!("the tray icon worker is gone");
        }
    }
}

impl TrayPort for SniTray {
    fn on_activation(&self, sink: TraySink) {
        self.ask(Request::Follow(sink));
    }

    fn show(&self, look: TrayLook) {
        self.ask(Request::Show(look));
    }

    fn hide(&self) {
        self.ask(Request::Hide);
    }
}

struct StatusIcon {
    look: TrayLook,
    sink: Option<TraySink>,
    pixmaps: Arc<[Icon]>,
}

impl StatusIcon {
    fn ask(&self, action: TrayAction) {
        let token = ksni::current_xdg_activation_token();
        tracing::debug!(?action, token = token.is_some(), "the tray icon was used");
        if let Some(sink) = &self.sink {
            sink(TrayActivation { action, token });
        }
    }
}

impl Tray for StatusIcon {
    fn id(&self) -> String {
        APP_ID.to_owned()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.ask(TrayAction::Open);
    }

    fn category(&self) -> Category {
        Category::Communications
    }

    fn title(&self) -> String {
        APP_NAME.to_owned()
    }

    fn status(&self) -> Status {
        match self.look.status {
            TrayStatus::Active => Status::Active,
            TrayStatus::NeedsAttention => Status::NeedsAttention,
        }
    }

    fn icon_name(&self) -> String {
        APP_ID.to_owned()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.pixmaps.to_vec()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: self.look.tooltip.clone(),
            ..ToolTip::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: without_mnemonics(&self.look.open_label),
                activate: Box::new(|icon: &mut Self| icon.ask(TrayAction::Open)),
                ..StandardItem::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: without_mnemonics(&self.look.quit_label),
                icon_name: QUIT_ICON.to_owned(),
                activate: Box::new(|icon: &mut Self| icon.ask(TrayAction::Quit)),
                ..StandardItem::default()
            }
            .into(),
        ]
    }
}

fn without_mnemonics(label: &str) -> String {
    label.replace('_', "__")
}

async fn serve(mut requests: mpsc::UnboundedReceiver<Request>) {
    let mut sink = None;
    let mut pixmaps = None;
    let mut shown: Option<Handle<StatusIcon>> = None;
    while let Some(request) = requests.recv().await {
        match request {
            Request::Follow(follower) => sink = Some(follower),
            Request::Show(look) => {
                let pixmaps = pixmaps.get_or_insert_with(drawn_logo);
                shown = put_up(shown.take(), look, sink.clone(), Arc::clone(pixmaps)).await;
            }
            Request::Hide => {
                if let Some(icon) = shown.take() {
                    icon.shutdown().await;
                    tracing::debug!("the tray icon is gone");
                }
            }
        }
    }
}

async fn put_up(
    shown: Option<Handle<StatusIcon>>,
    look: TrayLook,
    sink: Option<TraySink>,
    pixmaps: Arc<[Icon]>,
) -> Option<Handle<StatusIcon>> {
    if let Some(icon) = shown {
        let updated = icon.update(|shown| shown.look = look.clone()).await;
        if updated.is_some() {
            return Some(icon);
        }
    }
    let icon = StatusIcon {
        look,
        sink,
        pixmaps,
    };
    match icon.assume_sni_available(true).spawn().await {
        Ok(icon) => {
            tracing::debug!("the tray icon is up");
            Some(icon)
        }
        Err(e) => {
            tracing::warn!("no tray icon: {e}");
            None
        }
    }
}

fn drawn_logo() -> Arc<[Icon]> {
    match Tree::from_data(LOGO, &Options::default()) {
        Ok(logo) => PIXMAP_EDGES
            .iter()
            .filter_map(|&edge| drawn_at(&logo, edge))
            .collect(),
        Err(e) => {
            tracing::warn!("the tray icon has no picture of its own: {e}");
            Arc::from([])
        }
    }
}

fn drawn_at(logo: &Tree, edge: u16) -> Option<Icon> {
    let mut canvas = Pixmap::new(u32::from(edge), u32::from(edge))?;
    let natural = logo.size();
    let side = f32::from(edge);
    let scale = Transform::from_scale(side / natural.width(), side / natural.height());
    resvg::render(logo, scale, &mut canvas.as_mut());
    Some(Icon {
        width: i32::from(edge),
        height: i32::from(edge),
        data: argb(&canvas.take_demultiplied()),
    })
}

fn argb(rgba: &[u8]) -> Vec<u8> {
    let (pixels, _) = rgba.as_chunks::<4>();
    pixels
        .iter()
        .flat_map(|&[red, green, blue, alpha]| [alpha, red, green, blue])
        .collect()
}
