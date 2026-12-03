# AD-2460: Bound TypeScript outside scripts by page loads

Status: accepted. Decided by the owner, 2026-12-02. Supersedes the outside-script section of AD-2390.

An HTML page in the scan roots is an application entry. Its written script references and imports
state its load graph. An outside script is a window when a page loads it and it writes a global.
An unresolved entry or load is a coverage gap, not evidence that the file is absent.

The premise `static_pages_served_from_their_directory` covers all HTML pages in the scan roots.
Under it, a relative page URL names a file relative to the page directory. A page served in another
way makes the premise false. The approver must check how the pages are served.

Premise approval is a process check. The tool does not verify who approved a premise. The frame
names the premise when a passing rule relies on it. ArchKeel's own contracts declare this premise
only after an owner decision.

The collector does not infer a page from a filename or a build output directory. Generated output
is a separate input unless existing evidence proves that it adds no architecture facts.
An unrelated repository file does not create a window merely because it writes a global.

The worker sends the written load and its file candidate or a gap. Each contract reads the same
facts and decides whether to use its static serving premise. The collector does not walk outside
the scan roots to look for scripts. It reads a file outside the scan roots only when it follows a
load from a scanned page, or when the TypeScript resolver reaches that file independently.

A writer fact names the script window and lists the distinct global names that the script writes.
The same write reader recognizes a reflective mutation of a written prototype, such as
`Object.defineProperty(EventTarget.prototype, ...)`. A prototype read gives no writer fact.
An opaque name leaves the window open without a witness. Each contract sends the witnessed site
to the shared approval matcher. A passing window inventory names the static serving premise ID
and the approval premise ID. An approval for one path does not accept a writer at another path,
even when both write the same global names.
