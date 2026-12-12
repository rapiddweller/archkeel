import { createContext, type ReactNode } from "react";
import type { DesignDependency } from "../design-model/contracts.js";
import type { DeclaredEntity, StudioItem } from "../model/studio-model.js";

// What a card or line can do. Each caller supplies the actions that its data source allows.
export interface BoardActions {
  operationStatus?(name: string, operation: string): ReactNode;
  onSelect?(id: string | null): void;
  onSelectInterface?(id: string | null): void;
  onOpenComponent?(item: StudioItem): void;
  onSelectDependency?(dependency: DesignDependency): void;
  onInspectEntity?(entity: DeclaredEntity): void;
}

export const CardActions = createContext<BoardActions | null>(null);
