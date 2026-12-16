// Generated from core_edit_schema.py by tools/studio_ui.py.
export type WriterEdit<Operation, DataType, Grant, Rule, Position, NodeDocumentWindowClass, Use> =
  | { op: "init_contract"; id: string; responsibilities: ReadonlyArray<string> }
  | { op: "add_component"; directory: string; id: string; responsibilities: ReadonlyArray<string> }
  | { op: "add_responsibility"; component: string; text: string }
  | { op: "remove_responsibility"; component: string; text: string }
  | { op: "add_forbidden_responsibility"; component: string; text: string }
  | { op: "remove_forbidden_responsibility"; component: string; text: string }
  | { op: "add_interface"; component: string; id: string; operation: Operation }
  | { op: "set_interface_members"; component: string; interface: string; uses: ReadonlyArray<Use> }
  | { op: "remove_interface"; component: string; id: string }
  | { op: "add_operation"; component: string; interface: string; operation: Operation }
  | { op: "set_operation"; component: string; interface: string; operation: Operation }
  | { op: "remove_operation"; component: string; interface: string; name: string }
  | { op: "add_type"; component: string; data_type: DataType }
  | { op: "set_type"; component: string; data_type: DataType }
  | { op: "remove_type"; component: string; name: string }
  | { op: "add_grant"; component: string; grant: Grant }
  | { op: "set_grant"; component: string; grant: Grant }
  | { op: "remove_grant"; component: string; provider: string }
  | { op: "add_window_class"; id: string; premise_id: string; rationale: string; site: NodeDocumentWindowClass }
  | { op: "add_rule"; rule: Rule }
  | { op: "set_rule"; rule: Rule }
  | { op: "remove_rule"; id: string }
  | { op: "set_layer"; component: string; layer: string | null }
  | { op: "set_lifecycle"; component: string; lifecycle: "planned" | null }
  | { op: "set_layout"; positions: ReadonlyArray<Position> };
