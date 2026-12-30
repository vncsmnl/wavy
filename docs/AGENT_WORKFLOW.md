# Agent workflow

| Agent | Owns | Does not |
|---|---|---|
| Orca | Tasks, dependencies, integration, evidence, phase reports | Change an approved decision |
| Claude (Opus) | `src-tauri/`, migrations, Rust tests, backend fixes | Edit `src/` |
| Antigravity (Neon) | `src/`, styles, accessibility, widget and panel, frontend fixes | Put rules in TypeScript |
| Codex (Astra) | Architecture, science and concurrency review; test cases | Change code without an explicit task |
| User | Approves architecture, contracts and each phase | |

Shared files (`locales/*.json`, the contract in `ARCHITECTURE.md`, contract fixtures) have one owner per task, named in the task.

## Task cycle

1. Orca writes the task: goal, files owned, contract touched, checks required, what is out of scope.
2. The author works on one branch, with small commits in English.
3. The author runs the checks and attaches their output.
4. Codex reviews. Findings name file, line, failure and severity.
5. **The author fixes their own findings.** Codex confirms.
6. Orca merges, then tests the real path: tray → command → database → interface.

Tasks run in parallel only when they own different files. A contract change merges alone and first.

## Changing a decision

Write the evidence, impact and alternative. The user decides. Until then the approved decision stands.

## Definition of done

- `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, TypeScript check and frontend build pass.
- The relevant rows of [ACCEPTANCE_CRITERIA.md](ACCEPTANCE_CRITERIA.md) have evidence, with system and version.
- Both languages are present. No user-facing text sits in code.
- What was not tested is written down. Compiling is not evidence.

## Before the repository becomes public

Keep `docs/analysis/`, `docs/ui/`, `.impeccable/`, `PROMPT.md`, `PROMPT.original.md` and `PRODUCT.md` out. They are internal, in Portuguese, and contain local paths. Check the first commit for secrets and personal data.
