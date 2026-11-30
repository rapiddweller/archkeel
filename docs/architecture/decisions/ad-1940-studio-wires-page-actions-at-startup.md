# AD-1940: Studio wires page actions at startup

Status: proposed. Issue: [#2338](https://github.com/rapiddweller/archkeel/issues/2338).

`explorer-startup.ts` binds the page controls and opens the first view. No Studio module imports
startup. Navigation owns scope, selection, evidence and source operations. Map and story receive
the actions they need. Navigation adds story chat after the map notes for a selected item.

Studio checks the layer order, component cycles and public interfaces. Startup can import
presentation and foundation components. The module and component import graphs have no cycles.
The cycle and interface rules report UNKNOWN because 14 existing browser findings hold them.
A new written cycle or an import of an unpublished name still fails its rule.

The API decodes the source reply before navigation renders it. A reply must have a path,
positive integer line numbers and an array of strings. Other replies still use the existing API.

Keeping startup in navigation would leave the feature imports tied to the page entry.
Publishing every export would remove the contract's useful public boundary.
A schema dependency adds no value for one small reply.

The Studio browser tests exercise map controls, story playback, a story link, and source display.
The source test sends malformed and valid replies through the same endpoint.
