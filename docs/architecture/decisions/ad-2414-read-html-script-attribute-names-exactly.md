# AD-2414: Read HTML script attribute names exactly

Status: accepted. Decided by the owner, 2026-12-02.

The outside-script scan reads each HTML attribute name and value separately.
Only `src` makes a script external. Only `type` states its script type.
Text in another attribute name or value cannot change those decisions.

Substring matching can hide an inline global write in `<script data-src="x">`.
We reject that matching method. The scanner also keeps `>` inside a quoted value.
The collector and CLI tests cover inline writes with `data-src` and `data-type`.
