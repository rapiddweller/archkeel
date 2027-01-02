import { BaseEdge, MarkerType, getSmoothStepPath, type Edge, type EdgeProps } from "@xyflow/react";
import type { EdgeBundle } from "../workspace/contracts.js";
import { itemName, metricColors, metricLabel } from "./card-details.js";
import type { Route } from "../uml/placement.js";
import { bundleId } from "./relations.js";

const appearance = {
  permission: { color: "var(--ink-muted)", dash: "7 5", marker: MarkerType.Arrow, label: "Permitted dependency" },
  interface: { color: "var(--pass-text)", dash: "10 3 2 3", marker: MarkerType.ArrowClosed, label: "Declared interface" },
  observed: { color: "var(--accent-text)", dash: undefined, marker: MarkerType.ArrowClosed, label: "Observed relation" },
};

export function relationStyle(relation: Pick<EdgeBundle, "kind">) {
  if (relation.kind === "requires") return appearance.permission;
  if (relation.kind === "interface") return appearance.interface;
  return appearance.observed;
}

type RelationEdge = Edge<{ bundle: EdgeBundle; route?: Route }, "published">;

export function mapEdge(bundle: EdgeBundle, route: Route | undefined, focused: boolean, muted: boolean,
  activate: (bundle: EdgeBundle) => void, violation = false, neighborDirection: "in" | "out" | null = null,
  edgeBaseZ = 1): RelationEdge {
  const { color: base, dash, marker, label } = relationStyle(bundle);
  const imports = bundle.kind === "imports" || bundle.kind === "import" || bundle.kind === "import_site";
  const metric = imports ? bundle.source.import_targets
    : bundle.kind === "requires" ? bundle.target.declared_interfaces : undefined;
  const hint = metric && metric.level !== "unknown" && metric.count > 0 ? metric : undefined;
  const line = violation ? "var(--fail)" : hint ? metricColors[hint.level] : base;
  // A proven violation never fades. A mixed colour, not opacity: the browser composites each translucent line on its own.
  const faded = muted && !violation;
  const color = faded ? `color-mix(in srgb, ${line} 21%, var(--wb-canvas))` : line;
  const review = hint && `${metricLabel(hint, imports ? "import target" : "interface")} · ${hint.level}`;
  const [relation] = bundle.relations;
  const projected = relation.source !== bundle.source.id || relation.target !== bundle.target.id;
  const count = bundle.kind === "imports" && bundle.relations.length > 1 ? undefined
    : bundle.relations.length > 1 || projected ? bundle.relations.length
    : relation.aggregate ? relation.count : undefined;
  const text = count === undefined ? undefined : `×${count.toLocaleString()}`;
  const title = bundle.relations.length === 1 ? relation.title ?? label : label;
  const dirLabel = neighborDirection === "in" ? "inbound" : neighborDirection === "out" ? "outbound" : undefined;
  return {
    id: bundleId(bundle), source: bundle.source.id, target: bundle.target.id, type: "published",
    focusable: true, selected: focused,
    label: text ?? (bundle.kind === "interface" ? title : undefined),
    ariaLabel: [violation ? "proven violation" : undefined, dirLabel, title, itemName(bundle.source), itemName(bundle.target), text, review]
      .filter(Boolean).join(" · "),
    ariaRole: "button",
    domAttributes: {
      tabIndex: 0,
      "aria-selected": focused,
      onKeyDown: event => {
        if (event.key !== "Enter" && event.key !== " " && event.key !== "Space" && event.code !== "Space") return;
        event.preventDefault();
        event.stopPropagation();
        activate(bundle);
      },
    },
    markerEnd: { type: marker, color, width: 14, height: 14 },
    // React Flow defines only the arrow heads that an edge names. RoutedEdge shows this one at the end, on hover and focus.
    markerStart: { type: marker, color: line, width: 14, height: 14 },
    // An inline stroke beats the style sheet: a proven violation sets its own colour and width here.
    style: { color: line, stroke: color, strokeWidth: violation ? 3 : undefined, strokeDasharray: dash },
    className: [
      violation ? "ak-wb-edge-violation" : "",
      neighborDirection === "in" ? "ak-wb-edge-inbound" : neighborDirection === "out" ? "ak-wb-edge-outbound" : "",
      faded ? "ak-wb-edge-muted" : focused ? "ak-wb-edge-focused" : "",
    ].filter(Boolean).join(" ") || undefined,
    data: { bundle, route },
    zIndex: focused || violation ? edgeBaseZ + 1 : edgeBaseZ,
  };
}

function RoutedEdge(props: EdgeProps<RelationEdge>) {
  const { id, data, markerEnd, markerStart, label, style, source, target } = props;
  const route = data?.route;
  let [path, labelX, labelY] = route ? ["", 0, 0] : getSmoothStepPath({
    sourceX: props.sourceX, sourceY: props.sourceY, sourcePosition: props.sourcePosition,
    targetX: props.targetX, targetY: props.targetY, targetPosition: props.targetPosition, borderRadius: 0,
  });
  let longest = 0;
  for (const section of route ?? []) {
    for (const [index, point] of section.entries()) {
      const previous = section[index - 1];
      path += ` ${previous ? "L" : "M"}${point.x},${point.y}`;
      if (!previous) continue;
      const length = Math.abs(point.x - previous.x) + Math.abs(point.y - previous.y);
      if (length > longest) {
        longest = length;
        labelX = (point.x + previous.x) / 2;
        labelY = (point.y + previous.y) / 2;
      }
    }
  }
  const fullArrow = { "--wb-full-arrow": markerStart };
  // The ends that React Flow got. They make the direction of a relation readable in the page.
  return <BaseEdge id={id} path={path} markerEnd={markerEnd} style={{ ...style, ...fullArrow }} label={label} data-source={source} data-target={target}
    labelX={labelX} labelY={labelY - 9} labelShowBg labelBgPadding={[4, 3]} />;
}

export const mapEdgeTypes = { published: RoutedEdge };

export function RelationLegend() {
  return <ul className="ak-wb-legend" aria-label="Relation legend">
    {Object.values(appearance).map(({ color, dash, marker, label }) => <li key={label}>
      <svg width="26" height="12" viewBox="0 0 26 12" aria-hidden="true">
        <path d="M1 6H24" stroke={color} strokeDasharray={dash} />
        <path d="M19 2L25 6L19 10" stroke={color} fill={marker === MarkerType.Arrow ? "none" : color} />
      </svg>{label}
    </li>)}
    <li>A large diagram draws every line solid.</li>
  </ul>;
}
