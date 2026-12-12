# AD-3622: Stage components from one Studio form

**Status.** Proposed.

**Reason.** The Design canvas and the Inspector had separate forms for a new component.
Neither form checked the selected directory against pending additions.
A person had to open Changes to see an unsaved component.

**Decision.** Application owns one React form. The canvas supplies the selected component
or scope. The Inspector supplies the component in the editor. The directory of its
Contract file gives an editable suggestion. The form checks the ID and directory against
the loaded Contract and pending additions. The Writer validates the edits on save.

Use the existing typed operations in order. Add the component, then set the optional
layer and planned lifecycle. The list offers layers in use by loaded components.
If a refresh removes the last use of a selected layer, ask for a new choice.
Discarding the addition also removes its pending layer and lifecycle edits.
A dashed card opens Changes. The card reads the draft and adds no permissions.

**Rejected.** Adding temporary nodes to the UML graph would mix unsaved intent with
the Contract on disk. A second Writer operation for component creation would duplicate
the existing operations.

**Limit.** The cards show pending components across the Contract. They have no links.
The Writer saves one edit at a time. If it refuses a later edit, earlier writes remain
on disk. An unsubmitted form does not reserve a directory against another writer.

**Checks.** The Studio semantic browser test checks suggestions, duplicate IDs and
directories, the preview and discarding related edits. The authoring structure browser
tests check a layer that disappears while the form is open. They read the saved file
to check the layer, lifecycle and responsibilities.
