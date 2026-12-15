# AD-4034 Keep the Snapshot size diagnostic in Dart

Snapshot owns the file size limit and the reason for refusing a file.
Dart Discovery used the reason only as a flag. It read the limit again
and wrote another message without the path.

Use the message from `Snapshot::size_gap` for the Dart `SnapshotError`.
Keep the path and omit the unread file from the source list as in AD-365.
