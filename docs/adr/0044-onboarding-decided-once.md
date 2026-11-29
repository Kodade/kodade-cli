# 0044. The first-run welcome is decided once from the first snapshot

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`should_offer_onboarding`, `App::handle_layout`, `onboarding_decided`, `CenterOverlay`)

## Context
A welcome is only useful for a brand-new, plain-shell session, and must never
interrupt an established or resumed one.

## Decision
- The first snapshot settles the decision (`onboarding_decided`); later state
  changes never turn a resumed or already-active session into a welcome.
- An eligible welcome stays unpersisted until the user actually dismisses it
  (`dismiss_onboarding`).
- The first-run welcome shares one mutually-exclusive overlay route with the
  command center and attention inbox (see [0043](0043-overlay-conventions.md)).

## Consequences
Deciding on every snapshot would pop the welcome into running sessions.
