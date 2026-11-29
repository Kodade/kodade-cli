# DRAFT. The light theme darkens state and ANSI colours from the dark palette

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/themes/kodade-light.toml`

## Context
The dark palette's state and ANSI colours lack contrast on the light background
`#faf9f5`.

## Decision
`kodade-light` uses darkened versions of the dark theme's state and ANSI colours.

## Consequences
Copying dark values into the light theme makes status text hard to read.
