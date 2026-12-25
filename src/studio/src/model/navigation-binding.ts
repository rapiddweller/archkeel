// Generated from archkeel-core-frame-2.schema.json. Do not edit. Tracked; `make studio-ui-generate` rewrites it.

/**
 * The producer's measured binding, not a runtime-callee claim.
 */
export type NavigationBinding =
  | {
      kind: "module";
    }
  | {
      kind: "import";
      /**
       * The observed import record.
       */
      import_id: string;
    }
  | {
      kind: "star_export";
      /**
       * The observed access in the caller.
       */
      import_id: string;
      /**
       * The exporting module's star import.
       */
      export_id: string;
    }
  | {
      kind: "constructed";
      /**
       * Call site of the constructor in the same function.
       */
      constructor_id: string;
      /**
       * Class named by that constructor.
       */
      class_id: string;
    }
  | {
      kind: "receiver";
      /**
       * The class declaration of the caller and target method.
       */
      class_id: string;
    }
  | {
      kind: "written_name";
      /**
       * The site of the written name that selects the target.
       */
      evidence: string;
    }
  | {
      kind: "analyzer";
      /**
       * The analyzer and its pinned version, for example `rust-analyzer 0.0.372`.
       */
      producer: string;
    };
