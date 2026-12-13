# AD-3513: Read one structure at a time

**Status.** Proposed.

Explore used a second map request to make the inventory. This could put
directories, components and files from different projections on one board.
The workspace now supplies one map response to the board. A component
with children and files has separate choices for each. The board shows either
the diagram or the inventory. It keeps the selected route and zoom when the
person returns. The workspace chooses a relationship for each level. It gives precedence to
drawable grants and then imports for components. The opened component can
be an endpoint of a grant to a child or an outside component. Its identity
comes from the scope chain. If no pair can be drawn, the evidence is available
beside the cards. The focus control includes components without links.

Module scopes open as diagrams with published imports or calls. On a large
page the board starts with a local item with the most visible connections.
It keeps the folder index available and draws a page of direct neighbours.
The available canvas limits the page size. Local links precede outside links.
With links hidden, the board shows a section of the selected folder.
The Cards view keeps the full loaded inventory available. Neither the file
index nor a reduced diagram implies complete scan coverage.

The snapshot producer collects the recorded languages of a component and
its descendants. It does not derive a language from a name or extension.
A missing language stays unknown. Format 22 refreshes the derived cache.
Existing snapshots of formats 18 through 21 remain readable.

The map uses the same directory groups for small and large module sets.
A layer identifies components. A directory groups files. A published Python
initializer identifies a regular package. No folder creates a layer.
ELK places connected items and unlinked siblings. React Flow keeps zoom
and pan. CSS stacks module and symbol cards inside explicit frames. No synthetic relation
orders two components. Only the contract can give a layer a rank.

The Studio model names the classifier from the published kind and language.
The inventory and the inspector use that name. A public binding does not
prove a declared interface. Explore shows interface names only for a matching
evaluated contract. The source view reads the cited snapshot and line.
A click opens the declaration. The Members action opens the next scope.
Missing evidence and incomplete coverage remain visible.

Design and Explore use the same provider scope, UML board and inspector.
The workspace resolves the interfaces once per set of contract documents.
Explore offers providers in the current component and its direct children.
A consumer can be outside this scope. The board shows one interface at a time.
Only Explore links to measured implementation evidence for the evaluated revision.

The shell owns the widths of Browse and Inspector. Each panel keeps its
width while it is closed. A narrower screen limits the width. The shared
theme tokens supply the colors for controls, diagrams and focused items.
The ship in the header follows the project artwork.

This change covers Explore, the UML board and the shared Studio shell.
It does not change the contract writer, the
language collectors or the verification rules. Existing snapshots retain
the language summary that their producer wrote.
