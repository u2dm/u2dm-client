use std::cell::RefCell;
use std::sync::Arc;

use slint::ComponentHandle;

use super::notices::button_label;
use super::props::{BoolProp, StringProp, UiProps};
use crate::commands::view::{KeyringReminder, KeyringView};
use crate::domain::push::NoticeButton;
use crate::ports::notifier::{
    DesktopNotice, LabelledButton, NoticeCategory, NoticeKey, NotifierPort,
};

thread_local! {
    static NOTIFIER: RefCell<Option<Arc<dyn NotifierPort>>> = const { RefCell::new(None) };
    static SHOWN: RefCell<Option<DesktopNotice>> = const { RefCell::new(None) };
}

pub fn install_notifier(notifier: &Arc<dyn NotifierPort>) {
    NOTIFIER.set(Some(Arc::clone(notifier)));
}

pub fn remind_of_keyring(w: &(impl ComponentHandle + UiProps), keyring: &KeyringView) {
    show_only(asks_for_notice(w, keyring).then(|| compose(w, keyring)));
}

pub fn dismiss_reminder() {
    show_only(None);
    NOTIFIER.take();
}

fn asks_for_notice(w: &(impl ComponentHandle + UiProps), keyring: &KeyringView) -> bool {
    keyring.reminder == KeyringReminder::IconAndNotice
        && !w.window().is_visible()
        && w.get_bool(BoolProp::SettingsDesktopNotifications)
}

fn show_only(wanted: Option<DesktopNotice>) {
    if SHOWN.with_borrow(|shown| *shown == wanted) {
        return;
    }
    NOTIFIER.with_borrow(|notifier| {
        if let Some(notifier) = notifier {
            match &wanted {
                Some(notice) => notifier.show(notice.clone()),
                None => notifier.withdraw(&NoticeKey::Keyring),
            }
        }
    });
    SHOWN.set(wanted);
}

fn compose(w: &impl UiProps, keyring: &KeyringView) -> DesktopNotice {
    let words = |prop| w.get_string(prop).to_string();
    let button = NoticeButton::OpenKeyring;
    DesktopNotice {
        key: NoticeKey::Keyring,
        summary: words(StringProp::KeyringReminderTitle),
        body: words(StringProp::KeyringReminderBody),
        open_label: words(StringProp::NotificationOpenLabel),
        buttons: keyring
            .can_be_asked()
            .then(|| LabelledButton {
                button,
                label: words(button_label(button)),
            })
            .into_iter()
            .collect(),
        reply: None,
        category: NoticeCategory::General,
        sound: false,
    }
}
