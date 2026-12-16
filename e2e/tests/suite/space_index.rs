use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, SPACE_INDEX};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::SPACE_MATRIX;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::sheets::SpaceIndexDto;

const MATRIX_DEV: &str = "!matrix-dev:demo.local";
const PAGE_SIZE: usize = 6;
const MATRIX_CHILDREN: usize = 17;
const PAGES: i32 = 3;

fn access_of<'a>(index: &'a SpaceIndexDto, room_id: &str) -> Option<&'a str> {
    index
        .rows
        .iter()
        .find(|child| child.id == room_id)
        .map(|child| child.access.as_str())
}

#[test]
fn the_space_index_lands_its_pages_slowly_and_a_joined_room_turns_to_open_on_the_echo() -> Outcome {
    let app = App::launch(Demo::new().with(SPACE_INDEX, "slow"))?;
    app.until("the Matrix space in the rail", |view| {
        view.directory
            .spaces
            .iter()
            .any(|space| space.id == SPACE_MATRIX)
            .then_some(())
    })?;
    app.op(Op::SelectSpace {
        space_id: Some(SPACE_MATRIX.to_owned()),
    })?;
    app.op(Op::OpenSpaceIndex)?;
    let first = app.until("the first page", |view| {
        (view.space_index.pages_landed == 1).then(|| view.space_index.clone())
    })?;
    assert_eq!(first.space_name, "Matrix");
    assert!(
        ["partial", "loading-more"].contains(&first.status.as_str()),
        "{}",
        first.status
    );
    assert_eq!(first.rows.len(), PAGE_SIZE);
    let index = app.until("every page", |view| {
        (view.space_index.status == "complete").then(|| view.space_index.clone())
    })?;
    assert_eq!(index.pages_landed, PAGES);
    assert_eq!(index.rows.len(), MATRIX_CHILDREN);
    assert_eq!(access_of(&index, "!matrixhq:demo.local"), Some("open"));
    assert_eq!(access_of(&index, MATRIX_DEV), Some("join"));
    assert_eq!(access_of(&index, "!matrix-e2ee:demo.local"), Some("join"));
    assert_eq!(
        access_of(&index, "!matrix-design:demo.local"),
        Some("knock")
    );
    assert_eq!(
        access_of(&index, "!matrix-core:demo.local"),
        Some("invite-only")
    );

    app.op(Op::JoinSpaceChild {
        room_id: MATRIX_DEV.to_owned(),
    })?;
    app.until("Matrix Dev joining", |view| {
        (access_of(&view.space_index, MATRIX_DEV) == Some("joining")).then_some(())
    })?;
    app.until("Matrix Dev open once sync lists it", |view| {
        (access_of(&view.space_index, MATRIX_DEV) == Some("open")
            && view
                .directory
                .rooms
                .iter()
                .any(|room| room.id == MATRIX_DEV))
        .then_some(())
    })?;
    Ok(())
}
