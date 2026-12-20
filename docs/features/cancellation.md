# Exit codes, cancellation and recovery

Distinguish invalid input, failed checks, interruption and incomplete work before retrying.

Each JSON invocation returns one object and a newline. `request_id` correlates replies. A different destination is required even if you repeat an ID.

| Exit | ok | passed | Action |
| --- | --- | --- | --- |
| 0 | true | true | Continue with the checked inputs or outputs. |
| 1 | false | null | Inspect `error.code` for runtime, cancellation or incomplete verification. |
| 2 | false | null | Correct the request or file path. Read `error.field` when present. |
| 3 | true | false | Review `diagnostics` for geometry, projection or integrity failures. |

`plan` reports an existing destination as a blocker. A write or a `run` preview with that path returns `OUTPUT_EXISTS`. On Ctrl+C the CLI requests cooperative cancellation. A handled cancellation returns `CANCELLED`. If the response is missing or contradicts the exit code, inspect the destination and check the manifest before retrying.

[Check a result](check.md) · [Read the manifest](manifests.md) · [All features](../usage.md)
