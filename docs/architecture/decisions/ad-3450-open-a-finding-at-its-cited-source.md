# AD-3450: Open a finding at its cited source

**Status.** Proposed with the change.

**Decision.** Opening a finding expands the existing Verification drawer and loads the source reference of its first location when published. The cited line is visible and marked. A person can open each other location separately. Closing and reopening a finding returns to the cited line. A missing reference stays unknown; Studio does not infer a path or choose another location.

**Reason.** A finding and its evidence need to be readable together without manual drawer resizing. A different finding or a later source page must not change the cited line.

**Alternatives.** A separate source panel duplicates the existing viewer. Guessing a reference would invent evidence. Using a later location's reference for the first location would misattribute published evidence. Keeping the small drawer forces repeated manual resizing.

**Limit.** The source reader checks the saved reference against the file. A changed or unavailable source is unknown. The change does not add evidence or decide a verdict.

**Checks.** `tests/test_verification_finding_source_browser.py` covers keyboard and pointer access, duplicate findings, multiple locations, absent references, paging, changed source, and restoration of the map context. Existing Verification and stale-source browser checks cover the surrounding paths.
