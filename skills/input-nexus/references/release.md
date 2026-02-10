# Release Checklist (crates.io)

Use this when publishing a new `input-nexus` version.

## 1. Prepare

1. Update `Cargo.toml`:
   - Bump `version = "x.y.z"`
   - Ensure `license`, `repository`, `description`, `readme`, `rust-version` are set
1. Run quality gates:
   - `cargo fmt --check`
   - `cargo test`
   - `cargo clippy --all-targets`
1. Check packaging contents:
   - `cargo package --list`

## 2. Publish

1. Dry run:
   - `cargo publish --dry-run`
1. Publish:
   - `cargo login <CRATES_IO_TOKEN>` (once per machine)
   - `cargo publish`

## 3. Tag + Push

1. `git tag -a vX.Y.Z -m "input-nexus vX.Y.Z"`
1. `git push --tags`

If port 22 is blocked, use SSH over 443:

```bash
git remote set-url origin ssh://git@ssh.github.com:443/flattoride/input-nexus.git
GIT_SSH_COMMAND='ssh -i ~/.ssh/id_ed25519_personal -o IdentitiesOnly=yes' git push --tags
```

## 4. Verify

- `curl -s https://crates.io/api/v1/crates/input-nexus | head`
- Ensure `max_version` matches your release and the README renders correctly.

