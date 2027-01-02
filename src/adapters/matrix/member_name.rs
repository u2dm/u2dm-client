use matrix_sdk::Room;
use matrix_sdk::deserialized_responses::DisplayName;
use matrix_sdk::room::RoomMember;
use matrix_sdk::ruma::UserId;
use matrix_sdk::ruma::events::room::member::MembershipState;

use crate::domain::member_name::{MemberName, NamedUser};

pub(super) async fn named_member(room: &Room, user_id: &UserId) -> NamedUser {
    named_member_with_avatar(room, user_id).await.0
}

pub(super) async fn named_member_with_avatar(
    room: &Room,
    user_id: &UserId,
) -> (NamedUser, Option<String>) {
    let (name, avatar_mxc) = match room.get_member_no_sync(user_id).await {
        Ok(Some(member)) => (
            member_name(room, &member).await,
            member.avatar_url().map(ToString::to_string),
        ),
        Ok(None) => (MemberName::Unset, None),
        Err(e) => {
            tracing::debug!(%user_id, "could not read the member's name: {e}");
            (MemberName::Unset, None)
        }
    };
    (NamedUser::new(user_id.as_str(), name), avatar_mxc)
}

pub(super) async fn member_name(room: &Room, member: &RoomMember) -> MemberName {
    let Some(name) = member.display_name() else {
        return MemberName::Unset;
    };
    let ambiguous = if counts_for_ambiguity(member.membership()) {
        member.name_ambiguous()
    } else {
        used_by_another_member(room, member.user_id(), name).await
    };
    MemberName::new(Some(name), ambiguous)
}

fn counts_for_ambiguity(membership: &MembershipState) -> bool {
    matches!(
        membership,
        MembershipState::Join | MembershipState::Invite | MembershipState::Knock
    )
}

pub(super) async fn member_names(
    room: &Room,
    users: &[(&UserId, Option<&str>)],
) -> Vec<MemberName> {
    let named: Vec<DisplayName> = users
        .iter()
        .filter_map(|(_, name)| name.map(DisplayName::new))
        .collect();
    let client = room.client();
    let holders = client
        .state_store()
        .get_users_with_display_names(room.room_id(), &named)
        .await
        .inspect_err(|error| {
            tracing::debug!(%error, "could not read who else uses the display names");
        })
        .ok();
    let shared = |user: &UserId, name: &str| {
        let name = DisplayName::new(name);
        name.is_inherently_ambiguous()
            || named.iter().filter(|other| **other == name).count() > 1
            || holders.as_ref().is_none_or(|holders| {
                holders
                    .get(&name)
                    .is_some_and(|holders| holders.iter().any(|holder| holder != user))
            })
    };
    users
        .iter()
        .map(|(user, name)| MemberName::new(*name, name.is_some_and(|name| shared(user, name))))
        .collect()
}

async fn used_by_another_member(room: &Room, user_id: &UserId, name: &str) -> bool {
    let name = DisplayName::new(name);
    if name.is_inherently_ambiguous() {
        return true;
    }
    let client = room.client();
    match client
        .state_store()
        .get_users_with_display_name(room.room_id(), &name)
        .await
    {
        Ok(users) => users.iter().any(|user| user != user_id),
        Err(error) => {
            tracing::debug!(%error, %user_id, "could not read who else uses a display name");
            true
        }
    }
}
