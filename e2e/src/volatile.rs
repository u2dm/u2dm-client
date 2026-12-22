use crate::element::Element;

pub(crate) const TEXT: &str = "Text";
pub(crate) const TYPES: &[&str] = &["Spinner", "DotPulse", "DatePill", "MicrophoneMeter"];
pub(crate) const TEXT_INPUT: &str = "TextInput";
pub(crate) const IMAGE: &str = "Image";
const IDS: &[&str] = &[
    "CallTileView::video",
    "CallTileView::zoomed-video",
    "CameraPreview::video",
];

pub(crate) fn changes_by_itself(element: &Element) -> bool {
    if TYPES.iter().any(|kind| element.is(kind)) {
        return true;
    }
    if element.ids.iter().any(|id| IDS.contains(&id.as_str())) {
        return true;
    }
    if element.is(TEXT_INPUT) {
        return !element.read_only;
    }
    element.is_plain(TEXT) && element.label.as_deref().is_some_and(tells_the_time)
}

pub(crate) fn tells_the_time(text: &str) -> bool {
    digit_runs(text).windows(2).any(|pair| match pair {
        [hours, minutes] => {
            hours.len <= 2
                && minutes.len == 2
                && minutes.start == hours.end() + 1
                && text.get(hours.end()..minutes.start) == Some(":")
        }
        _ => false,
    })
}

#[derive(Clone, Copy)]
struct Run {
    start: usize,
    len: usize,
}

impl Run {
    const fn end(self) -> usize {
        self.start + self.len
    }
}

fn digit_runs(text: &str) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut current: Option<Run> = None;
    for (at, c) in text.char_indices() {
        match (c.is_ascii_digit(), current.as_mut()) {
            (true, Some(run)) => run.len += 1,
            (true, None) => current = Some(Run { start: at, len: 1 }),
            (false, Some(_)) => runs.extend(current.take()),
            (false, None) => {}
        }
    }
    runs.extend(current);
    runs
}
