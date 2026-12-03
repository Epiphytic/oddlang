# Oddlang standard operations and declarative testing implementation plan

> Implement one checked task at a time using superpowers:executing-plans or superpowers:subagent-driven-development.

**Goal.** Express the Marmish metadata assembly and its entire current verifier without project-authored Rust, and demonstrate the same facilities on an unrelated application.

**Architecture.** A versioned standard library publishes portable operations with replaceable implementation bindings. A separate testing ontology imports application contracts and describes fixtures, actions, observations, independent expectations and the obligations each case witnesses. Oddlang executes the suite through typed providers and publishes evidence. Rust and Cargo are the first native bindings.

**Design inputs.** [Application graph](../../language/application-assembly.md), [role-specific conformance and independent expectations](../specs/2026-11-25-http-conformance.md), [assembly milestones](2026-11-29-application-assembly.md), and the pinned [Marmish verifier and mutation controls](https://github.com/Epiphytic/marmish/tree/1e8b30928b7faa389b2c9063ae49b4b6748f2c4e/oddlang/application).

## Global constraints

Keep application decisions and test intent in portable declarations. Resolve native packages, executables and toolchains in a deployment binding. Keep native Marmish crates and its root workspace intact. Preserve the [original receipt](https://github.com/Epiphytic/marmish/blob/1e8b30928b7faa389b2c9063ae49b4b6748f2c4e/docs/validation/oddlang-release-info.json) as independent evidence. New assembly inputs and generated executables will have new digests. Compare observable behavior to the baseline and pin the new build separately. Scope the first Marmish claim to the two frontend names, three exact argument forms and two layouts on Apple Silicon macOS.

## Review focus

Probe escaped JSON pointers and non-string values (task 1), uncovered or duplicate obligations (2), invalid UTF-8, timeouts and partial captures (3), mutation controls that silently select zero or extra steps (4), and expected values accidentally recorded from the candidate (5).

## Implementation sequence

Proposed new paths below are relative to Oddlang unless labeled Marmish. For each task, add the named regression first, observe its failure, implement the behavior, run the focused check, and record the result in the work graph.

### 1. Publish two standard operations and their Rust bindings

- [x] Add portable operation declarations in `stdlib/text/library.json` for `urn:oddlang:std:json:pointer-string` and `urn:oddlang:std:text:prepend`. The first consumes JSON text and a pointer, returns text, and distinguishes malformed JSON from a selection that does not yield a string. The second consumes text and a literal prefix and returns their concatenation in display order. The application owns the user-facing error mapping.
- [x] Add a standalone, lockable Rust provider under `providers/rust/oddlang-std-text/`. Reuse the existing text-transform ABI and digest-pinned library imports. Verify selection through a deployment overlay, including a replacement provider with the same contract. Consumers should build using a pinned provider dependency with no sibling Oddlang checkout required.
- [x] Extend `tests/application.rs` with an unrelated sensor graph. Exercise root selection, escaped pointer segments, Unicode, invalid JSON, absent fields and numeric values. Inspect the two ordered transforms and independently alter each argument. Run `cargo test --locked --test application`.

### 2. Define the suite ontology and validate it without running effects

- [x] Document `oddlang-test-v1` in `docs/language/testing.md`. Define stable IDs for suites, cases, imported contract declarations, roles, artifacts, fixtures, actions, observations and oracles. Model matrix axes, ordered steps and typed references to earlier results. Express expectations as literals, pinned byte fixtures or observations from a separately pinned reference.
- [x] Implement `oddlang test check SUITE BINDINGS` in `src/testing/model.rs` and register it in `src/main.rs`. Resolve types, import pins, role/obligation references and provider signatures. Derive the required inventory from the pinned contract and selected roles before matching case declarations. Preserve the existing HTTP/Wasm case and evidence formats through adapters where applicable.
- [x] In `tests/testing_model.rs`, require deterministic expanded case IDs after reordering equivalent declarations. Reject duplicate cases, dangling references and a reference binding that aliases the candidate as its own oracle. Surface uncovered obligations individually and fail a complete-coverage claim. Run `cargo test --locked --test testing_model`.

### 3. Execute isolated process scenarios and write portable evidence

- [x] Add `oddlang test run SUITE BINDINGS --report FILE` in `src/testing/runner.rs`. Supply typed built-ins for disposable layouts, fixture copy/omit, bound executable invocation with argv, cwd, explicit environment and stdin, SHA-256 and exact channel/status comparisons. Each matrix case starts with a fresh directory. Bind process execution to named artifacts, with deadlines and capture limits. Confine fixture writes and cleanup to the case directory.
- [x] Record stdout and stderr independently as bytes or digest-pinned binary artifacts, with exit code, signal or timeout represented distinctly. Fail truncated captures. Include suite, contract, binding and oracle pins, platform, case/role/obligation IDs, observations and outcome. Missing, failed and unexecuted checks remain distinguishable. Ordinary runs must never refresh expectations.
- [x] In `tests/testing_process.rs`, check empty and non-UTF-8 streams, a one-byte mismatch on either channel, differing exit codes, timeout cleanup and a symlink pointing outside the fixture root. Run `cargo test --locked --test testing_process`. Demonstrate the same suite format against the sensor application from task 1 using fixed independent expectations.

### 4. Support graph mutations, native builds and extension providers

- [x] In `src/testing/mutation.rs`, declare edits to disposable inputs by stable operation ID and argument position, with an expected match count. Support a byte append to a pinned import. Return a derived fixture identity. In `src/testing/providers/cargo.rs`, bind regenerate/build actions to the existing Oddlang CLI and locked offline Cargo build, selecting the artifact from compiler output. Keep Cargo target, toolchain and paths out of the scenario vocabulary.
- [x] Define a versioned extension operation interface for typed input, observation or diagnostic in `src/testing/providers/mod.rs`. Reuse the pinned Wasm provider host for a bounded pure observation such as decoding a fixture; the host owns filesystem and process effects. Permit replacement by provider ID and lock. Validate declared capabilities before invocation.
- [x] In `tests/testing_providers.rs`, replay a tamper rejection and a changed-field build; reject unexpected edit counts, a changed provider digest and an undeclared import. Compare a built-in and a Wasm observation on identical bytes. Run `cargo test --locked --test testing_providers`.

### 5. Migrate Marmish and retire the three handwritten files

- [x] On the Marmish assembly branch, update `oddlang/application/flow.json`, its imports, Rust overlay and standalone Cargo manifest/lock to consume the two standard operations. Add `oddlang/application/tests/{suite,bindings}.json`. Keep the version pointer, prefix, executable names, worker layout, status rules and mutation selectors in this repository.
- [x] Run old and new verifiers side by side against the pinned upstream and a clean new candidate. Reproduce **12 reference comparisons** (two frontend names × three arguments × two layouts), **two candidate-only unmatched-command checks**, and **three mutation controls** (tampered import rejected, select /commit, select /schema). Both version aliases must be altered in each field control. Compare stdout, stderr and status separately. Require a deliberately changed archived output to fail. Preserve frozen expected outcomes and identify which compiler version owns any exact compiler diagnostic.
- [x] Record fresh input and binary digests, toolchain, platform and reproduction commands in a successor receipt. Retain both rebuild and exact-binary replay for their respective pinned builds. After equivalence passes, remove `oddlang/application/{verify.rs,verify_controls.rs}` and the local `oddlang/libraries/assembly-text/` crate. Verify from a clean checkout with the shared CLI, check the application branch adds zero handwritten Rust source files, and rerun the unrelated suite. Link both reports in the work ontology.

### 6. Measure how much testing the framework covers

- [x] Inventory existing Marmish scenarios by distinct obligation and role, including long-lived process readiness, separate client/server state, cancellation, shutdown, binary streaming, and cleanup. Publish counts for scenarios expressible with built-ins, requiring a reusable provider, requiring project-specific code, and still unexercised. Count matrix expansions separately.
- [x] Extend lifecycle operations only where this inventory calls for them. Use a local unrelated producer/consumer fixture to exercise ready deadlines, bounded streaming, EOF and cancellation with exact binary payloads and cleanup after failure. Qualify each new operation on its tested platforms. Report the proportion of inventoried scenarios actually passing without project-authored Rust, with the denominator and exclusions. The twelve metadata comparisons establish the first migration gate; full Marmish qualification follows the separate assembly plan.

### Follow-on distribution qualification

- [ ] Build the three supported release targets by manual dispatch, publish iteration-numbered candidate archives, download the exact artifacts into test jobs and execute both the native suites and installed cohorts. Record failures, platform constraints and evidence for each gate.
