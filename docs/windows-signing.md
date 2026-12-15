# Windows signing and verification

The [policy](../CODE_SIGNING.md) describes what users can verify today. This is a preparation path for [SignPath Foundation](https://signpath.org/terms). Requesting a certificate, installing the provider's GitHub app, modifying repository security settings and publishing a release are separate owner decisions.

## Rehearse a candidate build

1. Review the commit, including the workflow, scripts, dependency lockfiles and [pinned runtime hashes](../scripts/windows-build-inputs.json). Use a clean Windows x64 GitHub-hosted runner. This check needs no provider account, release token or updater key.
2. Once the [workflow](../.github/workflows/windows-candidates.yml) is on the default branch, open **Actions → Windows signing candidates → Run workflow** and choose the revision. Before merging, push a reviewed commit to a temporary `verify-signing/` branch to trigger the same test. Use the exact SHA shown on the run when comparing the report.
3. The job restores dependencies with npm lifecycle scripts disabled, checks the Node and Realm builds, runs UI and reader checks, and builds the release with Cargo locked. It extracts the actual NSIS payload and verifies the runtime hashes, application variants, product metadata and installer notice. See the [audit](../scripts/windows-candidates.ps1).
4. Download the single `unsigned-windows-x64-<commit>` artifact from the run within seven days. In its extracted directory run the following in PowerShell 7. The four files should be unsigned, all for the same revision and version. See the source run for provenance. An accompanying report alone cannot prove the origin of an untrusted download.

```powershell
$report = Get-Content ./evidence.json -Raw | ConvertFrom-Json
$report | Select-Object revision, product, version
foreach ($item in $report.artifacts) {
    if ((Get-FileHash -LiteralPath $item.path).Hash -ne $item.sha256) { throw $item.path }
    $info = (Get-Item -LiteralPath $item.path).VersionInfo
    if ($info.ProductName -cne $report.product -or $info.ProductVersion -ne $report.version) { throw $item.path }
    Get-AuthenticodeSignature -LiteralPath $item.path | Select-Object Path, Status
}
```

When refreshing the runtime, verify the origin of the new upstream distributions independently. Review the locked Realm version, the Windows archive and binding, the selected Node executable and its license. Update the workflow version and pins together. Investigate unexpected files or digest changes before accepting them. Keep the installer file list narrow.

## Prepare the application

Use the [application draft](signpath-application.md) and review the [Foundation conditions](https://signpath.org/terms). SignPath evaluates ownership, reputation and provenance. The published conditions give no numeric threshold for stars or downloads. Include genuine external use or independent reviews when available. Automated update tests also fetch releases, so download counts cannot establish a user count.

- [ ] Confirm maintainers, account ownership, MFA for every trusted member, approval duties and review of outside contributions. Confirm license eligibility for the complete distribution, including the runtime.
- [ ] Confirm the policy and provider disclosures for user data with the maintainer. Setup in this branch includes [the privacy policy](../PRIVACY.md) in its license text. Public player ID lookup can run automatically. Choosing manual app updates leaves it active. Resolve installer opt-out requirements for profile requests and background update traffic before claiming compliance. Check third-party mirror policies or narrow the supported network behavior. An installation notice alone is insufficient for data transfers covered by the Foundation's rule.
- [ ] Publish the reviewed policy on the default branch and link **Code signing policy** from each current download and release page. Include a short description of what the app does, installation and removal steps. Do not imply sponsorship while applying.
- [ ] Have the owner submit the application and answer any identity or rights questions. After activation only, confirm the roles on the policy page, identify covered versions and include the required credit — “Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)”.

## Activate only after written approval

1. Follow the [GitHub integration guide](https://docs.signpath.io/trusted-build-systems/github). Grant the provider's app access only to this repository. Restrict source, workflow and release refs in the trusted build policy. Require a human decision for every request. Scope the provider token to submission in a protected release environment, separate from candidate and pull request jobs. Pin reviewed actions by commit.
2. Configure [artifact rules](https://docs.signpath.io/artifact-configuration/reference) with exact paths, `ProductName = Score Explorer` and the same version on each project binary. The dry-run artifact demonstrates the four targets. **Do not submit that ZIP as a release.** Its installer contains unsigned copies. Confirm how the provider will handle the generated NSIS uninstaller before enabling the release workflow.
3. In a hosted build, produce the portable application, the installed NSIS variant and `inspect-library.exe`. The installed binary has a Tauri bundle marker that drives update behavior. Sign both distinct application variants and the diagnostic at their final byte layout, then verify the returned Windows signatures, publisher identity, trusted chain and timestamp. Retain the variant mapping. Do not patch a signed file.
4. Package those exact installed programs with the reviewed runtime. Exclude Node, Realm and installer helper DLLs from project signing. Use the approved multi-stage build or a provider-supported nested workflow. Verify that NSIS contains the exact signed files. Build the portable ZIP from the signed portable executable and its companion runtime.
5. Sign and timestamp the final NSIS setup. Extract and verify the payload again, compare hashes with the returned signed programs and check the installer using `signtool verify /pa /all /v`. Check the installed program and portable copy too. Rehearse fresh install, upgrade over the previous release, launch, update on close, portable manual update and removal on a clean machine.
6. Adapt [the release script](../scripts/package-windows.ps1) to take those verified artifacts. Today it takes local build outputs. Keep the updater private key on its existing protected machine. Generate the Tauri signature with the matching app version over the **final Authenticode-signed setup**, then build the feed, independently verify it and hash the final files. Any later installer edit invalidates that update signature. Re-test the live feed after publishing. Preserve existing versions and the public update key.

## Release notes snippet

Once the policy is public, include this information and the actual release's signing status. Use a version-pinned link if policies differ across releases.

> Score Explorer combines local osu!stable and osu!lazer scores, finds near misses and tracks progression. Run the x64 installer or extract the portable ZIP. Remove the installed app through Windows Settings → Apps, or remove the extracted portable folder. Application data may remain in your Windows profile.
>
> [Code signing policy](https://github.com/acrawford0000/osu-score-explorer/blob/main/CODE_SIGNING.md) · [Privacy policy](https://github.com/acrawford0000/osu-score-explorer/blob/main/PRIVACY.md)
