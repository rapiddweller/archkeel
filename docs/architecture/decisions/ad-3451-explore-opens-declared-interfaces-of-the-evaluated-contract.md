# AD-3451: Explore opens declared interfaces of the evaluated contract

Explore separates declared interfaces from interface relations. It opens the existing declared
interface Inspector for the selected component. Operations without signatures stay unsigned.

The live contract supplies the snapshot declarations only when the complete Core architecture
revision equals the evaluated revision and the read reports no issues. Otherwise Explore says the
snapshot declarations are unavailable. Design remains the separate live view. A declaration is
not an interface verdict.

We rejected treating an empty relations facet as an empty interface list and showing unmatched live
documents as snapshot evidence. We also rejected a second contract projection.

`tests/design_inspector_checks.ts` checks revision matches, missing values and read issues.
`tests/test_studio_explore_interfaces_browser.py` checks navigation and operation details in Chrome.
A snapshot without a matching live contract cannot show its declarations here.

Not done yet: connect each declared operation to an observed definition using a unique full
binding and source evidence. The current interface projection does not publish that link. Explore
shows UNKNOWN and retains the observed public surface. An import alone is not implementation proof.
