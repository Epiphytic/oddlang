# Working on Oddlang

Oddlang explores whether a program can live in a hierarchy of ontologies. A domain model describes entities and invariants, a behavior model defines executable operations, and target overlays map stable concepts to native code, storage and wire formats. The long-term aim is to change one semantic model, query what depends on it, and deterministically rebuild the affected artifacts. The original Gemini conversation also explored portable ownership semantics, a concise authoring language and reviewed, locked LLM-assisted lowering. These are research directions. The first experiment is a two-version ledger written in Rust.

Portability means sharing versioned data and API contracts among native backends, frontends, CLIs and databases. Use one workspace contract lock for a coordinated monorepo and independent pins for external consumers. Keep conformance examples usable with the consumer’s own tools. Oddlang credits [ggen](https://github.com/seanchatmangpt/ggen) for inspiring its approach to routine schema and code projections.

## Start here

- Read the [ledger design](docs/superpowers/specs/2026-11-25-ledger.md) for the current semantics, scope and success criteria. The original chat is available in the author's local PDF export named in the work graph. The design captures the agreed prototype for anyone working from a fresh clone.
- Follow the [implementation plan](docs/superpowers/plans/2026-11-25-ledger.md) for task details, fixtures and verification commands.
- Read the [HTTP conformance design](docs/superpowers/specs/2026-11-25-http-conformance.md) and [phased plan](docs/superpowers/plans/2026-11-25-http-conformance.md) for the shipped HTTP implementation.
- Use the [WebAssembly, Rust round-trip and Marmish plan](docs/superpowers/plans/2026-11-25-wasm-rust-marmish.md) for the seven phase gates and their compatibility claims. The [Marmish qualification report](docs/design/marmish-qualification.md) gives reproduction commands, the scope of the two regenerated Rust files and the outstanding platform and language obligations.
- Use the [basic-command interoperability gate](docs/superpowers/plans/2026-11-26-basic-command-interop.md) to decide Marmish compatibility for basic commands. Require both mixed client/server directions on one platform, isolated disposable identities and verified cleanup.
- For the whole-project recovery experiment, use the [whole Marmish plan](docs/superpowers/plans/2026-11-25-whole-marmish.md) and the [current workspace integration plan](docs/superpowers/plans/2026-11-26-public-api-convergence.md). Cite the exact workspace lock and native receipt when reporting public imports, original test counts or CLI coverage. Count only observations from the cited workspace.
- Consult the [process vocabulary](docs/design/process.ttl) and [work graph](docs/design/work.ttl) for decisions, review findings, dependencies, progress and evidence. These describe work on Oddlang. The [ledger core contract](docs/language/ledger-core.md) defines the prototype's executable vocabulary.

## Author modular application libraries

When authoring Oddlang applications, coding agents should default to small libraries organized around a cohesive public contract. Give each library explicit inputs, outputs, errors, configuration and effects. Keep application dispatch, lifecycle and inter-library routes in the application graph. Import existing package implementations by their public interfaces.

Keep compiler and backend code reusable across applications. Put product names, policies, package paths and diagnostics in the consuming application's graph or deployment binding. Keep portable graph validation independent of any language, operating system or package manager. Place Rust emission and platform effects in separate modules and exercise reusable compiler features with an unrelated consumer fixture. Marmish is a downstream qualification application.

## Recover portable contracts from existing software

The authoritative ontology describes the software's contract-level structure and behavior. Use stable identities for components, interfaces, roles, data types, dependencies between contracts, and operations. Record preconditions, state transitions, named errors, wire rules, and observable effects as applicable. Recover these facts from source, interfaces, tests, and observed behavior. Keep provenance and identify any facts that still need review or evidence.

A target can generate or implement the same contract using its own language, framework, libraries, and compiler. Require deterministic checks against shared, independently established expectations. Scope compatibility to the declared boundary and role. For a drop-in binary, include its applicable ABI, CLI, wire protocol, or platform requirements. Contract-required bytes such as fixed wire tags are part of that boundary. Source equality and binary checksum equality serve provenance or build reproducibility checks when explicitly required.

Use [the contract recovery decision](docs/design/contract-recovery.md) when choosing what to recover and how to qualify a replacement.

## Build conformance into every contract

Every normative ontology declaration creates a conformance obligation for each implementation role it applies to. When an application declares support for a feature and role, derive its required checks deterministically from the pinned contract and its conformance rules. Derive cases such as numeric boundaries, omitted required fields, named errors and observable state changes. When a check cannot be derived, require an author-supplied portable scenario or report the obligation as uncovered.

Publish language-neutral cases and expected outcomes with the contract. Derive expectations from specified semantics or an independent oracle so implementations that share a generator can still expose the same wrong result. Let each consumer run the cases with native tools, including languages for which Oddlang has no generator. Report evidence and gaps by contract release, stable declaration IRI and role so impact queries can identify which checks to rerun.

Start with HTTP and use the same obligation model for additional protocols. Protocol bindings specify how to exercise and observe a case. Project-owned target overlays can select libraries or guide native adapter authoring. Verify each adapter against the shared expected outcomes. A Rust backend and TypeScript and Go clients can each prove conformance for the roles they declare.

For Rust-to-Oddlang recovery, follow the [portable Rust recovery plan](docs/superpowers/plans/2026-11-25-portable-rust-recovery.md). Keep source structure independently auditable, record observable rules in the portable contract, and attach language idioms and library/version hints to stable IDs in the target overlay. For each claimed drop-in role, record caller-required native types, signatures and traits in its binding and verify them with native callers. Follow the [native idioms and role-specific requirements](docs/design/contract-recovery.md#native-idioms-and-role-specific-requirements) when classifying a recovered fact.

## What the prototype must demonstrate

1. **Structure and impact.** Generate a checked Rust account and a PostgreSQL table from the same domain model. Show that both enforce identical balance bounds. Query dependencies across local imports and compare the authoring and traversal cost with stable-ID TOML before investing further in RDF.
2. **Behavior.** Specify transfer semantics before building either executor. Compare the interpreter and compiled Rust with an independent ledger oracle on full state and named errors, including randomized boundary cases.
3. **Evolution.** Diff stable field identities, migrate populated v1 rows, and read saved v1 Avro events into checked v2 accounts. Exercise the rename, reader alias and historical CAD backfill. Verify a real Rust → PostgreSQL → Avro round trip.

Use Rust for the compiler, CLI, interpreter, generated execution target, tests and demo. Preserve deterministic bytes and diagnostics across equivalent graphs. Follow the plan's locked offline build and PostgreSQL setup when implementing the ledger.

## Maintain the design record

**Required for LLMs and other coding agents.** Whenever you add a feature or make any project change, update the Oddlang work ontology in the same change. This includes fixes, refactors, documentation, tests, configuration and changes to plans or status. Update the relevant facts in `docs/design/work.ttl` before handing off the work. Reuse existing records where they fit and link verification evidence for completed work. Update `docs/design/process.ttl` when the shared vocabulary itself changes.

Use stable identifiers under `urn:oddlang:work:`. Keep the reusable classes and predicates in process.ttl and project facts in work.ttl. The plan owns detailed acceptance steps. The graph owns task relationships and status. Git preserves earlier revisions.

- For new work, add a named task with a label, milestone, source, acceptance condition and one status. Link prerequisites with `p:dependsOn`. New implementation tasks start as `p:planned`. Add the corresponding plan checkbox when the scope changes.
- When starting a task, set it to `p:active`. For blocked or deferred work, use `p:blocked` or `p:deferred` and record the reason. When verification succeeds, link an artifact containing the result with `p:evidence`, set `p:done` and check the plan item in the same change. A design revision proves a documentation change. Runtime claims require runtime evidence.
- Record a review concern as a finding with its source. Link each task that addresses it. Record design choices with rationale and source. When a decision changes, link the replacement to the earlier decision using `p:supersedes` and revise the human-readable design.
- Parse both Turtle files and run the [ready-work query](docs/design/ready.rq) after changing dependencies. It lists planned tasks whose transitive prerequisites are complete. With Apache Jena installed, run the following from the repository root.

```sh
arq --data docs/design/process.ttl --data docs/design/work.ttl --query docs/design/ready.rq
```

## Semble Code Search

Use `mcp__semble__search` to locate implementations by intent or name. Pass the repository root and choose `content: docs` for prose, `config` for configuration, or `all` for a mixed search. Navigate directly to the returned file and line and read the relevant definition before editing. Use `mcp__semble__find_related` with a file and line for similar code. Use grep only when every occurrence of a literal is needed.

The CLI fallback supports the same workflow. If the executable is unavailable, use `uvx --from "semble[mcp]" semble`.

```sh
semble search "load the typed domain model" . --max-snippet-lines 10
semble search "ledger compatibility criteria" . --content docs
semble find-related src/model.rs 42 .
```

## Finish a branch

After successful verification, push the feature branch and create a pull request against its base branch. Leave merging to the user. Present integration options only when push or PR creation is impossible or the user requests a different outcome.

Remove task-created worktrees and temporary files as soon as their last consumer finishes. After a PR merges, remove its remaining worktrees and temporary artifacts, then delete its local and remote feature branches after verifying their tips belong to the merged work. Preserve active work, local edits and commits added after the merge.

After cleanup, run `git worktree list --porcelain` in each participating clone. Check the listed paths and task scratch directories for stale checkouts from earlier runs, remove unused ones and verify the final inventory. Use `git worktree remove` for linked checkouts. Preserve any needed local changes before removal and confirm that shared build directories and caches have no other consumers.

## OntoGPT ontology authoring skills

The [four OntoGPT skills](skills/OntoGPT-README.md) are vendored from [OntoGPT revision b8f3dee](https://github.com/monarch-initiative/ontogpt/tree/b8f3dee7ea7c315a9be892b30a6a263ac4f1e873/skills) under its [BSD license](skills/OntoGPT-LICENSE). Use the template-selection and authoring guides when defining extraction inputs. Record the root, field cardinalities, literal types and identifier namespaces, and test a known example before applying a template broadly. Keep extraction candidates and their source evidence available for review before promoting them into a pinned contract. The upstream helpers run in OntoGPT's own environment.
