use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, TIMELINE};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::RUST;

const BELOW_THE_COMPACT_BREAKPOINT: (u32, u32) = (700, 900);
const BACK_TO_THE_ROOM_LIST: &str = "Back to the room list";

#[test]
fn below_the_compact_breakpoint_a_room_fills_the_window_and_back_shows_the_list() -> Outcome {
    let (width, height) = BELOW_THE_COMPACT_BREAKPOINT;
    let app = App::launch(Demo::new().window(width, height).with(TIMELINE, "deep"))?;
    app.select_room(RUST)?;
    app.until_scroll("the view held on the unread anchor", |scroll| {
        (!scroll.is("anchor-held")
            && !scroll.is("settling")
            && scroll.value("anchor-scrolls") >= Some(1))
        .then_some(())
    })?;
    assert!(!app.elements("Sidebar")?.iter().any(Element::shown));
    let composer = app.element("ComposerField")?;
    app.click_element(&composer)?;
    app.until_shown("FocusRing")?;
    app.golden("room")?;

    app.click(BACK_TO_THE_ROOM_LIST)?;
    app.until_shown("RoomRow")?;
    app.golden_of("room-list", "Sidebar")
}
