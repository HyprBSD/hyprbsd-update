# hyprbsd-update

![CI](https://github.com/HyprBSD/hyprbsd-update/actions/workflows/check.yml/badge.svg?branch=main)
![FreeBSD](https://img.shields.io/badge/FreeBSD-ab2b28?logo=freebsd)
![License](https://img.shields.io/github/license/HyprBSD/hyprbsd-update)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-ffdd00?logo=buymeacoffee)](https://buymeacoffee.com/sheridans)

[HyprBSD](https://hyprbsd.org)'s updates in a window. It runs `hyprbsd update` and shows what the
update would install, upgrade and remove, asks before anything is installed, and shows pkg's
progress and how the update ended: the boot environment to go back to, the new kernel's, and any
restart the update asks for. While packages are being installed the window can't be closed.

It also moves the system to FreeBSD's next release with `hyprbsd upgrade`: it shows the upgrade's
two questions with what each says, its progress, and the restart that starts the new release.

It runs as you. The update and the upgrade run as root through pkexec, so it asks for your
password through HyprBSD's polkit agent.

## Install

It comes with HyprBSD, which builds it from this repository's releases. It needs HyprBSD's
`hyprbsd` package, whose `libexec/hyprbsd/update -m` and `upgrade -m` it runs from LOCALBASE,
where that package installs them (`HYPRBSD_PREFIX` names another place, such as a hyprbsd
checkout).

## Usage

- **From the bar:** the update icon.
- **From the HyprBSD menu:** Update.
- **`hyprbsd-update`** opens the window and runs the update.
- **`hyprbsd-update --next <release>`** runs the update, then offers the move to that release
  (major.minor) once the update has ended well and asks for no restart.
- **`hyprbsd-update --upgrade <release>`** runs the upgrade to that release.
- **`hyprbsd-update --protocol`** prints the version of the events it reads.

## The events

`hyprbsd update -m` and `hyprbsd upgrade -m` print their output with events among it: lines
starting `@@` that the window reads, every other line being the run's own words. The events are
versioned. The first must be `@@protocol 2`; with another version, or another event before it, the
window shows that it doesn't match this system's hyprbsd, offers no answer, and ends the run's
input, so a question it asks is answered no.

Version 2's events:

| Event | Meaning |
|---|---|
| `@@protocol 2` | The version of the events that follow |
| `@@phase text` | What the run is doing now |
| `@@plan pkg`, `@@plan update` | A plan starts: pkg's own update, or the update |
| `@@plan prepare release`, `@@plan start release` | The upgrade's questions: whether to prepare the release, then whether to start it at the next restart |
| `@@change<TAB>kind<TAB>name<TAB>old<TAB>new<TAB>repository` | A package the plan changes; kind is install, upgrade, downgrade, reinstall or remove; `-` for no version |
| `@@kernel<TAB>install\|remove<TAB>name<TAB>version` | A kernel package moved in a new boot environment |
| `@@removes names` | The packages the update removes |
| `@@ask question` | A question, answered with `y` or `n` on the update's standard input |
| `@@be name` | The boot environment that holds the system as it was |
| `@@pkg-updated` | pkg's own update is installed |
| `@@notes` | The update's closing lines start |
| `@@run` | A pkg run starts; its steps count from 1 again |
| `@@step fetch\|install\|remove n total name` | One of pkg's numbered steps |
| `@@kernel-be name` | The boot environment that holds the new kernel |
| `@@restart text` | A restart the update asks for |
| `@@outcome updated\|declined\|current\|held\|prepared` | How a run that ended well ended |
| `@@result status` | The run's exit status |
| `@@log-failed why` | Why the run's log couldn't be written |

## Building

On FreeBSD you need Rust (FreeBSD's `rust` package) and `git`; `make deny` also needs
`cargo-deny`:

```
make            # target/release/hyprbsd-update
make check      # rustfmt's check, the tests, clippy and installation checks
make deny       # cargo-deny: the crates' licences, advisories and sources (deny.toml)
make install    # as root, under /usr/local
```

It takes HyprBSD's shared GUI library,
[hyprbsd-gui-common](https://github.com/HyprBSD/hyprbsd-gui-common), from GitHub at the release
tag in `Cargo.toml`. [CONTRIBUTING.md](CONTRIBUTING.md) has how a release is made. Report
security problems privately: see [SECURITY.md](SECURITY.md).

## Licence

BSD-2-Clause; see `LICENSE`.
