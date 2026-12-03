# AD-2650 Studio shows published call facts in checked stories

**Decision.** Studio reads the `calls` already returned with each checked story step.
It shows each original call ID, relation ID, provenance, evidence class, binding import ID,
candidate count and truncation flag when the field is present. A source location links to
the existing source inspector. An absent checked call relation stays unavailable; Studio
does not infer one from the story text or the step status.

**Reason.** The Frame, SQLite snapshot, MCP story tool and HTTP story route already retain
the checked call relation. Studio previously showed only the step source locations and
hid the relation that established the step.

**Rejected.** A second call lookup or a new display model duplicates the published fact.
Treating a missing call as zero recorded calls claims more than the saved evidence proves.

**Limit.** Source inspection still requires an unchanged indexed file. A missing or changed
file cannot turn a call relation into a verified step.

**Checks.** `tests/test_explorer_call_projection.py` checks the real Frame-to-adapter path.
`tests/test_explorer_story_calls_browser.py` checks the Studio playback, source link,
partial relation and absent relation.
