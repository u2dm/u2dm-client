use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, NAMES, TYPING};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{DESIGN, JORDAN, LINUX, NADIA, PRIYA, RUST, SARAH, VERA};
use u2dm_e2e::lookup::plain;
use u2dm_probe::view::ViewDto;

const IMPOSTOR: &str = "@kai:impostor.example";

type Typists = Vec<(String, String)>;

fn typists(view: &ViewDto, room_id: &str) -> Option<Typists> {
    (view.typing.room_id.as_deref() == Some(room_id)).then(|| {
        view.typing
            .typists
            .iter()
            .map(|typist| (typist.user_id.clone(), plain(&typist.shown)))
            .collect()
    })
}

fn typing_in(app: &App, room_id: &str) -> Result<Typists, Failure> {
    app.until(&format!("someone typing in {room_id}"), |view| {
        typists(view, room_id).filter(|typing| !typing.is_empty())
    })
}

fn named(people: &[(&str, &str)]) -> Typists {
    people
        .iter()
        .map(|(user_id, name)| ((*user_id).to_owned(), (*name).to_owned()))
        .collect()
}

#[test]
fn the_two_newest_senders_type_and_the_next_room_shows_nobody_until_its_own_start() -> Outcome {
    let app = App::launch(Demo::new().with(TYPING, "two").window(900, 760).pace(1.0))?;
    app.select_room(RUST)?;
    let opened = app.until("Rust's typing line", |view| typists(view, RUST))?;
    assert_eq!(opened, Typists::new());
    assert_eq!(
        typing_in(&app, RUST)?,
        named(&[(SARAH, "Sarah Chen"), (PRIYA, "Priya")])
    );
    app.until_labelled("\u{2068}Sarah Chen\u{2069} and \u{2068}Priya\u{2069} are typing...")?;

    app.select_room(DESIGN)?;
    let switched = app.until("Design's typing line", |view| typists(view, DESIGN))?;
    assert_eq!(switched, Typists::new());
    assert_eq!(
        typing_in(&app, DESIGN)?,
        named(&[(JORDAN, "Jordan"), (NADIA, "Nadia")])
    );
    app.until_labelled("\u{2068}Jordan\u{2069} and \u{2068}Nadia\u{2069} are typing...")?;
    Ok(())
}

#[test]
fn a_typist_whose_name_clashes_is_named_with_their_user_id() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(TYPING, "two")
            .with(NAMES, "clash")
            .window(900, 760),
    )?;
    app.select_room(LINUX)?;
    assert_eq!(
        typing_in(&app, LINUX)?,
        named(&[(VERA, "Vera 🏳️‍⚧️"), (IMPOSTOR, "Kai (@kai:impostor.example)")])
    );
    app.until_labelled(
        "\u{2068}Vera 🏳️‍⚧️\u{2069} and \u{2068}\u{2068}Kai\u{2069} (@kai:impostor.example)\u{2069} are typing...",
    )?;
    Ok(())
}
