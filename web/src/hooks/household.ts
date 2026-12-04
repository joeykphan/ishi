import { useMe, useUsers } from "../api/queries";
import type { Me, UserId } from "../api/generated";

export function useHousehold(): {
  me: Me | undefined;
  spouse: Me | undefined;
  members: Me[];
  nameOf: (id: UserId) => string;
} {
  const me = useMe().data;
  const members = useUsers().data ?? (me ? [me] : []);
  const spouse = members.find((u) => u.id !== me?.id);
  return {
    me,
    spouse,
    members,
    nameOf: (id) => (id === me?.id ? "You" : (members.find((u) => u.id === id)?.name ?? "Unknown")),
  };
}
