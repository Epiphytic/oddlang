# Control-flow applications

A control application describes how each executable starts, chooses operations, and passes information through a package-owned context. Each entry identifies its context factory and first node. Nodes belong to digest-pinned libraries and have stable IRIs, so a library can be reused across executables or applications.

## Graph and libraries

An `oddlang-control-application-v1` document contains `entries` and `imports`. Each import supplies a relative `path` and the lower-case SHA-256 of that file. Place imports beneath the graph directory. An entry declares its unique `id`, `factory` operation IRI, first node in `entry`, and an optional list of data IRIs in `provides`. These data are available immediately after the factory returns.

An `oddlang-control-library-v1` document exports a nonempty `nodes` array. Every node has a unique `id`, an `operation` IRI and a `kind`. Optional `reads` and `writes` identify data consumed and produced in its context.

| Node kind | Edges | Behavior |
| --- | --- | --- |
| `effect` | `next` | Call the operation. On success, continue at `next`. On error, terminate the entry with the operation’s exit status. |
| `branch` | `yes`, `no` | Call the predicate and follow the edge for its result. |
| `return` | None | Call the terminal operation and return its exit status. |

For example, a sensor library can export this node as part of its `nodes` array.

```json
{
  "id": "urn:sensor:node:select-display",
  "kind": "branch",
  "operation": "urn:sensor:operation:warn-if-hot",
  "reads": ["urn:sensor:data:reading"],
  "yes": "urn:sensor:node:display-warning",
  "no": "urn:sensor:node:display-reading"
}
```

The checker follows each entry independently. Each read must already be provided by the factory or written on every path into the node. Writes from a predicate become available on both outgoing edges. When two paths meet, a downstream node can rely on their common facts. A provider is responsible for honoring its declared reads and writes. Check this behavior with independent conformance tests.

All edge targets must exist. Each node must be reachable from at least one entry. The control graph is acyclic and terminates at a return node or an effect failure, assuming individual package calls return. The checker enforces one callable signature per operation in each factory context. Separate entry factories may use distinct native context types.

## Rust binding

An `oddlang-control-rust-v1` overlay binds each entry IRI to a unique executable name via `entries: [{"id": "...", "binary": "..."}]`. Each operation, including every factory, requires one mapping of the form `{"operation": "...", "path": ["crate_name", "module", "function"]}`. Supply these in the overlay’s `functions` array, or put arrays of the same mappings in digest-pinned files listed in `imports`. Overlay imports resolve beneath the overlay directory. Duplicate operations across files fail validation.

| Use | Public Rust signature |
| --- | --- |
| Factory | `fn() -> Context` |
| Effect | `fn(&mut Context) -> Result<(), std::process::ExitCode>` |
| Branch | `fn(&mut Context) -> bool` |
| Return | `fn(&mut Context) -> std::process::ExitCode` |

Cargo owns package and version selection. The generated caller gives each bound function an explicit function-pointer signature, and Rust infers the entry’s context type from its factory. The compiler emits only nodes reachable by that entry.

```sh
oddlang application check graph.json
oddlang application inspect graph.json
oddlang application build rust graph.json rust.json generated
```

Inspection returns a portable `oddlang-control-report-v1` with entries, nodes, edge targets, data IRIs and per-entry reachability. Building creates a fresh directory containing `bin/<binary>.rs` per entry. A Cargo manifest can point each `[[bin]]` at its generated file.

For library requirements, Wasm placement and deterministic build inputs, see the [Rust assembly contract](rust-assembly-contract.md).
