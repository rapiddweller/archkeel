const publicPortId = (node, name) => JSON.stringify(["public", node, name]);
const interfacePortId = (edge, side) => JSON.stringify(["interface", edge, side]);
export function architecturePorts(response) {
    const ports = [];
    const parts = new Set(response.items.filter((item) => item.kind === "part").map((item) => item.id));
    for (const item of [...response.items, ...response.stubs]) {
        if (item.kind !== "component")
            continue;
        for (const name of item.public_names ?? []) {
            ports.push({ node: item.id, label: name.display_name, identity: name.identity, id: publicPortId(item.id, name.identity), side: "WEST", kind: "public" });
        }
    }
    for (const edge of response.edges) {
        if (edge.kind !== "interface" || edge.target === null || !parts.has(edge.source) || !parts.has(edge.target))
            continue;
        const label = edge.title ?? edge.id;
        ports.push({ node: edge.source, label, id: interfacePortId(edge.id, "EAST"), side: "EAST", kind: "interface" }, { node: edge.target, label, id: interfacePortId(edge.id, "WEST"), side: "WEST", kind: "interface" });
    }
    return ports;
}
