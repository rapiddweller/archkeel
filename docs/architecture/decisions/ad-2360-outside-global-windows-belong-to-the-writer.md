# AD-2360: Outside global windows belong to the writer

Status: accepted. Decided by the owner, 2026-12-01.

An outside write can change the runtime value of a script global. The collector reports
one window per writer file and global, not one window per reader. The written reader
remains a door. The window cites the outside writer.

The former reader windows repeat the same runtime effect. They also hide other writer
files when the collector reports only the first matching write.

The old Studio approvals use pattern `STUDIO-PAGE-GLOBALS` and premise
`P-STUDIO-PAGE-GLOBALS`. Their migration to writer windows needs the owner rule:
an approval transfers only when every old reader of the global was approved.
The other writer windows need an owner decision.

The collector tests cover two readers of one writer, two writers of one global, and
an unpatched global. The tests do not prove which outside files execute.
