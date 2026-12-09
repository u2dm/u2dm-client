use std::collections::HashSet;

use crate::domain::message::TimelineMessage;
use crate::domain::timeline::TimelinePatch;

pub(super) fn changes_between(
    mut shown: Vec<TimelineMessage>,
    now: &[&TimelineMessage],
) -> Vec<TimelinePatch> {
    let kept: HashSet<&str> = now.iter().map(|row| row.unique_id.as_str()).collect();
    let mut patches = Vec::new();
    for index in (0..shown.len()).rev() {
        let is_kept = shown
            .get(index)
            .is_some_and(|row| kept.contains(row.unique_id.as_str()));
        if !is_kept {
            shown.remove(index);
            patches.push(TimelinePatch::Remove { index });
        }
    }
    for (index, row) in now.iter().copied().enumerate() {
        let from_here = shown.get(index..).unwrap_or_default();
        if from_here.is_empty() {
            let added = now.iter().copied().skip(index).cloned().collect();
            patches.push(TimelinePatch::Append(added));
            break;
        }
        let place = from_here
            .iter()
            .position(|earlier| earlier.unique_id == row.unique_id);
        if place == Some(0) {
            if from_here.first() != Some(row) {
                patches.push(TimelinePatch::Set {
                    index,
                    message: row.clone(),
                });
            }
            continue;
        }
        if let Some(further) = place {
            shown.remove(index + further);
            patches.push(TimelinePatch::Remove {
                index: index + further,
            });
        }
        shown.insert(index, row.clone());
        patches.push(TimelinePatch::Insert {
            index,
            message: row.clone(),
        });
    }
    patches
}
