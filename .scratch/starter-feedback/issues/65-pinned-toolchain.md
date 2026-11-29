# 65: A pinned toolchain in every template

Spec: `docs/specs/starter-feedback.md` (Bugs found building on it)

**What to build:** every template ships `rust-toolchain.toml` pinning the stable channel the gates test (with `clippy` and `rustfmt`), so a new lint reaches a project only when a rok-templates release moves the pin. `rust-version` stays the declared minimum. rok-templates' CI runs the gates on the pinned toolchain, keeps its minimum-version check, and a test checks the pin matches what CI installs.

**Blocked by:** grpc-api-template/08 (the gRPC Template shipped)

**Status:** done (rok-templates `spec/starter-feedback`, PR #19; the pin is Rust 1.99, the minimum stays 1.94)

- [x] Each Template (and the Monorepo root) has `rust-toolchain.toml`
- [x] CI's gates use the pinned toolchain; the pin and CI agree (test)
- [x] The template READMEs say how to move it
