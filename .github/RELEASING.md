# Windows release builds

Run [Build Windows alpha](https://github.com/alvin-cmd/ClipSync/actions/workflows/windows.yml) from `main`. Leave signing selected for release builds. Deselect it only to build an unsigned test package. The workflow never switches to an unsigned package after a failed signing request.

## Configure SignPath once

After [project approval](https://signpath.org/terms), connect the repository using [SignPath’s GitHub integration](https://docs.signpath.io/trusted-build-systems/github). Restrict the release policy to this repository, `main` and the Windows workflow. Require manual approval. Use the following default artifact configuration.

```xml
<artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
  <parameters>
    <parameter name="version" required="true" />
  </parameters>
  <zip-file>
    <pe-file path="ClipSync.exe" product-name="ClipSync" original-filename="ClipSync.exe"
             product-version="${version}" file-version="${version}">
      <authenticode-sign />
    </pe-file>
  </zip-file>
</artifact-configuration>
```

Set the repository Actions secret `SIGNPATH_API_TOKEN` to a submitter token. Set the Actions variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_SIGNING_POLICY_SLUG` from the approved SignPath project.

## Approve a release

1. Check the version and commit. Run the workflow with signing enabled.
2. Review the build in SignPath and approve the request within one hour. The workflow checks the publisher, timestamp, product name and version before packaging.
3. Download the `ClipSync-Windows-x64` artifact. Verify the EXE’s digital signature and the [GitHub build records](../docs/verification.md#verify-the-download). Publish the ZIP and checksums from that run, tagged at the exact build commit. The `unsigned-input` artifact is for the signing service only.
4. Link the [code signing policy](../docs/verification.md#code-signing-policy) on the release page and update signing status only after verifying the published download.
