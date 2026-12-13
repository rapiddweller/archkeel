---
name: explain-flow
description: Use when someone asks for a checked ArchKeel Studio story or wants to follow a data path across functions, modules and external systems.
---

# Explain a flow

1. Check `session_info()` for the worktree and available tools. Use a live scan to create a story.
2. Use `search` and outgoing `relations` of kind `call`. Start at the entry function. Follow one path.
3. Call `story_template(id, title, functions)` with qualified names in order. Repeat names for revisits.
4. Add short step titles and notes about the data. Use a separate story for each alternative branch.
5. For a return, set `transition` to `return`. Use `process_request` or `process_response` at process boundaries.
6. Mark an inferred link with `claim: true`. The first step has no incoming link.
7. For an external system, add a step field such as `"external":[{"system":"postgresql","direction":"reads"}]`.
   Use `reads`, `writes`, `reads_writes` or `touches`. Treat each external entry as an author claim.
8. Send the revised template to `story_save(spec)`. Keep both digests. If they change, check the path again.
9. Inspect the returned steps and calls. Report the story ID and any gaps. Open **Scenarios → Full path** in Studio.

A resolved call shows a static relation. It cannot prove runtime order, data values or a database operation.
Never supply a lane, evidence or a verdict. For an existing story, use `stories()` and `story_read(id)`.
