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
