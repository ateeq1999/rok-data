# 10: Templates formatted, LF enforced

Spec: `docs/specs/starter-feedback.md`

**What to build:** every template file is formatted with the pinned `dart format` and Prettier versions, the gates fail on an unformatted template file, and every Template ships `.gitattributes` with `* text=auto eol=lf`.

**Blocked by:** grpc-api-template/08 (the gRPC Template shipped)

**Status:** blocked (rok-templates half done 2026-12-01: every Template ships the `.gitattributes`; the mobile App is `dart format`-clean; the mobile, web and desktop gates fail on an unformatted file; each App's own-crate imports sit in a group of their own, so a renamed project's imports stay in order. Left for rok-data, after a release carrying it: a longer project name pushes some renamed lines past rustfmt's width, so `init` should run `cargo fmt` once it has renamed (a Monorepo named `zebra-works` shows ~100 diffs; `shop` and every single-app template show none); and the Dart emitter's output is not `dart format`-clean)

- [ ] Running the formatters on a fresh project changes nothing
- [x] Each Template has the `.gitattributes`
