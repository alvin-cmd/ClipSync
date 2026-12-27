# ClipSync - Shared Replays · 1.0.0.0

**Store upload candidate.** Partner Center validated the x64 package in the draft. Certification, approval of the desktop capability and verification of a Store installation remain pending. A package uploaded for review is different from the one Microsoft signs for distribution.

| Build input | Value |
| --- | --- |
| Source | [`3a56c5c9196f0fcdabb39d6b5fa68e36c7ca94a2`](https://github.com/alvin-cmd/ClipSync/tree/3a56c5c9196f0fcdabb39d6b5fa68e36c7ca94a2) |
| Attested ref | `refs/heads/main` |
| Build | [Windows release checks 52132277482](https://github.com/alvin-cmd/ClipSync/actions/runs/52132277482) |
| Package | `ClipSync.ClipSync_ppvfxy0ktwz5e` · x64 · 1.0.0.0 |
| Application | ClipSync 0.1.0-alpha.6 |
| Executable SHA-256 | `6a2835ab7befa77995756274fac7a0731e13865702eecb34742a5c330bb77d46` |
| Unsigned MSIX SHA-256 | `0d1b7783f0f8757cc4c342d02bfd726fdb4223a77f29a89dd98233ed30d53c21` |
| Portable ZIP SHA-256 | `3eb5f06c05d2ee09944fac18bc43918520ca028e40b5aa8f36fb4407c9f3fbbe` |

The [build record](build.json) and [checksums](SHA256SUMS.txt) are byte-for-byte copies of the files covered by GitHub's signed provenance. They were archived after the build. Do not edit them or convert their line endings. Use the source commit above even after the default branch advances.

## Reproduce the verification

Start in a new directory on Windows x64 with PowerShell 7.4+, Git and an authenticated [GitHub CLI](https://cli.github.com/). Review the linked workflow and build scripts before running them. The commands keep the evidence under the ignored `target` directory when switching to the exact source.

```powershell
$ErrorActionPreference = 'Stop'
git clone https://github.com/alvin-cmd/ClipSync.git ClipSync-check
Set-Location ClipSync-check
$commit = '3a56c5c9196f0fcdabb39d6b5fa68e36c7ca94a2'
$proof = (New-Item -ItemType Directory -Path target/evidence -Force).FullName
Copy-Item docs/releases/1.0.0.0/build.json,docs/releases/1.0.0.0/SHA256SUMS.txt $proof
git checkout --detach $commit
```

**After Store release**, install the matching version through Microsoft Store, then run this from the same directory.

```powershell
./scripts/Verify-ClipSync.ps1 -Commit $commit -Evidence $proof -Installed
```

This checks package identity, signature kind, version, architecture and launch target, then compares every byte of the installed executable with the attested digest and a fresh rebuild. Never strip a signature, take ownership of WindowsApps or relax access controls to get a passing result. If the file differs or cannot be read, the verification has failed or remains inconclusive.

**For the portable ZIP**, put the matching `ClipSync-Windows-x64.zip` in the evidence directory. Then run the following without launching the candidate program.

```powershell
$zip = Join-Path $proof 'ClipSync-Windows-x64.zip'
if ((Get-FileHash $zip).Hash -ne '3eb5f06c05d2ee09944fac18bc43918520ca028e40b5aa8f36fb4407c9f3fbbe') {
    throw 'Wrong portable ZIP'
}
Expand-Archive -LiteralPath $zip -DestinationPath "$proof/portable"
./scripts/Verify-ClipSync.ps1 -Commit $commit -Evidence $proof -Executable "$proof/portable/ClipSync.exe"
```

**To repeat the build without either download**, run the following in the same clean checkout with an empty `dist` directory. This authenticates and reproduces the build outputs. It says nothing about an installed copy.

```powershell
./.github/build.ps1 -Store
if ((Get-FileHash dist/SHA256SUMS.txt).Hash -ne (Get-FileHash "$proof/SHA256SUMS.txt").Hash) {
    throw 'The rebuilt outputs differ from the archived checksums'
}
./scripts/Verify-ClipSync.ps1 -Commit $commit -Evidence ./dist -Executable ./dist/ClipSync.exe
```

## What was tested

Two GitHub-hosted Windows builds produced identical checksums. Two local checkouts reproduced those same files. The hosted installation test signed a temporary copy, installed it, checked the executable and package storage, then removed it. A fresh public checkout verified the GitHub attestations for all five files against the workflow, ref and source commit. The tests reject modified file bytes, ambiguous checksums and mismatched package metadata. See [the audit](../../store-audit.md) for client and live recorder checks that still need hands-on testing.
