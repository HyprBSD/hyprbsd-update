# Contributing to hyprbsd-update

Bug reports, fixes and new features are welcome. Open an issue or a pull request on GitHub,
against `main`. For a security problem, don't open an issue: see [SECURITY.md](SECURITY.md).

A bug report helps most with the FreeBSD version (`freebsd-version -ku`), the versions of
hyprbsd-update and hyprbsd (`pkg info hyprbsd-update hyprbsd`), what you did and what happened,
and the update's log, `/var/log/hyprbsd-update.log` (readable by root).

## Before a pull request

- `make check` and `make deny` pass. GitHub runs rustfmt's check, cargo-deny and `make check`
  on FreeBSD on every push and pull request (`.github/workflows/check.yml`).
- A change in behaviour comes with a test that fails without it.
- Code is formatted by `cargo fmt` (`rustfmt.toml`) and clean under clippy with warnings denied.
  Comments say what the code does, briefly.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/):
  `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:` and the rest. The changelog is made
  from them with git-cliff (`cliff.toml`), which leaves out any other commit.

Contributions are under the BSD-2-Clause licence, as the rest of hyprbsd-update (`LICENSE`).

## The update's events

The window reads the events `hyprbsd update -m` prints (README, "The update's events"), which
hyprbsd's `libexec/hyprbsd/update`, `update-events.sh` and the helpers `src/protocol.rs`'s module
documentation lists write. A change to an event's
form, or a new event the window must understand, is a new version: `VERSION` in `src/protocol.rs`
and hyprbsd's `HYPRBSD_UPDATE_PROTOCOL` change together, and HyprBSD's `hyprbsd-update` port
takes the window's release that reads it.

## Releases

A release is a tag, `v` and the version in `Cargo.toml`'s `[package]`, for example `v0.2.0`,
with its source tarball attached. It needs `git-cliff` (FreeBSD's package):

1. Set the version in `Cargo.toml`, run `cargo update --workspace` so `Cargo.lock` has it, then
   `make check` and `make deny`.
2. Add the release to the changelog, commit it with the new version, then tag it:

   ```
   git cliff --unreleased --tag v<version> --prepend CHANGELOG.md
   git commit -m "chore(release): prepare for v<version>" Cargo.toml Cargo.lock CHANGELOG.md
   git tag -a v<version> -m "hyprbsd-update <version>"
   ```

   The first release makes `CHANGELOG.md`: `-o CHANGELOG.md` in place of
   `--prepend CHANGELOG.md`, and `git add CHANGELOG.md` before the commit. Then `git status`
   shows nothing to commit, and `git show v<version>:Cargo.toml` has the new version.
3. Push `main` and the tag, and wait for GitHub's checks to pass.
4. `make dist` makes `target/hyprbsd-update-<version>.tar.gz` from the tag. Make the tag's
   GitHub release with that tarball attached and `git cliff --latest --strip header` as its
   notes.

The port fetches that tarball, so it must not change once the release is out: a fix is a new
version.
