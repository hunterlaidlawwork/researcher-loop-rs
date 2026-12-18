## Summary

<!-- What changed and why, in two or three sentences. -->

## Type

- [ ] Bug fix
- [ ] Feature
- [ ] Source/BluePages catalog update (verified date: YYYY-MM-DD)
- [ ] Docs / tests only

## Checks run

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --locked --all-targets -- -D warnings`
- [ ] `cargo test --locked`
- [ ] `RUSTDOCFLAGS='-D warnings' cargo doc --locked --no-deps --document-private-items`
- [ ] `sh -n install.sh` and `sh -n examples/demo.sh`
- [ ] `docs/img/hero.png` regenerated if CLI output changed

## Free-only and provenance checklist

- [ ] No paid API, no x402 payment path and no `PAYMENT-SIGNATURE` header was added
- [ ] Paid/listing-token BluePages refusals are still skipped with a note
- [ ] Dataset rows remain extractive (title + abstract/snippet only), bounded to 1500 chars, with `source_url`
- [ ] No key values, `.env` contents or private paths in the diff, tests, docs or screenshots
- [ ] Tests use local fixtures only; no live network in tests

## Notes for reviewers

<!-- Trade-offs, follow-ups, anything you could not verify. -->
