# AD-3626 Show the evidence for each story link

**Decision.** Extend AD-291 and AD-2650. Chat and MCP build the same view spec.
The MCP template binds the snapshot and preserves the order of the functions.
Only the existing save path writes a new story. A target has no source evidence.
Target and pinned sessions do not offer story creation.

Studio uses one CSS grid for playback and the full path. Each module has one lane.
Each service card shares the row of its step. A service ID can name a project service.
A solid call line needs a resolved call with a source site. A dashed line marks an
interpretation. A dotted line marks missing evidence. The inspector retains the original facts.

**Reason.** The previous board hid every service claim and drew resolved calls as uncertain.
It connected only one external system per step.

**Rejected.** A second story format would duplicate validation. A graph layout engine could
reorder steps and would still need the rows and evidence from Studio.
CSS grid supplies the alignment. SVG connects the measured positions without a new dependency.

**Limit.** The author selects the sequence. External entries from the story file remain claims.
A static call cannot prove runtime order or data values.

**Checks.** See `test_mcp_transport_workflow.py`, `test_explorer_stories.py`,
`test_explorer_story_calls_browser.py` and `test_explorer_storyboard_browser.py`.
