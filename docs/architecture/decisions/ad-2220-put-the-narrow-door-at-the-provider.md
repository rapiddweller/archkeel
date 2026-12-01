# AD-2220: Put the narrow door at the provider

**Status.** Accepted. Owner decision, 2026-12-01.

## Decision

A `requires` entry grants a dependency on a component. The provider owns the published names in its `public` list. Keep one list of published names for all callers.

Use `through` only when a caller must use a smaller part of the provider's public interface. The rationale must explain the restriction. An exception cannot publish a private name.

Apply this rule to the native, shell and Studio self contracts. Keep every component grant and its rationale. Keep all `public` entries. The shell contract already uses component grants without `through`.

## Why

The provider's list is the single source of truth for its public interface. This follows the Java EE model: the provider publishes an interface, and clients declare a dependency on it. A provider can add a public name without requiring edits to each caller's contract.

The compiler-backed written-site check in [#2444](https://github.com/rapiddweller/archkeel/pull/2444) reported 783 requires violations on its first measured head. The narrow caller lists were incomplete. Repeating the provider's names at each caller also makes omissions hard to distinguish from intentional limits.

## Exceptions

The native contract keeps these restrictions from AD-388. They apply when the core reads a ruling and writes the result. The report provider also publishes functions for assembling and rendering other results.

| Caller → provider | Reason |
|---|---|
| `core-engine → report` | Use only the selected ruling and explanation operations that answer engine requests. |
| `core-baseline → report` | Read only the ruling, its reasons and its status when writing a baseline. |
| `core-frame → report` | Read the ruling and write the finished frame. Four entries describe different parts of this path. All four keep their limits because an unrestricted grant would bypass the other entries. |

The top-level `core → report` entry named the report root, which already contains the provider's public entries. It does not need a separate limit.

## What this supersedes

This decision supersedes the caller symbol lists used for requires in [AD-2050](ad-2050-declare-the-native-vocabulary-ports-that-callers-use.md), [AD-2140](ad-2140-declare-exact-ports-for-native-value-reads.md) and [AD-2200](ad-2200-publish-exact-native-values-and-hide-internal-types.md). Their provider publications and code changes stay in force.

`complete_requires` checks the component grant and any exception. `interface_boundary` checks the provider's public interface. A component grant does not make an unpublished name public. This change uses the existing contract fields and does not change either evaluator.
