# Developer Guide

This guide explains the contributor workflow for the generated rstest-xfail
project.

## Normative references

Read
[terms of reference](terms-of-reference.md), [technical design](xfail-design.md),
and [roadmap](roadmap.md) before changing rstest-xfail architecture or
delivery scope. These documents define the problem boundaries, expected-failure
classification model, `rstest-bdd` ownership handoff, and implementation
sequence.

## Expected-failure classification and harness mapping

This section describes the planned version 1 contract. The three crate roots
are placeholders, so none of these types or operations exist yet; roadmap 1.2.x
implements the core and roadmap 2.1.x the macro adapter.

The core crate owns classification; adapters own harness mapping. Raw body
observations are converted to a `BodyOutcome`, the configured `XfailPolicy`
normalizes it to XFAIL, XPASS, or an unexpected failure, and the adapter turns
that classification into a harness result. Classification never reads the
strictness setting, so every adapter can rely on the same `XfailOutcome` and
report its state independently of exit status.

The mapping for the version 1 policy is:

- XFAIL: emit a diagnostic that includes `XFAIL` and the reason, and return
  normally.
- Strict XPASS: panic with `XPASS` and the reason.
- Non-strict XPASS: emit the same XPASS diagnostic and return normally. The
  harness may hide output from successful tests, so this is best effort.
- Unexpected failure: panic with the reason, the observed detail, and the
  policy mismatch under both strictness settings.

Strictness stays local to one marker in the macro surface. `strict` defaults to
`true`, and the macro's only route to non-strict is `strict = false` on that
marker; there is no global, workspace, or environment override. An adapter that
builds a policy through the core API chooses strictness programmatically for
its own surface, which is a deliberate code-level choice rather than a
configuration switch. The internal contract to preserve is:

- An omitted `strict` and `strict = true` are indistinguishable.
- Switching to non-strict changes only the XPASS harness result; XFAIL and
  unexpected failure keep theirs.
- No failure-mode or message mismatch ever becomes a success.

`rstest-bdd` and any other downstream adapter depend on `rstest-xfail-core`,
not on the procedural macro. They reuse the classification and may report an
XPASS even when a non-strict adapter lets the surrounding scenario succeed.
Tests for the mapping belong at three levels: core policy construction and
classification tests with `rstest` tables, macro tests for the omitted and
explicit `strict` forms, and end-to-end child test processes that observe exit
status for strict XPASS, non-strict XPASS, and both mismatch cases.

See [ADR 0003](adrs/adr-0003-strict-xpass-default-and-non-strict-policy.md) and
sections 6 and 11-12 of the [technical design](xfail-design.md).

## Local Workflow

### Workspace layout

The repository is a Cargo workspace with three member crates under `crates/`:

- `rstest-xfail-core` — the pure domain core. It must never depend on the
  sibling crates or on procedural-macro tooling (constraint D1).
- `rstest-xfail-macros` — the procedural-macro crate implementing `#[xfail]`.
- `rstest-xfail` — the facade that re-exports the public surface for users.

`cargo` operates across all members by default. Target one crate with
`-p <crate>` (for example `cargo test -p rstest-xfail`). `clippy.toml` disallows
`std::env::set_var`, `remove_var` and `set_current_dir`, because a test that
changes the process-wide environment or working directory forces the runner to
serialize tests; inject an environment object, pass a directory in, or isolate
the change to a child process with `Command::env` and `Command::current_dir`.
Do not suppress these entries for in-process test mutation. Lint and dependency
policy are inherited from `[workspace.lints]` and `[workspace.dependencies]` in
the virtual root manifest. Each member manifest opts in key by key rather than
wholesale: `[lints] workspace = true` inherits the lint policy, and the package
fields and dependencies that the workspace owns are written
`version.workspace = true`, `edition.workspace = true`, and
`rstest-xfail-macros.workspace = true`. Fields the member owns outright are
written as ordinary keys, so a dependency or package field is inherited only
where the member names it explicitly.

Use `make all` as the public entrypoint for formatting, linting, and tests.
`make lint` runs rustdoc, Clippy, and Whitaker. `make test` prefers
`cargo nextest run` and falls back to `cargo test` when cargo-nextest is not
available. `make audit` derives the Rust workspace root with `cargo metadata`,
logs workspace member manifests, and runs `cargo audit` once from the workspace
root. `make coverage` uses `cargo llvm-cov` with `lld`.

The test suite runs once per pull request, in `ci.yml`'s coverage step. That
step runs the same tests `make test` runs except the doctests, which
`build-test` runs in a step of its own with
`cargo test --doc --workspace --all-features`. The repository used to carry an
`act-validation.yml` workflow that ran `make test WITH_ACT=1`, but nothing reads
`WITH_ACT` and no test is gated on Act, so that workflow ran the whole suite a
second time and was removed. The crate declares no features, so `make test`'s
`--all-features` selects the same tests as the coverage run's default.
`tests/workflow_contracts/suite_runs_once_test.py` holds the split, reading
commands through `tests/workflow_contracts/suite_commands.py`.

### Build targets

`make build` and `make release` build the facade's library artefact through one
pattern rule, `target/%/$(TARGET)`. `TARGET` defaults to
`librstest_xfail.rlib`, so the artefacts are
`target/debug/librstest_xfail.rlib` and `target/release/librstest_xfail.rlib`.
The underscore matters: Cargo maps the hyphen in the `rstest-xfail` package
name to `_` in the artefact file name, and a `TARGET` that kept the hyphen
would name a file Cargo never writes.

The rule's only prerequisite is `FORCE`, and `FORCE` is declared phony. This is
what gives Cargo the freshness decision rather than Make. Without
`.PHONY: FORCE`, Make compares the timestamp of a file named `FORCE` against
the artefact's; an artefact that happens to be newer makes the target look up
to date and the recipe never runs, so the build silently stops happening.
Marking the *prerequisite* phony is safe — only marking the artefact itself
phony would break the implicit pattern match.

Both properties are pinned by
`tests/workflow_contracts/build_artefacts_test.py`, which runs the real recipes
against a scratch copy of the Makefile with a fake `cargo` on `PATH`, so a
regression fails there rather than being re-read.

## Tooling

LLVM is the default codegen backend: the estate standard dropped Cranelift,
with review due 14 May 2027 (see the
[concordat decision record](https://github.com/leynos/concordat/blob/main/docs/adrs/adr-0004-cranelift-is-not-part-of-the-rust-build-standard.md)).
The Cranelift selection in `.cargo/config.toml` is commented out. To opt in,
pass `--config 'profile.dev.codegen-backend="cranelift"'`; Cranelift does not
unwind, so no test may rely on a caught panic under it. An inherited
`CARGO_PROFILE_*_CODEGEN_BACKEND` can still select it. Every `rustflags` source
in `.cargo/config.toml` enables the parallel `rustc` frontend with
`-Zthreads=8`, and on Linux targets it also configures clang to link with
`mold` so debug builds link quickly. Cargo applies one `rustflags` source and
an assigned `RUSTFLAGS` replaces them all, so the Makefile restates both flags
as `STANDARD_RUSTFLAGS` for the targets that assign `RUSTFLAGS`. Release builds
assign an empty inherited `RUSTFLAGS` and coverage assigns its own, so neither
takes the standard flags. `tests/workflow_contracts/build_standard_test.py`
holds the configuration sources and those recipes to this. Coverage generation
uses `lld` because LLVM coverage tooling expects LLVM-compatible linker
behaviour.

Install `clang`, `lld`, `mold`, `python3`, and `cargo-audit` before running the
full generated workflow locally on Linux.

CI does not install the linkers with its own `apt-get` step. The `Setup Rust`
step in `.github/workflows/ci.yml` and `coverage-main.yml` passes
`install-mold: 'true'` and `install-clang-lld: 'true'` to the pinned
`leynos/shared-actions` `setup-rust` action, and `mutation-testing.yml` passes
the same two inputs to `mutation-cargo.yml`. Each installs `mold`, `clang`, and
`lld` on Linux and fails the job unless the tools resolve on `PATH`. The
actions set no linker flag, so `.cargo/config.toml` and the coverage step's
environment still choose which linker runs.

Whitaker is the df12 Productions opinionated lint suite used by `make lint`.
See the [Whitaker user's guide](whitaker-users-guide.md) for installation,
configuration, and local invocation details.

Whitaker builds on its installer-managed toolchain, which must not inherit the
development flags, so `make lint` runs it differently from Clippy. The command
is one `env` prefix that clears `CARGO_ENCODED_RUSTFLAGS` (which Cargo reads in
preference to `RUSTFLAGS`), assigns `RUSTFLAGS` the warning policy alone (an
unset value would leave Cargo reading the configuration's `rustflags`), sets
`CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm` to displace an inherited dev-profile
Cranelift selection (a per-package selection in Cargo configuration would still
take precedence), and sets `CARGO_UNSTABLE_CODEGEN_BACKEND=true`, which opts in
the temporary Cargo project where Dylint builds its driver and which cannot
discover the root `.cargo/config.toml`. The Concordat rule is the check for the
route.

Cognitive complexity is not gated by Clippy. Clippy's `cognitive_complexity`
scores code after macro expansion, so it counts branching a macro generated,
and neither `Cargo.toml` nor `clippy.toml` enables it. Whitaker's experimental
`macro_aware_cognitive_complexity` gates it at `max_complexity = 9`,
CodeScene's ceiling. `dylint.toml` opts in with
`[whitaker] experimental = ["macro_aware_cognitive_complexity"]`. Fix a finding
by extracting named helpers, never by raising the threshold.

### Development build footprint

The Concordat `rust-dev-build-footprint` rule keeps default development builds
small. `Cargo.toml` sets `incremental = false` and `debug = 0` in
`[profile.dev]`, which the test profile inherits, and `.cargo/config.toml` sets
`[unstable] embed-metadata = false`, the native Cargo setting for dated
nightlies from 2026-07-31; read the pin from `rust-toolchain.toml`, because
stable Cargo ignores the table. The trade-off is that a debugger sees no
source-level debug information or line tables in a default development build
and every rebuild recompiles whole crates. To debug, run with
`CARGO_PROFILE_DEV_DEBUG=true`; to rebuild incrementally, set
`CARGO_INCREMENTAL=1`.

Lading is the df12 Productions release helper for Cargo workspaces. See the
[Lading user guide](lading-users-guide.md) for version bumping, publication
planning, and workspace publishing workflows.

`rstest-bdd` is a behaviour-driven development extension to `rstest` that runs
Gherkin-backed tests through Rust's standard test infrastructure. See the
[`rstest-bdd` user's guide](rstest-bdd-users-guide.md) for fixture integration,
scenario bindings, and supported testing patterns.

### Spelling policy

Run `make spelling` to enforce en-GB-oxendict prose spelling and the shared
phrase corrections. It runs the pinned `typos-config-builder gate`, which
regenerates the tracked `typos.toml` from the shared estate dictionary and the
narrow repository policy in `typos.local.toml`. Edit the local policy, then run
`make spelling` and commit the regenerated file rather than changing generated
entries by hand. The builder refreshes its untracked local dictionary cache
only when the authoritative copy is newer. Bump the pin by changing
`TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile`.

### Security audit ignores

Security audit jobs may set `CARGO_AUDIT_IGNORES` for narrowly scoped RustSec
advisories that affect unused or tooling-only dependency paths. Keep each
ignore tied to a documented runtime impact analysis, and remove it when the
affected dependency leaves the graph or the project starts using the advised
runtime path.

### Workflow pins and Dependabot

Dependabot owns the upgrade of GitHub Actions and reusable workflows, including
calls into `leynos/shared-actions`. Contract tests that assert a caller's exact
commit SHA create a lockstep dependency: every time Dependabot opens a bump PR,
the test fails until a human edits the pinned constant to match. That defeats
the purpose of automated dependency updates and turns a routine bump into a
manual chore.

Contract tests may still verify the *shape* of a reusable-workflow caller. They
must not verify the specific SHA value.

- Do assert the workflow references the correct reusable workflow path.
- Do assert the ref is pinned to a full 40-character commit SHA, not a
  mutable branch such as `main` or `rolling`.
- Do assert the expected `on:` triggers, least-privilege `permissions:`, and
  the inputs the caller relies on.
- Do not hard-code the current SHA value as an expected string. Match it with
  a pattern instead.
- Do not fail a test purely because Dependabot bumped the pinned SHA.

```python
import re

SHA_RE = re.compile(r"^[0-9a-f]{40}$")

def test_uses_pinned_full_sha(caller_step):
    ref = caller_step["uses"].split("@")[-1]
    assert SHA_RE.match(ref), f"expected a 40-hex commit SHA, got {ref!r}"
```

If a workflow's behaviour genuinely depends on a feature only present from a
particular commit onwards, express that as a comment or a changelog note, not
as a test assertion on the SHA string.

### Coverage publication

Main owns both persistent coverage outputs, following concordat's CV-005 rule.
Pull requests measure coverage in `ci.yml` with `with-ratchet: 'true'` and
`publish-artefact: 'false'`, so they check the ratchet against the stored
baseline and do nothing else: no pull request uploads a report, runs
`cs-coverage`, receives `CS_ACCESS_TOKEN`, or contacts `codescene.io`.
CodeScene accepts an upload only for an analysed branch, which a pull request
head is not, and its check mode fails on every project whose coverage gates are
off. What the split takes off the pull request is the call to the service; the
CLI archive is already pinned by digest.

`.github/workflows/coverage-main.yml` is the one publisher. It runs on a push to
`main` and on dispatch, writes the ratchet baseline, and uploads to CodeScene
only when both hold:

- a `Check CodeScene token` step, whose sole command is
  `echo "available=${{ secrets.CS_ACCESS_TOKEN != '' }}" >> "$GITHUB_OUTPUT"`,
  reports the token as set; the expression is evaluated before the shell runs,
  so the step binds nothing;
- `github.ref == 'refs/heads/main'`, since a dispatch may name any branch.

The upload passes the token only as `access-token`, never through an `env`: the
upload action is composite and hands its step's `env` to the nested steps it
runs. The concurrency group is `${{ github.workflow }}-${{ github.ref }}` and
never cancels, so runs never overlap and, for triggered runs (push and
dispatch), uploads land in commit order and the newest baseline wins. A manual
"Re-run jobs" on an older `main` run is an operator action: it keeps its old
SHA and republishes that commit's coverage and baseline until the next push
supersedes it. Two gaps are known and accepted. A Dependabot pull request
merged by the automerge workflow with `GITHUB_TOKEN` fires no push, so it
publishes nothing until the next push to `main` (shared-actions #518). A
dispatch that replaces a pending push uploads the same or a newer commit, but
`generate-coverage` saves the baseline only on a push, so the baseline stays
one commit behind until the next push (shared-actions #518).

`make test-workflow-contracts` holds the rule by running
`cv005-contracts check`, the shared contract library in `leynos/shared-actions`
(`packages/cv005-contracts`), from a full commit named by `CV005_CONTRACTS_REF`
in the Makefile, then the pytest contracts in `tests/workflow_contracts/`. A
fix to the rules is therefore a pin bump. The target needs `uv`, which fetches
the Python 3.13 the library runs under, and `python3` 3.9 or newer to run the
vendored `scripts/uv_gate.py` helper. The helper (`UV_GATE`, overridable) finds
`uv` on `PATH`, selects the global uv cache and runs offline first with at most
one online attempt; a `uv` that reports only `Git operation failed` for a
source missing from the cache is not retried, so warm the cache once with
`uv tool run`. There is no `UV` override. The repository's one parameter is its
`repository` name in `.github/cv005.toml`. The library proves each clause
against breaching fixtures as well as against the real workflows: the
pull-request clauses run over every workflow a pull request can reach through
local `uses:` calls, the host and token clauses read every scalar in each
document, the upload condition is split on `&&` with any `||` refused, and
workflows are parsed with duplicate keys refused. What stays here is
`strict_loader.py` and `suite_commands.py`, which the suite-runs-once contract
reads through.

[`cv005_wiring_test.py`](../tests/workflow_contracts/cv005_wiring_test.py)
holds the local wiring: the pin is a full commit, the target runs the pinned
checker with `check --repository .` under Python 3.13, `.github/cv005.toml`
names this repository, `make all` includes the target, and CI runs it. The
decision is recorded in
[ADR 001](adrs/adr-0001-adopt-the-shared-cv005-contract-library.md).

## Consumer check

`[package.metadata.df12.consumer]` in `Cargo.toml` declares how the crate is
checked as a new dependant would use it: built from its packaged archive, at
`rust-version`, with freshly resolved dependencies. `consumer/canary.rs` is the
program the check builds and runs. It must use the public API and need no
network, credential or fixture.

The check is the `fresh-consumer` action in `leynos/shared-actions`; its README
describes every key. When a feature is added that enables an optional
dependency, or that holds `dependency/feature`, name it in the default set, in
a feature set or in `internal-features` with a reason.

CI runs the check in `.github/workflows/fresh-consumer.yml`, on every pull
request that changes more than documentation, and weekly, because a
dependency's release can break a consumer with no change here. A failed weekly
run raises an issue. The check is not required for merging.

## YAML lint

`make lint` runs `make yamllint` and `make actionlint` as prerequisites.
`make yamllint` runs `yamllint --strict` over every tracked `.yml` and `.yaml`
file, reading `.yamllint.yml`, which extends the estate base
`.yamllint-estate.yml` (a verbatim copy of the concordat canon; do not edit
it). The base ignores Helm chart templates (`**/charts/**/templates/`), so a
tracked file there is passed to yamllint but not checked, and a local `ignore`
in `.yamllint.yml` replaces that entry rather than adding to it. Run it from
the repository root, because yamllint resolves `extends` against the current
directory. `make actionlint` checks the GitHub Actions workflows, accepting the
runner labels in `.github/actionlint.yaml`, and runs ShellCheck over their Bash
and `sh` `run:` scripts when it is on `PATH` (it skips PowerShell steps).

Install the tools locally at the versions CI uses:
`uv tool install yamllint==1.38.0`, and the `actionlint` 1.7.12 and
`shellcheck` 0.11.0 release binaries (a package manager's builds can differ and
change what the lint reports). CI installs the same pinned versions with the
`install-yaml-lint` action of `leynos/shared-actions` before it runs
`make lint`. The `YAMLLINT` and `ACTIONLINT` variables name the commands when
they are not on `PATH`.
