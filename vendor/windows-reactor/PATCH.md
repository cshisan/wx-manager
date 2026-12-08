# Local patch: native Button.CornerRadius

Source: crates.io `windows-reactor` 0.101.0 (Microsoft windows-rs).
Original MIT / Apache-2.0 licenses are included. The package version and dependencies are unchanged.

The released Button builder does not expose Control.CornerRadius. This copy adds
the builder, property contract/order, native dependency-property mapping and input
validation test. All other source files are unchanged. The application sets a local
CornerRadius value so template/style changes retain it, and navigation updates it
on the existing Button instead of recreating the control.

UI regressions in `scripts/test-ui.ps1` cover launch collapse/expand and pin style
changes. Remove this patch when an upstream version exposes the same property.
