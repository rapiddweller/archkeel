// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reason codes of an UNKNOWN gap.
//!
//! In protocol 9 the reason of a gap is prose (`data.reason`, the title). The wire cannot carry a
//! code, so `GapData::code` is not on the wire; the read-set writes it. A collector sets the code
//! where it makes the gap. The prose stays as the message of the gap.

closed! {
    /// Why a fact is UNKNOWN. One code covers one cause; the message names the file or the value.
    pub enum ReasonCode {
        /// The parser cannot read a construct of the file.
        SyntaxError = "syntax_error",
        /// The analyzer stopped on the file with an exception (`ExceptionGap`).
        AnalyzerException = "analyzer_exception",
        /// The file cannot be read, or it is over the size limit.
        UnreadableSource = "unreadable_source",
        /// The path of the file gives no module identity.
        NoModuleIdentity = "no_module_identity",
        /// The specifier resolves to no file and no package.
        UnresolvedModule = "unresolved_module",
        /// The specifier is computed, so it cannot be resolved.
        ComputedSpecifier = "computed_specifier",
        /// A setting that decides resolution is not observed.
        UnobservedSetting = "unobserved_setting",
        /// Package metadata that decides resolution is not observed.
        UnobservedPackageMetadata = "unobserved_package_metadata",
        /// The file that the runtime loads is not proven.
        UnprovenRuntimeTarget = "unproven_runtime_target",
        /// A `require` call is shadowed or not proven.
        UnprovenRequire = "unproven_require",
        /// The target is outside the selected source scope, or it is an excluded test source.
        OutsideScope = "outside_scope",
        /// The collector does not examine this kind of dependency, for example script globals.
        NotExamined = "not_examined",
    }
}

closed! {
    /// The kind of a gap in a core frame or its shell.
    pub enum GapKind {
        /// The producer is not verified.
        ProducerNotVerified = "producer_not_verified",
        /// The scan implicitly excludes test sources.
        ImplicitTestExclusion = "implicit_test_exclusion",
        /// The reply is refused.
        ReplyRefused = "reply_refused",
        /// The reply is absent.
        ReplyAbsent = "reply_absent",
        /// A source file is missing.
        MissingSource = "missing_source",
        /// The rule kind is not ported.
        RuleKindNotPorted = "rule_kind_not_ported",
        /// The base reply has a gap.
        Base = "base",
        /// The baseline cannot be used.
        Baseline = "baseline",
        /// An inside contract is missing.
        InsideContractMissing = "inside_contract_missing",
        /// An inside rule is not available.
        InsideRule = "inside_rule",
        /// The contract tree scope is incomplete.
        TreeScope = "tree_scope",
        /// The scope proof is incomplete.
        ScopeProof = "scope_proof",
        /// The contract is refused.
        ContractRefused = "contract_refused",
        /// A section has a gap.
        Section = "section",
        /// The report has a gap.
        Report = "report",
        /// A gap without a more specific kind.
        Other = "other",
        /// The Python analysis is incomplete.
        PythonIncomplete = "python_incomplete",
        /// The collection replies have a gap.
        Replies = "replies",
        /// The external collector is not verified.
        ExternalCollector = "external_collector",
        /// No rule has a decision.
        NoDecidedRule = "no_decided_rule",
        /// Collection is refused.
        Collect = "collect",
        /// The reply does not match the request.
        RequestDiffers = "request_differs",
        /// Parsing exceeded its work limit.
        ParseWorkLimit = "parse_work_limit",
        /// A provenance reference is invalid.
        ReferenceProvenance = "reference.provenance",
        /// A namespace reference is invalid.
        ReferenceNamespace = "reference.namespace",
        /// A public entry has the wrong owner.
        ReferencePublicOwner = "reference.public_owner",
        /// A public entry names a private symbol.
        ReferencePublicUnderscore = "reference.public_underscore",
        /// A referenced package was not scanned.
        ReferencePackageUnscanned = "reference.package_unscanned",
        /// A marked graph has the wrong count.
        GraphCount = "graph.count",
        /// A marked graph differs from its evidence.
        GraphDrift = "graph.drift",
        /// A marked graph needs compiler facts.
        GraphNeedsFacts = "graph.needs_facts",
        /// An observed dependency is forbidden.
        ClosedWorldObservedForbidden = "closed_world.observed_forbidden",
        /// A dependency decision is repeated.
        ClosedWorldDuplicate = "closed_world.duplicate",
        /// Dependency decisions conflict.
        DecisionConflict = "decision.conflict",
        /// A rationale is a placeholder.
        RationalePlaceholder = "rationale.placeholder",
        /// A rationale is repeated.
        RationaleRepeated = "rationale.repeated",
        /// A responsibility is missing.
        ResponsibilityMissing = "responsibility.missing",
        /// An API surface is missing.
        ApiSurfaceMissing = "api_surface.missing",
        /// An interface is not declared.
        InterfaceUndeclared = "interface.undeclared",
        /// The use of an interface is unknown.
        InterfaceUsageUnknown = "interface.usage_unknown",
        /// A planned interface is already built.
        InterfacePlannedBuilt = "interface.planned_built",
        /// A boundary type position is undecided.
        BoundaryTypePosition = "boundary_type_position",
        /// A boundary type allowance is stale.
        BoundaryTypeAllowanceStale = "boundary_type_allowance_stale",
        /// An allowance is unused.
        UnusedAllowance = "unused_allowance",
        /// The use of a public item is undecided.
        UnusedPublicUndecided = "unused_public_undecided",
        /// A public item is missing.
        UnusedPublicMissingItem = "unused_public_missing_item",
        /// A declaration matches no site.
        TrojanHorseReachUnmatched = "trojan_horse_reach.unmatched",
        /// A declaration matches multiple sites.
        TrojanHorseReachAmbiguous = "trojan_horse_reach.ambiguous",
        /// A site has repeated declarations.
        TrojanHorseReachRepeated = "trojan_horse_reach.repeated",
        /// A declaration is invalid.
        TrojanHorseReachInvalid = "trojan_horse_reach.invalid",
        /// An inside contract declares a root-only site.
        TrojanHorseReachInside = "trojan_horse_reach.inside",
        /// A measurement budget is unknown.
        BudgetUnknown = "budget.unknown",
        /// Contract hygiene is not ported.
        ContractHygieneNotPorted = "contract_hygiene_not_ported",
        /// Contract hygiene inputs are not read.
        ContractHygieneNotRead = "contract_hygiene_not_read",
    }
}

impl std::fmt::Display for GapKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
