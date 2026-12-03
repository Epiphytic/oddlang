# Declarative conformance suites

Run `oddlang test check SUITE BINDINGS` to inspect coverage before executing a program. The suite identifies a contract by relative path and SHA-256. An `oddlang-test-contract-v1` document maps each role IRI to its required declaration IRIs in the `roles` object. Contract authors publish this inventory independently of the suite. Select roles in the suite and list obligations in each case's `covers` array. A complete suite fails validation when any selected obligation lacks a witness. A partial suite lists every uncovered role and declaration.

An `oddlang-test-v1` suite has an absolute IRI `id`, a `contract` pin, `roles`, a `complete` flag and `cases`. Each case declares an IRI, a role, coverage and ordered steps. Optional `axes` map names to distinct strings. The checker expands their Cartesian product and substitutes `${name}` into string values in the steps. Case order and axis order do not affect expanded identities. Each step ID belongs to its case. A process observation can be referenced only after its invocation.

The `oddlang-test-bindings-v1` deployment file maps artifact names to a path, SHA-256 and role (`candidate`, `reference`, or `fixture`). Relative artifact paths resolve against the binding. Candidate and reference identities must be independent. Literal strings specify UTF-8 bytes, including any expected newline. An object such as `{"fixture":"binary-payload"}` designates exact bytes from a pinned fixture.

| Action | Fields and behavior |
| --- | --- |
| copy | Copy a pinned artifact to a relative case path given by `to`. |
| omit | Remove the named case-local file if present. |
| invoke | Capture a bound artifact with explicit `argv`, `env`, `stdin` and case-relative `cwd`. Use `at` to exercise an installed copy in a particular layout. |
| expect | Check an earlier `actual` observation against `status`, `stdout` and `stderr`. |
| compare | Check an earlier candidate observation against a separate reference observation on both streams and status. |

The check output includes raw input pins so that edits to whitespace or declaration order remain traceable. The existing HTTP and Wasm conformance commands continue to accept their native case documents.

Run `oddlang test run SUITE BINDINGS --report FILE` on Linux or macOS. Each expanded case receives a fresh temporary directory. The runner clears the inherited environment and verifies each artifact's SHA-256 before use. Bindings can set `timeoutMs` and a per-channel `captureLimit` in bytes. Process output includes base64 and SHA-256 for each channel, and an exit code, signal, timeout or capture-limit status. A timeout or truncated stream fails the case. The runner records later steps as unexecuted, continues with independent cases and writes a new evidence file. It refuses to replace an existing report. An isolated working directory scopes fixture management. Native programs run with the invoking user's OS permissions.

## Controls and extension providers

A `replace-argument` step takes a copied graph path, transform operation IRI, zero-based argument index, replacement value and positive exact match count. An `append` step takes a copied path and bytes. Each writes a derived file and records its digest. A `build` step binds a graph to a named build provider. The Rust binding names pinned manifest, lock, overlay and Cargo artifacts, binary target, generated source directory, optional target triple, environment and deadline. It regenerates a disposable sibling package, builds offline with the lock and obtains the executable from Cargo's JSON messages. `invoke-built` references the build step by ID.

An `observe` step names a provider, input bytes and independently expected bytes. Version 1 of `urn:oddlang:test:decode-base64` decodes a base64 fixture. A deployment can select a registry by artifact pin. The import-free Wasm world receives an `oddlang-provider-input-v1` request with a base64 `input.bytes` field and returns a single `observation.bin` artifact or a provider diagnostic. Reports include the provider receipt.

## Long-lived processes and streams

Use `start` with a named executable artifact, `argv`, an optional explicit `env` and an optional case-relative `cwd`. The runner creates that directory if needed. Two processes can therefore have distinct working directories within one disposable case. The start step's ID refers to the running process.

| Action | Fields and behavior |
| --- | --- |
| ready | Wait until the process identified by `process` has emitted a nonempty byte `prefix` on `channel` (`stdout` or `stderr`). Supply a positive `timeoutMs` within the binding deadline. Readiness preserves those bytes in the final observation. |
| stream | Forward stdout of running process `from` to stdin of running process `to`. Close destination stdin on source EOF. The report records `bytesForwarded`. |
| finish | Close the process's stdin, collect its remaining stdout and stderr, and wait for exit within the binding deadline. |
| cancel | Kill the case-owned process group, collect its remaining output and reap its leader. |

Every started process requires one terminal step. Pass the ID of `finish` or `cancel` to `expect` or `compare`. An integer status checks an exit code. A status such as `{"signal":9}` checks termination by a specific signal. Stream transfer drains both processes' channels while forwarding and enforces the deployment's per-channel capture limit. A failed step triggers cleanup of all remaining groups before the runner removes their case directory.

On a lifecycle timeout or capture overflow, the failing step's `failureObservations` maps each interrupted start-step ID to its bounded stdout and stderr prefixes, lengths and SHA-256 digests. Its status records the reason capture ended (`timeout` or `capture-limit`). This preserves evidence from both endpoints when a stream fails mid-transfer.


Each role obligation requires a case with an assertion on a candidate observation. A separate reference or fixture-only observation can provide additional evidence within that case. Contract, suite and binding documents reject duplicate JSON members. Finish or cancel all live processes before the runner changes fixtures or builds a derived package.

The Cargo provider starts with a fresh environment and a private target directory. By default it forwards `PATH`, `HOME`, Cargo and rustup home, rustup toolchain, temporary directory, Apple SDK and deployment target, developer directory, and the self-hosted runner execution identifier. Declare other build variables in the deployment binding; ambient `RUSTFLAGS` and compiler wrappers are omitted.
