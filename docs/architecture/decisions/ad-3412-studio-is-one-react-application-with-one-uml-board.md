# AD-3412: Studio is one React application with one UML board

Studio had two ways to draw UML and two ways to build a page. Explore drew the declared UML with
one renderer. Design drew the Target scope with another. Story, Rules and source ran as DOM code
behind a bridge and shared global page state with React.

## Decision

Studio is one React application with five responsibilities.

1. **Application.** Mounts Studio and connects the other four to page controls.
2. **Architecture Client.** Requests and checks every reply of the Studio server.
3. **Workspace.** Owns mode, scope, selection, revision and commands.
4. **Whiteboard.** Draws the published map and every UML diagram with React Flow and ELK.
5. **Inspector.** Explains one selection. Its source excerpt and path text are shared.

Discovery, Design and Verification draw UML on one board in `studio/src/uml/`. A data source builds
a drawing: cards, lines and one ELK graph. The board, the cards, the markers and the placement
exist once.

- `uml/declared-drawing.ts` builds the drawing of the declared UML of a measured map.
- `uml/uml-layout.ts` builds the drawing of a Target scope.

A data source can change the actions of a card. It cannot add a second renderer.

The ELK result reader moved from `whiteboard/layout.ts` to `uml/placement.ts`. The Design board
imported it from the map layout because both need the ELK result. The one reader now lives with
the board. The map layout imports it.

The Story, the Rules panel and the source view are React components. The old DOM modules, the
bridge and the global page state are removed. The Story reads the open story, the playback and the
request order from one hook, `story/use-story.ts`. The source view uses the Inspector source
excerpt. Each view gives its own line label, because two tests pin two formats (`12: ` and
`  12  `).

`interfaces` of a Target scope is required. It is a union of five states: not loaded, unknown,
empty, partial and complete. A producer decides the state from published facts only. An empty list
never means that no interface exists. `design/contracts.ts` owns the type. The Board and the
Inspector show each state in different words.

## Contract

The Studio contract has one new component, `uml`. It replaces `design-board`. Components `state`,
`dom` and `legacy-evidence` are removed. Each of these entries widens a permission, with its reason:

- `uml` has four public modules. Whiteboard needs the board, the declared drawing, the ELK reader
  and the placement hook. Design needs the board.
- `inspector` publishes `SourceExcerpt` and `BrokenPath`. Story requires `inspector` to show source
  with the one excerpt.
- `design-inspector` requires `model`. It already imported the model types.
- `map-scope.ts` is no longer public. Only the Workspace imports it.
- `story-model.ts` belongs to `model`, so the Architecture Client does not depend on a view.

## Not decided here

- `fetchCallStory` and its type have no Studio view. The call-sequence view and the relation
  evidence view of the legacy code had no entry point in the application. Their client function
  stays because `test_explorer_client_boundaries.py` checks it.
- The Studio check still reports 30 windows. All are writes to `ref.current` or a DOM property:
  the request-token idiom of the Inspector and the Story, a download link and the theme switch.
  They are not approved.
- The declared UML in Explore now uses the dark theme of the shared board.
- The offline Report is out of scope.

## Checks

`tests/test_explorer_react_flow.py` and `tests/test_explorer_design_uml.py` check the shared board.
`tests/ts/interface_set.test.ts` and `tests/design_inspector_checks.ts` check the five states.
`tests/test_explorer_storyboard_browser.py`, `tests/test_explorer_story_calls_browser.py` and
`tests/test_explorer_verification.py` check Story, source and Rules.
