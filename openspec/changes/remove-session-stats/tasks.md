# Tasks: Remove Session Stats

## 1. Remove UI Components

- [ ] 1.1 Delete `src/ui/panels/session.rs` file
- [ ] 1.2 Remove session module from `src/ui/panels/mod.rs`
- [ ] 1.3 Delete `src/ui/session_viewmodel.rs` file
- [ ] 1.4 Remove session_viewmodel module from `src/ui/mod.rs`

## 2. Remove Database Code

- [ ] 2.1 Remove `SessionStats` struct from `src/data/database.rs`
- [ ] 2.2 Remove `get_session_stats()` method from `src/data/database.rs`
- [ ] 2.3 Remove `SessionStats` tests from `src/data/database.rs`

## 3. Remove Config Code

- [ ] 3.1 Remove `show_session_panel` field from `src/data/config.rs`

## 4. Update Main Integration

- [ ] 4.1 Remove session viewmodel initialization from `src/main.rs`
- [ ] 4.2 Remove SessionPanel creation and registration from `src/main.rs`
- [ ] 4.3 Remove any unused imports in `src/main.rs`

## 5. Update Module Exports

- [ ] 5.1 Remove `SessionStats` re-export from `src/data/mod.rs`
- [ ] 5.2 Remove `SessionStats` public export from `src/lib.rs`

## 6. Delete Spec Files

- [ ] 6.1 Delete `openspec/specs/session-stats/` directory
- [ ] 6.2 Delete `openspec/specs/session-panel/` directory

## 7. Update Documentation

- [ ] 7.1 Remove session stats references from `docs/architecture/data-flow.md`
- [ ] 7.2 Remove session stats references from `docs/architecture/components.md`

## 8. Verification

- [ ] 8.1 Run `cargo check` to verify no compile errors
- [ ] 8.2 Run `cargo test` to verify tests pass
- [ ] 8.3 Run `cargo clippy` to check for warnings
