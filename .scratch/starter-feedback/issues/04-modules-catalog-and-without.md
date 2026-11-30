# 04: Modules in the catalog, and `--without`

Spec: `docs/specs/starter-feedback.md` · workspace ADR 0033

**What to build:** the rok-templates catalog declares a Template's Modules (name, files per App, wiring points, the Modules each needs), and `rok init … --without <MODULE,…>` drops those files and wiring lines. The first Module is `api-keys`, end to end across the API and web Apps. An unknown Module, or one a kept Module needs, is a usage error. The gates build the default and the all-out combination.

**Decided 2026-11-29** (ADR 0033, amended):
- A Module's wiring lines sit inside its own `rok:module <name>` … `rok:end-module` fence.
- A kept Module keeps its fences.
- `api-keys`' tables move to their own schema file and migration.
- `rok init` regenerates the API document, the Clients and the route tree after dropping a Module.

**Order:** the rok-templates half comes first: the catalog API, the fences, `api-keys`' own schema files, and the gates. rok-data's `--without`, its usage errors and the regeneration step follow once a rok-templates release carries it.

**Blocked by:** grpc-api-template/08 (done)

**Status:** blocked (rok-templates half done 2026-11-30: `catalog::modules`, `catalog::files_without`, the `rok:module` fences, `api-keys`' own schema files, and gates for the default and all-out combinations. The rok-data half, `--without` with its usage errors and the regeneration step, waits on a rok-templates release carrying it)

- [ ] `--without api-keys` scaffolds a project that compiles and passes its tests
- [ ] Unknown and needed-by-another Modules are usage errors naming them
- [x] Gates: default and all-out combinations green
- [ ] Glossary, CLI reference and guide describe Modules
