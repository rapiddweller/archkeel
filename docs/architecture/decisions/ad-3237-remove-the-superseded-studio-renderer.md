# AD-3237 Remove the superseded Studio renderer

The owner authorizes removal of the former Studio entry, map, tree, and UML renderer.
The React Workspace, Whiteboard, and Inspector serve all Studio artifacts as in AD-3236.
Story and Rules still open through the Application bridge. Story evidence owns its relation labels.

The esbuild input list and the TypeScript import graph from the React entry and bridge reach
only one former map module, for Story evidence text. Move that text to the evidence view.
Remove the unused routes and assets after this move. The offline Report keeps its separate page
and layout. Studio still reads the shared placement library.

Keep the Studio bundle and its Architecture Client in the wheel and source distribution.
Keep the compiler output for checkout tests out of both packages.

A second entry would keep a renderer with no caller and two owners for scope views.
Do not delete the Story or Rules bridge until their replacements have production consumers.

Check the browser entry, Story, Rules, and offline Report. Compare the package contents before
and after the cutover. Check that React bundles keep each published relation available.
