## 1. Fix Hot Path Panic

- [x] 1.1 Replace `expect()` on line 1230 in `main.rs` with `.max(0) as u32` defensive conversion

## 2. Document Regex Intent

- [x] 2.1 Replace 10 `.unwrap()` calls in `log_parser.rs` lazy_static block (lines 108-170) with `.expect("invalid regex")`

## 3. Verification

- [x] 3.1 Run `cargo clippy` to verify no new warnings introduced
- [x] 3.2 Run `cargo test` to verify all 297 tests still pass
