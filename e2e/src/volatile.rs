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

const CALENDAR_WORDS: &[&str] = &[
    "mon",
    "tue",
    "wed",
    "thu",
    "fri",
    "sat",
    "sun",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
    "january",
    "february",
    "march",
    "april",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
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
    has_clock_time(text) || has_numeric_date(text) || has_calendar_word(text)
}

fn has_clock_time(text: &str) -> bool {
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

fn has_numeric_date(text: &str) -> bool {
    digit_runs(text).windows(3).any(|triple| match triple {
        [first, second, third] => {
            let separator = text.get(first.end()..second.start);
            matches!(separator, Some("/" | "." | "-"))
                && second.start == first.end() + 1
                && third.start == second.end() + 1
                && text.get(second.end()..third.start) == separator
        }
        _ => false,
    })
}

fn has_calendar_word(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| {
        let word = word.to_lowercase();
        CALENDAR_WORDS.contains(&word.as_str())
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
