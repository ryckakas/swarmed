import { ChatIcon, GroupRowIcon, RepositoryIcon, type RowKind } from "../components/TreeParts";

const ICONS = {
    chat: <ChatIcon />,
    group: <GroupRowIcon />,
    repository: <RepositoryIcon />,
};

/** What stands before the name of a repository, a group or the chats. */
export function PlaceIcon({ kind }: { kind: RowKind }) {
    return ICONS[kind];
}
