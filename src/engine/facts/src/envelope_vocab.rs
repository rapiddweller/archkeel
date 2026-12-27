// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The closed words of the envelope: the protocol versions, the profile and the section names.

closed! {
    /// The protocol version of a compressed reply. The core reads one version; an older reply is
    /// refused (AD-3429).
    pub enum ProtocolVersion {
        /// Protocol 15: a reply carries the validation block, the written callable evidence and the
        /// compiler signature types.
        V15 = "15.0.0",
    }
}

closed! {
    /// The source profile of a reply: the language analyzer that wrote it.
    pub enum Profile {
        /// The Python analyzer.
        Python = "archkeel-python-analyzer",
        /// The Dart analyzer.
        Dart = "archkeel-dart-analyzer",
        /// The TypeScript import reader.
        TypeScript = "archkeel-typescript-imports",
        /// The Rust import reader.
        Rust = "archkeel-rust-imports",
        /// Linked Java syntax evidence. Protocol 15 cannot replay this profile.
        #[serde(skip_deserializing)]
        Java = "archkeel-java-syntax",
        /// Linked Kotlin syntax evidence. Protocol 15 cannot replay this profile.
        #[serde(skip_deserializing)]
        Kotlin = "archkeel-kotlin-syntax",
    }
}

closed! {
    /// The name of a source section.
    pub enum SectionName {
        /// The symbols section.
        Symbols = "symbols",
        /// The imports section.
        Imports = "imports",
        /// The calls section.
        Calls = "calls",
        /// The references section.
        References = "references",
        /// The bindings section.
        Bindings = "bindings",
        /// The typing signals section.
        TypingSignals = "typing_signals",
        /// The constructs section.
        Constructs = "constructs",
        /// The gaps section.
        Unknowns = "unknowns",
    }
}

closed! {
    /// A resolution feature whose claims Admission checks (AD-346, AD-688). A reply or a
    /// registered set that names another feature is refused.
    pub enum ResolutionFeature {
        /// Static import statements.
        StaticImports = "static-imports",
        /// Imports of a literal specifier.
        LiteralImports = "literal-imports",
        /// Relative module specifiers.
        RelativeSpecifiers = "relative-specifiers",
        /// Built-in modules of Node.js.
        NodeBuiltins = "node-builtins",
        /// The closure of local runtime loads.
        LocalRuntimeClosure = "local-runtime-closure",
        /// Lexical declarations, member inventories and relationship sites for UML.
        InnerUml = "inner-uml-v1",
        /// Script globals and their effects; the symbol of each import (AD-688).
        ScriptGlobals = "script-globals-v1",
        /// The bundler module resolution mode.
        BundlerMode = "bundler-mode-v1",
        /// Dependency edges between crates.
        RustCrateEdges = "rust-crate-edges",
        /// The item and the publication route of each import, with separate named sites (AD-604).
        RustItemRoutes = "rust-item-routes-v2",
        /// The first form of `RustItemRoutes`, without separate named sites.
        RustItemRoutesV1 = "rust-item-routes-v1",
        /// The symbol and the route of each named import (AD-504).
        ImportRoutes = "import-routes-v1",
    }
}

impl ResolutionFeature {
    /// The feature writes the symbol of each import, so a symbol statement can hold.
    pub fn writes_import_symbols(self) -> bool {
        matches!(
            self,
            Self::ScriptGlobals
                | Self::ImportRoutes
                | Self::RustItemRoutes
                | Self::RustItemRoutesV1
        )
    }
}

closed! {
    /// The role of a digested input.
    pub enum Role {
        /// A file that the scan selects.
        Selected = "selected",
        /// A file that only the resolution reads.
        Resolution = "resolution",
    }
}

impl Role {
    /// The role of a read, based on whether the scan selects its file.
    pub fn of_read(selected: bool) -> Self {
        if selected {
            Self::Selected
        } else {
            Self::Resolution
        }
    }
}

closed! {
    /// How completely the collector examines one construct kind.
    pub enum ConstructSupport {
        /// The collector reads the construct in full.
        Supported = "supported",
        /// The collector reads the construct in part.
        Partial = "partial",
        /// The collector does not read the construct.
        Unsupported = "unsupported",
        /// The collector decides the construct by its own rule.
        Decided = "decided",
    }
}

closed! {
    /// The state of the runtime requirement of the collector.
    pub enum RequirementState {
        /// The project declares a valid requirement.
        Declared = "declared",
        /// The project has no metadata file.
        MetadataMissing = "metadata_missing",
        /// The metadata file is not valid.
        MetadataInvalid = "metadata_invalid",
        /// The metadata declares no requirement.
        RequirementMissing = "requirement_missing",
        /// The requirement is not valid.
        RequirementInvalid = "requirement_invalid",
    }
}
