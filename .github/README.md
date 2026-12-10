# Veldria

Veldria is an unofficial, modified build of [Veloren](https://veloren.net), the open-source
voxel RPG written in Rust. It runs its own game world, ships its own tested releases for
Windows and Linux, and gives every player a personal account.

> **Credit.** The game, its engine, world generation, assets, network protocol and auth API are
> the work of the [Veloren project](https://gitlab.com/veloren/veloren) (GPL-3.0). Veldria is
> not affiliated with the Veloren team. This page describes only what the fork adds; the
> original README is [here](../README.md).

<p align="center">
  <img src="../docs/design/login/after-home.jpg" alt="Veldria login screen: a left panel with the world name, server status, account fields and a Play button, with the game world behind it" width="820">
</p>

## Status

- **Stable release 0.1.1** (2026-12-09) for Windows x86-64 and Linux x86-64:
  [download site](https://veldria.wise-dream.site), [GitHub Releases](https://github.com/wise-dream/Veloren/releases).
- One public world and one test world, both running builds from this repository.
- Gameplay is unchanged from Veloren at the fork point (`131d119`, 2026-11-10). The fork is
  behind current upstream; see [Limitations](#limitations).

## What the fork adds

| Component | What it does | Code |
|---|---|---|
| Client release pipeline | A `wd-v*` tag builds Linux and native Windows (MSVC, static CRT, no VC++ runtime). Each binary is checked for its dependencies, subsystem and embedded version, a third-party licence file is generated, and the release is created as a draft. It is published only after the uploaded files match the local ones. | [`client-release.yml`](workflows/client-release.yml), [`distribution/build/`](../distribution/build) |
| Verified publishing on the server | The game host polls GitHub every 2 minutes, downloads new releases and checks them again (size, SHA-256, zip CRC, build info, tag-to-commit). It then publishes them to the download site with an atomic rename. No server credentials are stored in GitHub. | [`vdist.py`](../distribution/server/vdist.py) |
| Pull-based deploys with rollback | For a new stable release, `deploy.sh` builds or reuses an image of that exact commit and takes a verified backup of player data. It swaps the server and accepts the deploy only when the new server reports the expected commit **over the game protocol**. Otherwise it restores the data and the previous image, and checks those as well. | [`deploy.sh`](../distribution/server/game/deploy.sh), [`rollback-test.sh`](../distribution/server/test-server/rollback-test.sh) |
| Test world | A separate server, database and login server. They use the same deploy script, so each release candidate is accepted on the test world before the stable tag. | [`test-server/`](../distribution/server/test-server) |
| Player accounts | A login server that implements Veloren's auth API. It reproduces the client-side password prehash and checks it against vectors from the Rust implementation. Passwords are stored with scrypt and per-entry salts. Attempts are rate-limited per IP, per subnet, per name and globally. | [`authd.py`](../distribution/server/auth/authd.py), [`test_authd.py`](../distribution/server/auth/test_authd.py) |
| Login screen redesign | A rewrite of the main menu and login flow on a small design system (tokens and about 30 components). It adds server status before login, "New player" registration, errors shown next to the field that caused them, settings before login, and full keyboard navigation. Compare the [before](../docs/design/login/before-menu.jpg) and [after](../docs/design/login/after-home.jpg) screenshots. | [`menu/main/ui/`](../voxygen/src/menu/main/ui), [`ui/ice/design/`](../voxygen/src/ui/ice/design) |
| Licence compliance | Every archive ships the GPL `LICENSE`, `THIRD-PARTY-LICENSES.txt` and a link to the source of that exact tag. A release fails if a compiled crate has no licence metadata. | [`third_party_licenses.py`](../distribution/build/third_party_licenses.py), [`package.sh`](../distribution/build/package.sh) |

## How a release reaches players

```mermaid
flowchart LR
    tag["tag wd-vX.Y.Z"] --> ci["GitHub Actions<br/>build Linux + Windows<br/>binary and licence checks"]
    ci --> rel["GitHub Release<br/>draft, verify uploads, publish"]
    rel -- "polled every 2 min" --> vdist["vdist on the game host<br/>verify again, atomic publish"]
    vdist --> site["download site"]
    vdist -- "stable only" --> cd["deploy.sh<br/>backup, swap, protocol check,<br/>rollback on failure"]
    cd --> server["game server"]
    cd -- "commit status deploy/server" --> rel
    server -- "reports the commit" --> vdist
```

The site advertises a stable release only after the game server reports that it runs that
commit.

## Evidence

- **The release gates caught real defects before publication.** A Windows build was linked as
  a console app ([run](https://github.com/wise-dream/Veloren/actions/runs/47776686674)). A
  vendored crate had no licence metadata
  ([run](https://github.com/wise-dream/Veloren/actions/runs/48151109649), fixed in `a2f421782`).
- **Rollback drill on the test world** (2026-12-07). `rollback-test.sh` injects two faults: a
  server that corrupts its database and exits, and a healthy server that reports the wrong
  version. All 27 checks passed, with rollback in 33 s and 108 s respectively.
- **A real rollback.** The first deploy of `wd-v0.1.0-rc.3` was rolled back automatically: an
  incremental build had kept the previous commit's version hash, and the protocol check caught
  it. The build now pins the version explicitly (`VELOREN_GIT_VERSION`).
- **Production swap for 0.1.1:** about 40 s from "Building server…" to "Deployed", reusing the
  image already accepted on the test world. This is visible in the public
  [commit statuses](https://github.com/wise-dream/Veloren/commit/8e53ca62d25e).
- **Login server:** 23 unit tests and the prehash self-test run at every image build.

## Documentation

These documents are written in Russian:

- [`distribution/README.md`](../distribution/README.md): the operations handbook. It covers the
  architecture, version channels, the release procedure, server updates and data safety, the
  test world, rollback, and licences.
- [`distribution/CHANGELOG.md`](../distribution/CHANGELOG.md): release notes for players.
- [`docs/design/`](../docs/design): the UI design system, login screen specification, and
  visual and functional acceptance reports.

Rules for coding agents working in this repository are in [`AGENTS.md`](../AGENTS.md) (English).

## Limitations

- **Behind upstream.** The fork is behind current Veloren. The login UI rewrite touches upstream
  files, so merging upstream needs manual conflict resolution.
- **Not everything is in the repo yet.** The protocol probe used by deploys and the status page,
  the main compose file and the CD service unit live only on the game host.
- **Integrity, not authenticity.** Checksums come from the same GitHub release, and releases are
  not signed yet.
- **Platforms.** Only Windows and Linux on x86-64; there is no macOS build.
- **No commercial use.** Some upstream assets (music, models) are licensed CC BY-NC-SA.

## Development

The fork is maintained by [@wise-dream](https://github.com/wise-dream), who also writes it with
AI coding agents (Claude Code). The maintainer sets the requirements, makes the design and
release decisions, accepts each release on the test world, and operates the servers.

## License

GPL-3.0, the same as Veloren. The [`LICENSE`](../LICENSE) file is unchanged. Asset licences
follow upstream; fonts added by the fork are credited in [`assets/credits.ron`](../assets/credits.ron).
