import type { AtlasComponent } from "../api/studio-api.js";
import type { VerificationFinding } from "../model/verification-model.js";

export type MatrixAxis = Pick<AtlasComponent, "id" | "label" | "part" | "declared_interfaces">;
type MatrixSites = { readonly covered: number; readonly undecided: number };
type MatrixRoute = { readonly count: number };

export function importCount(count: number): string {
  return `${count} import${count === 1 ? "" : "s"}`;
}

export function pairKey(from: string, to: string): string {
  return `${from}\0${to}`;
}

export function pathsForPair(
  findings: readonly VerificationFinding[],
  consumer: string | null | undefined,
  provider: string | null | undefined,
): VerificationFinding[] {
  if (!consumer || !provider) return [];
  return findings.filter(finding =>
    finding.path?.some(step => step.from === consumer && step.to === provider) ?? false,
  );
}

export function hasDirectedPathStep(
  findings: readonly VerificationFinding[],
  consumer: string | null | undefined,
  provider: string | null | undefined,
): boolean {
  return pathsForPair(findings, consumer, provider).length > 0;
}

export function canInspectComponentStep(
  componentKeys: ReadonlySet<string>,
  from: string,
  to: string,
): boolean {
  return componentKeys.has(from) && componentKeys.has(to);
}

interface MatrixCellModel {
  internal: boolean;
  uncertain: boolean;
  inPublishedPath: boolean;
  intensity: string | undefined;
  label: string;
}

export function describeMatrixCell(input: {
  from: MatrixAxis;
  to: MatrixAxis;
  consumer: string | null;
  provider: string | null;
  route: MatrixRoute | undefined;
  grant: boolean;
  finding: boolean;
  sites: MatrixSites | undefined;
  verified: boolean;
  peak: number;
  inPublishedPath: boolean;
  formatCount: (count: number) => string;
}): MatrixCellModel | null {
  const { from, to, consumer, provider, route, grant, finding, sites, verified, peak, inPublishedPath, formatCount } = input;
  if (!route && !finding && !grant && !sites) return null;
  const internal = from.id === to.id;
  const uncertain = verified && !!sites?.undecided;
  const interfaces = to.declared_interfaces;
  const label = [
    `${consumer ?? from.label} → ${provider ?? to.label}`,
    route ? formatCount(route.count) : "Import count unavailable",
    internal && "internal",
    grant && "declared grant",
    finding && "reported violation",
    inPublishedPath && "in published dependency path",
    verified && sites && `Access sites · ${sites.covered} covered · ${sites.undecided} undecided`,
    interfaces && `Provider interfaces declared: ${interfaces.lower_bound ? "≥" : ""}${interfaces.count}`,
  ].filter(Boolean).join(" · ");
  const intensity = !internal && route && peak > 0 ? `${100 * route.count / peak}%` : undefined;
  return { internal, uncertain, inPublishedPath, intensity, label };
}
