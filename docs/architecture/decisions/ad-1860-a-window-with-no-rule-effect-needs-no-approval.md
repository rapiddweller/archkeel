# AD-1860: A window with no rule effect needs no approval

Status: superseded by [AD-2260](ad-2260-doors-and-windows-the-one-model.md).
A rule's read scope does not approve a window or clear missing evidence.

## Former decision

Keep a bounded execution window in `WINDOWS-ACCEPTED` when it cannot change a rule. Record the
proof for each reading rule in `no_effect`. Keep the original ID, cause and evidence. A window in
this state does not enter the open count or need approval. Recompute the proof on each scan.

- `complete_requires`: The modules share an owner, or the provider publishes the implementation
  and a matching `through` port covers it. A bare `requires` entry does not give this proof.
  Use the exact symbol identity for a symbol port. A module-only gap gives no symbol proof.
- `interface_boundary`: Pure execution adds no written name. A written violation still fails.
- `unused_public`: Every selected public item that the window can reach has a written user.
  A premise does not prove a written user. An unread route or inventory can keep the window open.
- Cycle rules: No return path in the graph can close a cycle in the rule's scope. Include other
  possible pair edges in the graph. An unbounded window that can affect the cycle also keeps it open.

Keep the window open if any reading rule can change. Other rule kinds keep their existing
conservative reading. A second implementation outside the port keeps its window open. A missing
input still holds each rule that needs it. A proved violation still wins.

## Alternatives

Do not use a component pair as a port. It cannot distinguish a target inside the port from one
outside it. Do not add an approval entry: the result uses facts and can reopen on its own.

## Checks

The Rust fixture runs the code and checks the port, a second target, and two public items.
It removes the port and checks that the same ID reopens. A written interface violation still fails.
The model test checks a return path that exists only through another execution window.
