import { createContext } from "react";

// The pairs `source\0target` of components that the current verification proved to violate a rule. The diagram marks
// an edge between such a pair; an empty set marks nothing.
export const ViolationContext = createContext<ReadonlySet<string>>(new Set());
