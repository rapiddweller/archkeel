# AD-3243: Publish signature type links by definition ID

Status: accepted. Implements the publication path in [AD-3242](ad-3242-link-rust-signature-types-in-discovery.md).

## Decision

The Publisher copies the Collector's error argument index when the Collector supplies it.
Shared Query adds the element ID to a defined binding only when that definition exists in the same part of the snapshot.
The existing search route accepts an exact element ID. Studio follows it and shows the written type.

## Alternatives and limits

A name match can select the wrong definition. Parsing return text cannot establish the error argument.
This publication does not add type-use relations or change call coverage.

## Checks

The Publisher test checks the same return shape with and without a producer index.
The query test checks a published definition, a definition in a different part, and bindings without an ID.
