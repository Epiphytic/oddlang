# Compiling a Rust project with Oddlang

A project is ready for deterministic assembly when its application decisions fit a supported graph, every operation maps to a callable library function, and Cargo can build those calls on the intended target. The inputs are a reviewed graph, a Rust binding and a locked Cargo package. The same inputs can be built offline with the dependencies already available. No LLM participates in generation or compilation.

## Who supplies what?

| Owner | Contribution | How to check it |
| --- | --- | --- |
| Application | Entry roles, dispatch, order of operations, values passed between libraries, failure paths and termination. Use stable operation IDs and digest-pinned graph fragments. | Oddlang validates the graph and reports its routes. Compare the modeled decisions with the original application. |
| Rust deployment | Bind every operation ID to a public Rust path and each control entry to its executable name. Supply a manifest with dependencies, features and binary paths, a Cargo lockfile and a target toolchain. | Oddlang validates binding coverage. Cargo and rustc resolve package names, target configuration, visibility and function signatures. |
| Native library | Implement algorithms, OS effects and data handling behind the bound functions. For a control graph, supply the context and honor each operation’s declared reads and writes. | Rust checks callable types. Independent tests check mutations, bytes, error handling, statuses and cleanup. |
| Oddlang | Load pinned imports, validate the graph, inspect routes and emit the entry-point Rust. The application Rust backend ships in the compiler. | Regenerate into two fresh directories with the same compiler and inputs and compare the emitted files. |

## Minimum library API

For exact argument dispatch, a source returns `Result<String, E>`, a guard returns `Result<(), E>`, and a transform takes the previous `String` plus one `&str` per configuration argument and returns `Result<String, E>`. The graph chooses diagnostics and exit codes. [Dispatch format and working example](application-assembly.md)

For multiple executables or lifecycle decisions, each control entry uses these public signatures. The context type can differ by factory. [Control graph and overlay schemas](control-application.md)

| Callable | Signature | Application behavior |
| --- | --- | --- |
| Factory | `fn() -> C` | Create the entry’s context. |
| Effect | `fn(&mut C) -> Result<(), ExitCode>` | Continue on success or terminate with the supplied status. |
| Branch | `fn(&mut C) -> bool` | Follow the declared yes or no edge. |
| Return | `fn(&mut C) -> ExitCode` | End the entry with the returned status. |

Bind a matching API directly. A private function, async operation or richer result can require a narrow public wrapper. Keep application decisions visible. For example, if a failed write should select another provider, the graph needs a branch that can express that choice. Binding the original main function as one terminal conceals it. The current control graph is acyclic and checks that every declared read has a producer on every incoming path. Long-running I/O and the actual contents of the context are library responsibilities.

## Two uses of Wasm

**Compiler extensions.** A registered generator, recovery provider or test observer supplies a component implementing the corresponding import-free WIT world. The registry identifies its role, capability and version and pins both component and input schema by SHA-256. The guest exchanges JSON through a byte-list function. Oddlang validates inputs and outputs, applies execution and memory limits and grants no WASI capabilities. [Provider contract](providers.md) · [Published WIT](../../contracts/providers/provider.wit)

**Application dependencies.** The current application overlay accepts Rust function paths. To call a Wasm component at runtime, supply a Rust library exposing one of the signatures above. That adapter owns component loading, digest verification, WIT linking, permitted host effects, resource limits, instance lifetime and trap mapping. A direct WIT-export binding in the application overlay remains a design goal. Marmish’s three-entry assembly currently calls native library functions. [Wasm contract profile](wasm-core.md) · [Application assembly plan](../superpowers/plans/2026-11-29-application-assembly.md)

## What can be LLM-assisted?

An author or LLM can recover boundaries from existing code, propose stable IDs, draft a graph or wrapper and suggest conformance cases. Review and commit the accepted outputs. Deterministic Rust importers also exist for specific recognized source profiles. A Cargo build alone cannot recover an arbitrary program’s complete application graph. [Example of a supported Rust import profile](rust-import.md)

For repeatable generation, pin the Oddlang revision, graph, overlay and imported fragments. For repeatable compilation, also pin the local library revision, Cargo manifest and lock, toolchain, target and build inputs. Path dependency contents come from the source checkout. Build scripts, native libraries, linker, timestamps and signing can affect executable bytes. A deterministic source projection and a matching archive digest answer different questions. For behavioral compatibility, test the exact packaged executables against independent expectations or an original binary. [Declarative conformance suites](testing.md)

## Reproduce the Marmish example

In a fresh checkout of the linked Marmish revision, set `ODDLANG` to the compiler executable built from Oddlang revision `6ba8b8e2704ca0b9715ea44b33826279c50f2ad8`. Run with the repository's pinned Rust toolchain. [Pinned assembly inputs and Cargo manifest](https://github.com/Epiphytic/marmish/tree/10368f9a2d7f8c751d5913460dab917728ff711d/oddlang/application/full)

```sh
cd oddlang/application/full
"$ODDLANG" application check flow.json
"$ODDLANG" application inspect flow.json
"$ODDLANG" application build rust flow.json rust.json generated
cargo build --locked --release --bins
```

Generation requires a fresh destination. The graph imports frontend and worker fragments, the overlay imports their Rust mappings, and Cargo builds three binaries from the generated entry points against the local marmish-native crate. Those native operations and their transitive dependencies remain ordinary Rust.
