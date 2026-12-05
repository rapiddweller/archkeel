# AD-2360: One window for each global that code outside the scan provides

Status: superseded by [AD-2390](ad-2390-language-support-in-5-0.md). Decided by the owner, 2026-12-01.

Code outside the scan roots can write a script global. A scanned file that reads this global
then runs a value that the scan cannot see. This is a window.

Rule: the collector reports one window for each global name that outside code provides.
The kind is `typescript_outside_global`. The window cites every outside writer that the
collector found. If no writer is known, the cause names only "outside the scan roots".
The scanned readers are evidence only. They stay doors.

An approval in `declarations.window_approvals` binds the global name and the kind. It does
not follow a renamed global or another kind. An edited entry does not match its digest and
does not close the window.

The scan reads no Node launch. `tools/studio_ui.py` is outside the scan roots. The collector
no longer reads repository preload configuration (`preloads*.rs`, the preload part of
`package_closure.rs`). This replaces the premise of #2420 and the work for AD-2060.

## Studio migration

The old pattern `STUDIO-PAGE-GLOBALS` (premise `P-STUDIO-PAGE-GLOBALS`) approved 159 reader
windows. It is removed. Only the owner approves a window, and the old approval came from an
agent. So the contract holds no approval for Studio now. All 30 globals are open windows.
Each has a proposed rationale in the report of the change. For 26 globals every old reader
window was approved. For `document`, `location`, `ArchkeelReportLayout` and
`ArchkeelReportPlacement` at least one was open. The owner approves or rejects each one.

## Not done yet

- The browser pattern code (`native/model/src/window_patterns.rs`, `PlatformGlobalRead`) stays.
  The deletion of reader-side script resolution removes its last producer.
- The tests cover two readers of one global, one global with two writers, and an unpatched
  global. They do not prove which outside file the page loads.
