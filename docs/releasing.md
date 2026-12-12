# Publishing Satbar

## Repository settings

| Field | Value |
| --- | --- |
| Repository | [JiriOttis/satbar](https://github.com/JiriOttis/satbar) |
| Display name | Satbar |
| Description | A minimal Bitcoin price ticker and chart for the Windows 11 taskbar. Built in Rust. |
| Topics | `bitcoin`, `btc`, `windows-11`, `taskbar`, `price-ticker`, `rust`, `win32`, `bitstamp` |
| Default branch | `main` |
| License | MIT |
| Social preview | [1280 × 640 PNG](images/social-preview.png) |

Keep the description and topics up to date in **About**. The PNG goes under **Settings → General → Social preview**. Check [private vulnerability reporting](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/configuring-private-vulnerability-reporting-for-a-repository) and confirm that GitHub Actions can create draft releases.

The repository does not need API credentials. Protect the main branch and restrict who can create release tags. Review workflow changes before merging.

## Local build

Use the [Windows build prerequisites](../CONTRIBUTING.md#build). Run from the repository root in PowerShell.

```powershell
.\scripts\check.ps1
.\scripts\package.ps1 -Tag v0.1.0
```

The version comes from `Cargo.toml`. A supplied tag must match exactly. The script builds `x86_64-pc-windows-msvc` with a static runtime and packages an explicit set of files. It checks the executable metadata and compares every ZIP entry with its original SHA-256 hash.

| Local output | Purpose |
| --- | --- |
| `dist/Satbar-0.1.0-windows-x64.zip` | Portable executable, quick start, MIT license, dependency notices and Rust standard library notices |
| `dist/SHA256SUMS.txt` | SHA-256 of that exact ZIP |

Use a matching ZIP and checksum from a single build. Do not mix local checksums with GitHub-hosted binaries. Generated release files belong in GitHub Releases and are ignored by Git.

## Preflight

1. Set the version in `Cargo.toml`, refresh `Cargo.lock` with `cargo check`, and review the diff. For 0.1.0 these files already match.
2. Update [the changelog](../CHANGELOG.md) and add a release note named after the tag in `docs/releases/`. See [v0.1.0](releases/v0.1.0.md).
3. Review the [Bitstamp API and data terms](https://www.bitstamp.net/api/) for the intended distribution. The MIT license covers the code. Consult the provider about commercial use of exchange data.
4. Run the local checks, live feed test and [desktop check](../CONTRIBUTING.md#check-a-change). Verify the ZIP and open the extracted app as a regular Windows user. Test period persistence, opening the tray, switching windows and exiting.
5. Check the Git file list for local executables, toolchains, credentials and personal information. Push the reviewed commit to `main` and wait for **Windows checks** to pass.

## Create a release draft

From the exact commit to release, with a verified GitHub remote named `origin`, create and push the matching annotated tag.

```powershell
git tag -a v0.1.0 -m "Satbar v0.1.0"
git push origin refs/tags/v0.1.0
```

The [release workflow](../.github/workflows/release.yml) validates the tag, builds and checks the package on a hosted Windows runner, then uses [GitHub CLI](https://cli.github.com/manual/gh_release_create) to prepare a **draft** with both assets. A pushed tag is public on a public repository. The release stays in draft until a maintainer publishes it.

Inspect the draft, download its assets and verify the checksum and executable again. Publish when ready. If a job failed during upload, inspect the existing draft before retrying. Keep published tags fixed and ship corrections with a new version.
